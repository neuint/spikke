//! The encrypted link between spikke programs on different machines.
//!
//! Both ends of a connection prove an Ed25519 key over TLS 1.3, and each accepts only the keys
//! it was given in its peers file: there is no certificate authority and no trust in names or
//! addresses. Over the connection go questions and their answers, one after the other, written
//! as a small subset of HTTP/1.1 (`GET`, or `POST` with a body; a status, a content type, a
//! length). Monitors only ask (`GET`); replicas of a run also send each other votes (`POST`).
//!
//! A connection is kept after an answer and used for the next question to the same machine, so
//! the handshake is paid once: the asking side keeps a few idle ones per peer (`MAX_IDLE`) for
//! a while (`IDLE_REUSE`), the answering side closes one nobody asked on for longer
//! (`IDLE_CLOSE`), or as soon as it is told to stop keeping them. A question on a kept
//! connection that turns out to be closed is asked again on a new one: every question on the
//! link may be asked twice (a vote counts once, a stop is a stop).
//!
//! No machine is special: every one has the same file of the others and can both ask and answer.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, aws_lc_rs};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, DistinguishedName,
    ServerConfig, ServerConnection, SignatureScheme, StreamOwned,
};
use webpki::EndEntityCert;

use crate::gpu;
use crate::identity::{Identity, PUBLIC_KEY_BYTES, PublicKey};
use crate::monitor::Peers;

/// How long connecting to a peer may take before it counts as unreachable.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How long one read or write on a connection may stall.
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// How many connections to one peer are kept for the next question.
const MAX_IDLE: usize = 4;
/// How long the asking side uses a kept connection again: shorter than `IDLE_CLOSE`, so the
/// other side has rarely closed it.
const IDLE_REUSE: Duration = Duration::from_secs(10);
/// How long the answering side keeps a connection nobody asks on.
const IDLE_CLOSE: Duration = Duration::from_secs(20);
/// How often the answering side looks whether it should still keep an idle connection.
const IDLE_POLL: Duration = Duration::from_millis(100);
/// The most bytes of a question or of an answer's head that are read.
const MAX_HEAD_BYTES: usize = 8 << 10;
/// The largest answer body accepted from a peer: above the monitor's 1 MiB of records per
/// request, with room for lists.
const MAX_BODY_BYTES: usize = 4 << 20;

/// The encoding of an Ed25519 public key in a certificate (RFC 8410): this prefix, then the 32
/// key bytes.
const ED25519_KEY_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

/// Another machine: what to call it, where it listens, and the key it must prove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The name this machine knows it by.
    pub name: String,
    /// `host:port` of its link listener.
    pub address: String,
    /// Its public key.
    pub key: PublicKey,
}

/// Parses a peers file: one peer per line as `NAME ADDRESS KEY`, with `#` starting a comment.
///
/// Names are letters, digits, `.`, `_` and `-`, and each name and each key appears once.
pub fn parse_peers(text: &str) -> gpu::Result<Vec<Peer>> {
    let mut peers: Vec<Peer> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let place = format!("line {}", number + 1);
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, address, key] = fields.as_slice() else {
            return Err(format!(
                "{place}: a peer is NAME ADDRESS KEY, like 'fra fra.example.net:7701 \
                 ed25519:…', got '{line}'"
            )
            .into());
        };
        if !is_name(name) {
            return Err(format!(
                "{place}: a name is made of letters, digits, '.', '_' and '-', got '{name}'"
            )
            .into());
        }
        let has_port = address
            .rsplit_once(':')
            .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok());
        if !has_port {
            return Err(format!("{place}: an address is HOST:PORT, got '{address}'").into());
        }
        let key: PublicKey = key.parse().map_err(|e| format!("{place}: {e}"))?;
        if peers.iter().any(|peer| peer.name == *name) {
            return Err(format!("{place}: the name '{name}' is used twice").into());
        }
        if peers.iter().any(|peer| peer.key == key) {
            return Err(format!("{place}: the key of '{name}' is listed twice").into());
        }
        peers.push(Peer {
            name: (*name).to_string(),
            address: (*address).to_string(),
            key,
        });
    }
    Ok(peers)
}

/// Whether `name` can name a machine: letters, digits, `.`, `_` and `-`, so it needs no escaping
/// anywhere it is written.
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// One question on the link, as the machine that is asked sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The path and query.
    pub url: String,
    /// What was sent with it: `None` for a `GET`.
    pub body: Option<Vec<u8>>,
    /// The key the asking machine proved.
    pub from: Option<PublicKey>,
}

/// One answer on the link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// HTTP status code.
    pub status: u16,
    /// `Content-Type` of the body.
    pub content_type: String,
    /// The body.
    pub body: Vec<u8>,
}

/// This machine's end of the link: its identity and the peers it accepts.
pub struct Link {
    server: Arc<ServerConfig>,
    peers: Vec<LinkedPeer>,
}

struct LinkedPeer {
    peer: Peer,
    /// Accepts this peer's key only, so an answer can only come from it.
    client: Arc<ClientConfig>,
    /// Connections to it that an answer came on and no question is on, newest last.
    idle: Mutex<Vec<Idle>>,
}

type ClientStream = StreamOwned<ClientConnection, TcpStream>;

/// A connection kept for the next question.
struct Idle {
    stream: Box<ClientStream>,
    since: Instant,
}

impl LinkedPeer {
    /// A kept connection that is still young enough to use; older ones are closed.
    fn take_idle(&self) -> Option<Box<ClientStream>> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(kept) = idle.pop() {
            if kept.since.elapsed() < IDLE_REUSE {
                return Some(kept.stream);
            }
            close(kept.stream);
        }
        None
    }

    fn keep(&self, stream: Box<ClientStream>) {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        if idle.len() >= MAX_IDLE {
            close(idle.remove(0).stream);
        }
        idle.push(Idle {
            stream,
            since: Instant::now(),
        });
    }
}

/// Ends a connection the polite way; the other side going first is fine.
fn close(mut stream: Box<ClientStream>) {
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

impl Link {
    /// A link that proves `identity` and accepts exactly the keys of `peers`, in both
    /// directions.
    pub fn try_new(identity: &Identity, peers: Vec<Peer>) -> gpu::Result<Link> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let tls = |e: rustls::Error| format!("setting up the encrypted link: {e}");
        let (certificate, key) = identity.certificate()?;
        let everyone = PinnedKeys::new(peers.iter().map(|peer| peer.key).collect(), &provider);
        let server = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(tls)?
            .with_client_cert_verifier(Arc::new(everyone))
            .with_single_cert(vec![certificate.clone()], key.clone_key())
            .map_err(tls)?;
        let mut linked: Vec<LinkedPeer> = Vec::with_capacity(peers.len());
        for peer in peers {
            let only = PinnedKeys::new(vec![peer.key], &provider);
            let client = ClientConfig::builder_with_provider(Arc::clone(&provider))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(tls)?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(only))
                .with_client_auth_cert(vec![certificate.clone()], key.clone_key())
                .map_err(tls)?;
            linked.push(LinkedPeer {
                peer,
                client: Arc::new(client),
                idle: Mutex::new(Vec::new()),
            });
        }
        Ok(Link {
            server: Arc::new(server),
            peers: linked,
        })
    }

    /// The peers, in the order of the peers file.
    pub fn peers(&self) -> impl Iterator<Item = &Peer> {
        self.peers.iter().map(|linked| &linked.peer)
    }

    /// Asks the peer named `name` for `url` (a path and query) and returns its answer. The
    /// error says why no answer came: an unknown name, a machine that can't be reached, or one
    /// that didn't prove the listed key.
    pub fn ask(&self, name: &str, url: &str) -> Result<Answer, String> {
        self.exchange(name, url, None)
    }

    /// Sends `body` to `url` of the peer named `name` and returns its answer; errors as
    /// [`Link::ask`].
    pub fn send(&self, name: &str, url: &str, body: &[u8]) -> Result<Answer, String> {
        self.exchange(name, url, Some(body))
    }

    fn exchange(&self, name: &str, url: &str, body: Option<&[u8]>) -> Result<Answer, String> {
        let Some(linked) = self.peers.iter().find(|linked| linked.peer.name == name) else {
            return Err(format!("no machine named '{name}' is in the peers file"));
        };
        let address = &linked.peer.address;
        if url
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        {
            return Err("a request path can't contain spaces".to_string());
        }
        if body.is_some_and(|body| body.len() > MAX_BODY_BYTES) {
            return Err("more bytes than one question may carry".to_string());
        }
        loop {
            // A kept connection first: no handshake. If it fails, the other side closed it
            // in the meantime, and the question is asked again on the next one or a new one.
            let (mut stream, kept) = match linked.take_idle() {
                Some(stream) => (stream, true),
                None => (Box::new(open(linked)?), false),
            };
            match ask_on(&mut stream, url, body) {
                Ok((answer, keep)) => {
                    if keep {
                        linked.keep(stream);
                    } else {
                        close(stream);
                    }
                    return Ok(answer);
                }
                Err(_) if kept => {}
                Err(e) => return Err(format!("{address}: {}", explain(&e))),
            }
        }
    }

    /// Serves one incoming connection: checks the caller's key, then reads its questions one
    /// after the other and sends what `respond` answers to the path and query of each. Only a
    /// `GET` is answered: this is the monitor's side, which never takes anything in. Callers
    /// that prove no listed key never get as far as `respond`. The connection is served for as
    /// long as the caller keeps it and `keep` says to.
    pub fn answer(
        &self,
        stream: TcpStream,
        keep: &dyn Fn() -> bool,
        mut respond: impl FnMut(&str) -> Answer,
    ) -> io::Result<()> {
        self.answer_questions(stream, keep, |question| match question.body {
            None => respond(&question.url),
            Some(_) => only_get(),
        })
    }

    /// Serves one incoming connection like [`Link::answer`], for `GET`s and `POST`s with their
    /// bodies, and tells `respond` which key the caller proved. `keep` is asked after every
    /// answer and while the connection is idle: when it says no, the answer under way is the
    /// last one and an idle connection is closed.
    pub fn answer_questions(
        &self,
        stream: TcpStream,
        keep: &dyn Fn() -> bool,
        mut respond: impl FnMut(Question) -> Answer,
    ) -> io::Result<()> {
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        let connection =
            ServerConnection::new(Arc::clone(&self.server)).map_err(io::Error::other)?;
        let mut stream = StreamOwned::new(connection, stream);
        let mut first = true;
        loop {
            let (head, rest) = if first {
                read_head(&mut stream, Vec::new())?
            } else {
                // Between two questions: wait for the first bytes of the next one, looking
                // now and then whether the connection should still be kept.
                let Some(begun) = await_question(&mut stream, keep)? else {
                    stream.conn.send_close_notify();
                    return stream.flush();
                };
                read_head(&mut stream, begun)?
            };
            first = false;
            let from = stream
                .conn
                .peer_certificates()
                .and_then(|certificates| certificates.first())
                .and_then(public_key_of);
            let wants_more = !head.lines().any(|line| line == "Connection: close");
            let mut understood = true;
            let answer = match question(&head) {
                Some((url, None)) if rest.is_empty() => respond(Question {
                    url: url.to_string(),
                    body: None,
                    from,
                }),
                Some((url, Some(length))) if length <= MAX_BODY_BYTES && rest.len() <= length => {
                    let mut body = rest;
                    let read = body.len();
                    body.resize(length, 0);
                    stream.read_exact(&mut body[read..])?;
                    respond(Question {
                        url: url.to_string(),
                        body: Some(body),
                        from,
                    })
                }
                _ => {
                    // What follows on the connection can't be told from the next question.
                    understood = false;
                    only_get()
                }
            };
            let more = wants_more && understood && keep();
            write!(
                stream,
                "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: {}\r\n\r\n",
                answer.status,
                if answer.status < 400 { "OK" } else { "Error" },
                answer.content_type,
                answer.body.len(),
                if more { "keep-alive" } else { "close" }
            )?;
            stream.write_all(&answer.body)?;
            if !more {
                stream.conn.send_close_notify();
                return stream.flush();
            }
            stream.flush()?;
        }
    }
}

/// Waits on a kept connection for the next question: its first bytes, or `None` when the
/// caller closed it, nobody asked for `IDLE_CLOSE`, or `keep` says no.
fn await_question(
    stream: &mut StreamOwned<ServerConnection, TcpStream>,
    keep: &dyn Fn() -> bool,
) -> io::Result<Option<Vec<u8>>> {
    let since = Instant::now();
    stream.sock.set_read_timeout(Some(IDLE_POLL))?;
    let mut buffer = [0u8; 1024];
    let begun = loop {
        if !keep() || since.elapsed() > IDLE_CLOSE {
            break None;
        }
        match stream.read(&mut buffer) {
            Ok(0) => break None,
            Ok(count) => break Some(buffer[..count].to_vec()),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            // The caller went away without a goodbye: nothing to answer.
            Err(_) => break None,
        }
    };
    stream.sock.set_read_timeout(Some(IO_TIMEOUT))?;
    Ok(begun)
}

/// A new connection to `linked`, which must prove its key before anything is sent.
fn open(linked: &LinkedPeer) -> Result<ClientStream, String> {
    let address = &linked.peer.address;
    let stream = connect(address).map_err(|e| format!("{address}: {e}"))?;
    // The name is not what is checked: the verifier accepts this peer's key and nothing
    // else, whatever the certificate calls itself.
    let server_name = ServerName::try_from("spikke").expect("a valid DNS name");
    let connection = ClientConnection::new(Arc::clone(&linked.client), server_name)
        .map_err(|e| format!("{address}: {e}"))?;
    Ok(StreamOwned::new(connection, stream))
}

/// Writes one question on `stream` and reads its answer, and whether the other side keeps the
/// connection for another.
fn ask_on(stream: &mut ClientStream, url: &str, body: Option<&[u8]>) -> io::Result<(Answer, bool)> {
    match body {
        None => write!(
            stream,
            "GET {url} HTTP/1.1\r\nHost: spikke\r\nConnection: keep-alive\r\n\r\n"
        )?,
        Some(body) => {
            write!(
                stream,
                "POST {url} HTTP/1.1\r\nHost: spikke\r\nContent-Length: {}\r\n\
                 Connection: keep-alive\r\n\r\n",
                body.len()
            )?;
            stream.write_all(body)?;
        }
    }
    stream.flush()?;
    read_answer(stream)
}

/// What a question that isn't understood is answered.
fn only_get() -> Answer {
    Answer {
        status: 400,
        content_type: "application/json".to_string(),
        body: br#"{"error":"the link only takes GET"}"#.to_vec(),
    }
}

impl Peers for Link {
    fn list(&self) -> Vec<Peer> {
        self.peers().cloned().collect()
    }

    fn ask(&self, name: &str, url: &str) -> Result<Answer, String> {
        Link::ask(self, name, url)
    }
}

/// Connects to `address`, trying each address its name resolves to.
fn connect(address: &str) -> io::Result<TcpStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "the name has no address");
    for candidate in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&candidate, CONNECT_TIMEOUT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(IO_TIMEOUT))?;
                stream.set_write_timeout(Some(IO_TIMEOUT))?;
                return Ok(stream);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// An I/O error in words a user can act on: a refused key is the case worth spelling out.
fn explain(error: &io::Error) -> String {
    let text = error.to_string();
    if text.contains("ApplicationVerificationFailure") {
        "the machine there did not prove the key listed for it".to_string()
    } else if text.contains("CertificateUnknown") || text.contains("AccessDenied") {
        "refused: that machine does not list this machine's key".to_string()
    } else {
        text
    }
}

/// Reads up to the blank line that ends a head, of which `begun` was read already. Returns the head as text and the bytes already
/// read past it.
fn read_head(stream: &mut impl Read, begun: Vec<u8>) -> io::Result<(String, Vec<u8>)> {
    let mut bytes = begun;
    let mut buffer = [0u8; 1024];
    loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let rest = bytes.split_off(end + 4);
            let head = String::from_utf8(bytes)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the head is not text"))?;
            return Ok((head, rest));
        }
        if bytes.len() > MAX_HEAD_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the head is too long",
            ));
        }
        let count = stream.read(&mut buffer)?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the connection closed early",
            ));
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

/// The path and query of a question and, for a `POST`, the length of its body; `None` if
/// `head` is neither a `GET` nor a `POST` with a length.
fn question(head: &str) -> Option<(&str, Option<usize>)> {
    let mut lines = head.lines();
    let mut words = lines.next()?.split(' ');
    let (method, url) = match (words.next()?, words.next()?, words.next()?, words.next()) {
        (method, url, "HTTP/1.1", None) if url.starts_with('/') => (method, url),
        _ => return None,
    };
    match method {
        "GET" => Some((url, None)),
        "POST" => {
            let length: usize = lines
                .find_map(|line| line.strip_prefix("Content-Length: "))?
                .parse()
                .ok()?;
            Some((url, Some(length)))
        }
        _ => None,
    }
}

/// Reads an answer: its head, then exactly the body length the head gives. Also says whether
/// the other side keeps the connection for another question.
fn read_answer(stream: &mut impl Read) -> io::Result<(Answer, bool)> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let (head, mut body) = read_head(stream, Vec::new())?;
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .and_then(|line| line.strip_prefix("HTTP/1.1 "))
        .and_then(|rest| rest.split(' ').next())
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| bad("the answer has no status"))?;
    let mut content_type: Option<&str> = None;
    let mut length: Option<usize> = None;
    let mut keep = false;
    for line in lines {
        match line.split_once(": ") {
            Some(("Connection", value)) => keep = value == "keep-alive",
            Some(("Content-Type", value)) => content_type = Some(value),
            Some(("Content-Length", value)) => length = value.parse().ok(),
            _ => {}
        }
    }
    let (Some(content_type), Some(length)) = (content_type, length) else {
        return Err(bad("the answer has no type or length"));
    };
    if length > MAX_BODY_BYTES || body.len() > length {
        return Err(bad("the answer is longer than a peer may send"));
    }
    let read = body.len();
    body.resize(length, 0);
    stream.read_exact(&mut body[read..])?;
    let answer = Answer {
        status,
        content_type: content_type.to_string(),
        body,
    };
    Ok((answer, keep))
}

/// Accepts a certificate when the key in it is one of `allowed` and the other side proves it
/// holds that key. Nothing else in the certificate matters: not its name, dates or signer.
#[derive(Debug)]
struct PinnedKeys {
    allowed: Vec<PublicKey>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinnedKeys {
    fn new(allowed: Vec<PublicKey>, provider: &CryptoProvider) -> PinnedKeys {
        PinnedKeys {
            allowed,
            algorithms: provider.signature_verification_algorithms,
        }
    }

    fn check(&self, certificate: &CertificateDer<'_>) -> Result<(), rustls::Error> {
        let key = public_key_of(certificate).ok_or(rustls::Error::InvalidCertificate(
            CertificateError::BadEncoding,
        ))?;
        if self.allowed.contains(&key) {
            Ok(())
        } else {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    /// Checks the handshake signature against the key in the certificate: the proof that the
    /// other side holds the private key, not just a copy of the certificate.
    fn check_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, certificate, signature, &self.algorithms)
    }
}

/// The Ed25519 public key a certificate carries, if it carries one.
fn public_key_of(certificate: &CertificateDer<'_>) -> Option<PublicKey> {
    let certificate = EndEntityCert::try_from(certificate).ok()?;
    let info = certificate.subject_public_key_info();
    let key: [u8; PUBLIC_KEY_BYTES] = info
        .as_ref()
        .strip_prefix(&ED25519_KEY_PREFIX)?
        .try_into()
        .ok()?;
    Some(PublicKey::from_bytes(key))
}

impl ServerCertVerifier for PinnedKeys {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.check(end_entity)?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General(
            "the link is TLS 1.3 only".to_string(),
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.check_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

impl ClientCertVerifier for PinnedKeys {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.check(end_entity)?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General(
            "the link is TLS 1.3 only".to_string(),
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.check_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn identity(dir: &std::path::Path, name: &str) -> Identity {
        Identity::create(&dir.join(name)).expect("a key")
    }

    fn peer(name: &str, address: &str, identity: &Identity) -> Peer {
        Peer {
            name: name.to_string(),
            address: address.to_string(),
            key: identity.public_key(),
        }
    }

    fn json(status: u16, body: &str) -> Answer {
        Answer {
            status,
            content_type: "application/json".to_string(),
            body: body.as_bytes().to_vec(),
        }
    }

    /// Listens on a free loopback port, lets `server` answer `connections` connections with the
    /// path it was asked, and returns what `ask` returned.
    fn exchange<T: Send>(
        server: &Link,
        connections: usize,
        ask: impl FnOnce(&str) -> T + Send,
    ) -> T {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address").to_string();
        thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..connections {
                    let (stream, _) = listener.accept().expect("accept");
                    // A refused caller is an error here, and that is the point of some tests.
                    let _ = server.answer(stream, &|| true, |url| {
                        json(200, &format!("{{\"asked\":\"{url}\"}}"))
                    });
                }
            });
            ask(&address)
        })
    }

    #[test]
    fn the_certificate_carries_the_public_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let identity = identity(dir.path(), "a.key");
        let (certificate, _) = identity.certificate().expect("certificate");
        assert_eq!(public_key_of(&certificate), Some(identity.public_key()));
    }

    #[test]
    fn listed_machines_ask_and_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let answer = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas?x=1")
        })
        .expect("an answer");
        assert_eq!(answer, json(200, r#"{"asked":"/peer/replicas?x=1"}"#));
    }

    #[test]
    fn a_question_can_carry_bytes_and_says_who_asked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address").to_string();
        let sent: Vec<u8> = (0..70_000u32).map(|k| (k % 251) as u8).collect();
        let (seen, answer) = thread::scope(|scope| {
            let serving = scope.spawn(|| {
                let (stream, _) = listener.accept().expect("accept");
                let mut seen: Option<Question> = None;
                server
                    .answer_questions(stream, &|| false, |question| {
                        seen = Some(question);
                        json(200, "{}")
                    })
                    .expect("answered");
                seen.expect("a question")
            });
            let client = Link::try_new(&a, vec![peer("b", &address, &b)]).expect("link");
            let answer = client.send("b", "/replica/vote", &sent).expect("an answer");
            (serving.join().expect("served"), answer)
        });
        assert_eq!(answer.status, 200);
        assert_eq!(seen.url, "/replica/vote");
        assert_eq!(seen.body.as_deref(), Some(sent.as_slice()));
        assert_eq!(seen.from, Some(a.public_key()));
    }

    #[test]
    fn a_connection_is_kept_for_the_next_questions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        // The server takes one connection only: three answers must come on it.
        let answers = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![peer("b", address, &b)]).expect("link");
            let first = client.ask("b", "/one").expect("an answer");
            let second = client.send("b", "/two", b"x").expect("an answer");
            let third = client.ask("b", "/three").expect("an answer");
            (first, second.status, third)
        });
        assert_eq!(answers.0, json(200, r#"{"asked":"/one"}"#));
        // The monitor's side still takes nothing in, and the connection survives that.
        assert_eq!(answers.1, 400);
        assert_eq!(answers.2, json(200, r#"{"asked":"/three"}"#));
    }

    #[test]
    fn a_kept_connection_that_was_closed_is_replaced() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address").to_string();
        let keeping = std::sync::atomic::AtomicBool::new(true);
        let answers = thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..2 {
                    let (stream, _) = listener.accept().expect("accept");
                    let keep = || keeping.load(std::sync::atomic::Ordering::SeqCst);
                    let _ = server.answer(stream, &keep, |_| json(200, "{}"));
                }
            });
            let client = Link::try_new(&a, vec![peer("b", &address, &b)]).expect("link");
            let first = client.ask("b", "/one").expect("an answer");
            // The server stops keeping: it closes the idle connection, which the client
            // still holds, and the next question goes over a new one.
            keeping.store(false, std::sync::atomic::Ordering::SeqCst);
            thread::sleep(IDLE_POLL * 5);
            let second = client
                .ask("b", "/two")
                .expect("an answer on a new connection");
            (first.status, second.status)
        });
        assert_eq!(answers, (200, 200));
    }

    #[test]
    fn the_monitors_side_takes_nothing_in() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let answer = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![peer("b", address, &b)]).expect("link");
            client.send("b", "/peer/replicas", b"x")
        })
        .expect("an answer");
        assert_eq!(answer.status, 400);
    }

    #[test]
    fn a_machine_that_is_not_listed_gets_no_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let stranger = identity(dir.path(), "c.key");
        // The server lists only `a`; the stranger knows the server's real key.
        let server = Link::try_new(&b, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let result = exchange(&server, 1, |address| {
            let client = Link::try_new(&stranger, vec![peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas")
        });
        let err = result.expect_err("refused");
        assert!(err.contains("does not list this machine's key"), "{err}");
    }

    #[test]
    fn a_machine_with_another_key_is_not_believed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        let impostor = identity(dir.path(), "c.key");
        // Something else answers at b's address, with a key of its own.
        let server = Link::try_new(&impostor, vec![peer("a", "127.0.0.1:1", &a)]).expect("link");
        let result = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas")
        });
        let err = result.expect_err("not believed");
        assert!(err.contains("did not prove the key listed"), "{err}");
    }

    #[test]
    fn an_unreachable_or_unknown_machine_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (identity(dir.path(), "a.key"), identity(dir.path(), "b.key"));
        // A port nothing listens on: bound, then released.
        let free = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = free.local_addr().expect("address").to_string();
        drop(free);
        let client = Link::try_new(&a, vec![peer("b", &address, &b)]).expect("link");
        let err = client.ask("b", "/peer/replicas").expect_err("unreachable");
        assert!(err.starts_with(&address), "{err}");
        let err = client.ask("nobody", "/peer/replicas").expect_err("unknown");
        assert!(err.contains("no machine named 'nobody'"), "{err}");
    }

    #[test]
    fn peers_files_parse() {
        let key = format!("ed25519:{}", "ab".repeat(32));
        let other = format!("ed25519:{}", "cd".repeat(32));
        let text = format!(
            "# the others\nfra fra.example.net:7701 {key}\n\niad 10.0.0.2:7701 {other} # east\n"
        );
        let peers = parse_peers(&text).expect("peers");
        assert_eq!(peers.len(), 2);
        assert_eq!(peers[0].name, "fra");
        assert_eq!(peers[0].address, "fra.example.net:7701");
        assert_eq!(peers[1].key, other.parse().expect("a key"));
        assert_eq!(parse_peers("").expect("empty"), []);

        let error = |text: String| parse_peers(&text).unwrap_err().to_string();
        assert!(error(format!("fra {key}")).contains("NAME ADDRESS KEY"));
        assert!(error(format!("fr/a h:1 {key}")).contains("a name is made of"));
        assert!(error(format!("fra host {key}")).contains("HOST:PORT"));
        assert!(error("fra h:1 ed25519:00".to_string()).contains("64 hex digits"));
        assert!(error(format!("a h:1 {key}\na h:2 {other}")).contains("line 2: the name"));
        assert!(error(format!("a h:1 {key}\nb h:2 {key}")).contains("listed twice"));
    }
}
