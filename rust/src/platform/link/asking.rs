//! Asking a peer: on a kept connection when there is one, again on a new one when that one
//! was closed.

use std::io::{self, Write};
use std::net::{TcpStream, ToSocketAddrs as _};
use std::sync::Arc;

use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};

use crate::platform::link::endpoint::{
    self, CONNECT_TIMEOUT, ClientStream, IO_TIMEOUT, Link, LinkedPeer,
};
use crate::platform::link::http::{self, Answer, MAX_BODY_BYTES};

impl Link {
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
                        endpoint::close(stream);
                    }
                    return Ok(answer);
                }
                Err(_) if kept => {}
                Err(e) => return Err(format!("{address}: {}", explain(&e))),
            }
        }
    }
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
    http::read_answer(stream)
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

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::TcpListener;
    use std::thread;

    use crate::platform::link::testing;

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
                        testing::json(200, &format!("{{\"asked\":\"{url}\"}}"))
                    });
                }
            });
            ask(&address)
        })
    }

    #[test]
    fn listed_machines_ask_and_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        let answer = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![testing::peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas?x=1")
        })
        .expect("an answer");
        assert_eq!(
            answer,
            testing::json(200, r#"{"asked":"/peer/replicas?x=1"}"#)
        );
    }

    #[test]
    fn a_connection_is_kept_for_the_next_questions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        // The server takes one connection only: three answers must come on it.
        let answers = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![testing::peer("b", address, &b)]).expect("link");
            let first = client.ask("b", "/one").expect("an answer");
            let second = client.send("b", "/two", b"x").expect("an answer");
            let third = client.ask("b", "/three").expect("an answer");
            (first, second.status, third)
        });
        assert_eq!(answers.0, testing::json(200, r#"{"asked":"/one"}"#));
        // The monitor's side still takes nothing in, and the connection survives that.
        assert_eq!(answers.1, 400);
        assert_eq!(answers.2, testing::json(200, r#"{"asked":"/three"}"#));
    }

    #[test]
    fn the_monitors_side_takes_nothing_in() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        let answer = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![testing::peer("b", address, &b)]).expect("link");
            client.send("b", "/peer/replicas", b"x")
        })
        .expect("an answer");
        assert_eq!(answer.status, 400);
    }

    #[test]
    fn a_machine_that_is_not_listed_gets_no_answer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let stranger = testing::identity(dir.path(), "c.key");
        // The server lists only `a`; the stranger knows the server's real key.
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        let result = exchange(&server, 1, |address| {
            let client =
                Link::try_new(&stranger, vec![testing::peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas")
        });
        let err = result.expect_err("refused");
        assert!(err.contains("does not list this machine's key"), "{err}");
    }

    #[test]
    fn a_machine_with_another_key_is_not_believed() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let impostor = testing::identity(dir.path(), "c.key");
        // Something else answers at b's address, with a key of its own.
        let server =
            Link::try_new(&impostor, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
        let result = exchange(&server, 1, |address| {
            let client = Link::try_new(&a, vec![testing::peer("b", address, &b)]).expect("link");
            client.ask("b", "/peer/replicas")
        });
        let err = result.expect_err("not believed");
        assert!(err.contains("did not prove the key listed"), "{err}");
    }
}
