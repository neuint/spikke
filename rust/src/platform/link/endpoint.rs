//! This machine's end of the link: its TLS configurations, its peers, and the connections it
//! keeps to each for the next question.

use std::io::Write;
use std::net::TcpStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rustls::crypto::aws_lc_rs;
use rustls::{ClientConfig, ClientConnection, ServerConfig, StreamOwned};

use crate::platform::error;
use crate::platform::identity::Identity;
use crate::platform::link::peer::Peer;
use crate::platform::link::pinned_keys::PinnedKeys;

/// How long connecting to a peer may take before it counts as unreachable.
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// How long one read or write on a connection may stall.
pub(super) const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// How many connections to one peer are kept for the next question.
const MAX_IDLE: usize = 4;

/// How long the asking side uses a kept connection again: shorter than `IDLE_CLOSE`, so the
/// other side has rarely closed it.
const IDLE_REUSE: Duration = Duration::from_secs(10);

/// How long the answering side keeps a connection nobody asks on.
pub(super) const IDLE_CLOSE: Duration = Duration::from_secs(20);

/// How often the answering side looks whether it should still keep an idle connection.
pub(super) const IDLE_POLL: Duration = Duration::from_millis(100);

/// This machine's end of the link: its identity and the peers it accepts.
pub struct Link {
    pub(super) server: Arc<ServerConfig>,
    pub(super) peers: Vec<LinkedPeer>,
}

pub(super) struct LinkedPeer {
    pub(super) peer: Peer,
    /// Accepts this peer's key only, so an answer can only come from it.
    pub(super) client: Arc<ClientConfig>,
    /// Connections to it that an answer came on and no question is on, newest last.
    idle: Mutex<Vec<Idle>>,
}

pub(super) type ClientStream = StreamOwned<ClientConnection, TcpStream>;

/// A connection kept for the next question.
struct Idle {
    stream: Box<ClientStream>,
    since: Instant,
}

impl LinkedPeer {
    /// A kept connection that is still young enough to use; older ones are closed.
    pub(super) fn take_idle(&self) -> Option<Box<ClientStream>> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(kept) = idle.pop() {
            if kept.since.elapsed() < IDLE_REUSE {
                return Some(kept.stream);
            }
            close(kept.stream);
        }
        None
    }

    pub(super) fn keep(&self, stream: Box<ClientStream>) {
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
pub(super) fn close(mut stream: Box<ClientStream>) {
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

impl Link {
    /// A link that proves `identity` and accepts exactly the keys of `peers`, in both
    /// directions.
    pub fn try_new(identity: &Identity, peers: Vec<Peer>) -> error::Result<Link> {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::TcpListener;
    use std::thread;

    use crate::platform::link::testing;

    #[test]
    fn a_kept_connection_that_was_closed_is_replaced() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address").to_string();
        let keeping = std::sync::atomic::AtomicBool::new(true);
        let answers = thread::scope(|scope| {
            scope.spawn(|| {
                for _ in 0..2 {
                    let (stream, _) = listener.accept().expect("accept");
                    let keep = || keeping.load(std::sync::atomic::Ordering::SeqCst);
                    let _ = server.answer(stream, &keep, |_| testing::json(200, "{}"));
                }
            });
            let client = Link::try_new(&a, vec![testing::peer("b", &address, &b)]).expect("link");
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
    fn an_unreachable_or_unknown_machine_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        // A port nothing listens on: bound, then released.
        let free = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = free.local_addr().expect("address").to_string();
        drop(free);
        let client = Link::try_new(&a, vec![testing::peer("b", &address, &b)]).expect("link");
        let err = client.ask("b", "/peer/replicas").expect_err("unreachable");
        assert!(err.starts_with(&address), "{err}");
        let err = client.ask("nobody", "/peer/replicas").expect_err("unknown");
        assert!(err.contains("no machine named 'nobody'"), "{err}");
    }
}
