//! Runs `spikke monitor`: binds the loopback address, prints the link, and answers requests one
//! at a time with [`Monitor`] until Ctrl-C.
//!
//! The browser's side stays on the loopback address behind the token. With an identity the
//! monitor also takes part in the encrypted link between machines: it asks its peers for their
//! files, and with `--listen` accepts their questions on a second socket, each connection on a
//! thread of its own.

use std::fs;
use std::io;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, Scope};
use std::time::Duration;

use tiny_http::{Header, Method as HttpMethod, Response as HttpResponse, Server};

use crate::cli::LinkOptions;
use crate::gpu;
use crate::identity::Identity;
use crate::interrupt::Interrupt;
use crate::link::{self, Answer, Link, Peer};
use crate::monitor::{Method, Monitor, Request, Response};
use crate::system;

/// How long the loop waits for a request before it looks at the Ctrl-C flag again.
const POLL: Duration = Duration::from_millis(200);

/// Bytes of randomness in a token: 128 bits, out of reach of guessing.
const TOKEN_BYTES: usize = 16;

/// The most peer connections served at once; further ones are closed unanswered, so peers
/// can't make this machine start threads without bound.
const MAX_PEER_CONNECTIONS: usize = 32;

/// What this machine's files are listed under when `--name` isn't given.
const DEFAULT_NAME: &str = "local";

/// This machine's part in the link: the link itself and, with `--listen`, the bound socket.
struct Linked {
    link: Link,
    listener: Option<TcpListener>,
}

/// Loads the identity and the peers file, and binds the link's socket.
fn linked(options: &LinkOptions, name: &str) -> gpu::Result<(Linked, Identity)> {
    let identity = Identity::load(&options.identity)?;
    let peers: Vec<Peer> = match &options.peers {
        Some(path) => {
            let shown = path.display();
            let text = fs::read_to_string(path).map_err(|e| format!("reading {shown}: {e}"))?;
            link::parse_peers(&text).map_err(|e| format!("{shown}: {e}"))?
        }
        None => Vec::new(),
    };
    if peers.iter().any(|peer| peer.name == name) {
        return Err(format!(
            "a peer is named '{name}' like this machine: give this one another --name"
        )
        .into());
    }
    if peers.iter().any(|peer| peer.key == identity.public_key()) {
        return Err("the peers file lists this machine's own key: list only the others".into());
    }
    let listener = match &options.listen {
        Some(address) => {
            let listener = TcpListener::bind(address)
                .map_err(|e| format!("listening for peers on {address}: {e}"))?;
            // Accepting must not block, or the thread would never see Ctrl-C.
            listener
                .set_nonblocking(true)
                .map_err(|e| format!("setting up the socket on {address}: {e}"))?;
            Some(listener)
        }
        None => None,
    };
    let link = Link::try_new(&identity, peers)?;
    Ok((Linked { link, listener }, identity))
}

/// Serves the monitor for `paths` on `port` (0: any free port) until Ctrl-C. With `link` it
/// also shows the files of the peers and answers them.
pub fn serve(
    paths: &[PathBuf],
    port: u16,
    dev_origin: Option<String>,
    link: Option<&LinkOptions>,
) -> gpu::Result<()> {
    let name = link
        .and_then(|options| options.name.as_deref())
        .unwrap_or(DEFAULT_NAME);
    // Everything that can fail on bad input happens before the first line is printed.
    let linked = match link {
        Some(options) => Some(linked(options, name)?),
        None => None,
    };
    let interrupt = Interrupt::install()?;
    // The loopback address only: the monitor is never reachable from another machine.
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| format!("listening on 127.0.0.1:{port}: {e}"))?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or("the monitor's socket has no IP address")?
        .port();
    let mut monitor = Monitor::new(paths, new_token()?, port, dev_origin);

    println!("spikke monitor: {} file(s)", paths.len());
    let mut listener: Option<(TcpListener, Link)> = None;
    if let Some((linked, identity)) = linked {
        let key = identity.public_key();
        let peer_count = linked.link.peers().count();
        println!("this machine is '{name}', key {key}");
        match &linked.listener {
            Some(socket) => {
                let address = socket
                    .local_addr()
                    .map_err(|e| format!("reading the peer socket's address: {e}"))?;
                println!("listening for {peer_count} peer(s) on {address}");
            }
            None => println!("asking {peer_count} peer(s); not listening (no --listen)"),
        }
        // The monitor asks through one link; the listener answers through another with the
        // same identity and peers, so neither has to share the other's.
        let asking = Link::try_new(&identity, linked.link.peers().cloned().collect())?;
        monitor = monitor.with_peers(name.to_string(), key.to_string(), Box::new(asking));
        listener = linked.listener.map(|socket| (socket, linked.link));
    }
    // One write: a program that reads the link and then closes the pipe (the tests do) must
    // not leave the second line without a reader.
    println!("open {}\npress Ctrl-C to stop", monitor.link());

    // The Ctrl-C flag belongs to this thread; the peer thread gets its own, raised when the
    // browser loop ends for any reason.
    let stop = AtomicBool::new(false);
    thread::scope(|scope| {
        if let Some((socket, link)) = &listener {
            let (monitor, stop) = (&monitor, &stop);
            scope.spawn(move || accept_peers(scope, socket, link, monitor, stop));
        }
        let outcome = browser_loop(scope, &server, &monitor, &interrupt);
        stop.store(true, Ordering::SeqCst);
        monitor.stop();
        outcome
    })
}

/// Accepts peer connections until `stop` is raised, answering each on its own thread.
fn accept_peers<'scope>(
    scope: &'scope Scope<'scope, '_>,
    socket: &'scope TcpListener,
    link: &'scope Link,
    monitor: &'scope Monitor,
    stop: &'scope AtomicBool,
) {
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    while !stop.load(Ordering::SeqCst) {
        let stream = match socket.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(POLL);
                continue;
            }
            // A connection that failed while being accepted is the caller's loss, not ours.
            Err(_) => continue,
        };
        if OPEN.fetch_add(1, Ordering::SeqCst) >= MAX_PEER_CONNECTIONS {
            OPEN.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        scope.spawn(move || {
            // A caller without a listed key, or one that went away, is not an error of ours.
            let keep = || {
                !stop.load(Ordering::SeqCst)
                    && OPEN.load(Ordering::SeqCst) <= MAX_PEER_CONNECTIONS / 2
            };
            let _ = answer_peer(stream, link, monitor, &keep);
            OPEN.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Answers the questions of one peer connection with what the monitor says about this machine's own files.
fn answer_peer(
    stream: TcpStream,
    link: &Link,
    monitor: &Monitor,
    keep: &dyn Fn() -> bool,
) -> io::Result<()> {
    // The listener doesn't block, and on some systems an accepted socket inherits that.
    stream.set_nonblocking(false)?;
    link.answer(stream, keep, |url| {
        let response = monitor.respond_peer(url);
        Answer {
            status: response.status,
            content_type: response.content_type.to_string(),
            body: response.body,
        }
    })
}

/// Answers the browser's requests one at a time until Ctrl-C.
fn browser_loop<'scope>(
    scope: &'scope Scope<'scope, '_>,
    server: &Server,
    monitor: &'scope Monitor,
    interrupt: &Interrupt,
) -> gpu::Result<()> {
    while !interrupt.is_set() {
        let request = match server.recv_timeout(POLL) {
            Ok(Some(request)) => request,
            Ok(None) => continue,
            Err(e) => return Err(format!("waiting for a request: {e}").into()),
        };
        // A request that waits for events would keep every other one waiting with it: it gets
        // a thread of its own. `may_wait` says no when enough of them wait already.
        if monitor.may_wait(request.url()) {
            scope.spawn(move || answer_browser(request, monitor));
        } else {
            answer_browser(request, monitor);
        }
    }
    Ok(())
}

/// Answers one request of the browser.
fn answer_browser(request: tiny_http::Request, monitor: &Monitor) {
    let response = monitor.respond(&Request {
        method: match request.method() {
            HttpMethod::Get => Method::Get,
            HttpMethod::Options => Method::Options,
            _ => Method::Other,
        },
        url: request.url(),
        host: header(&request, "Host"),
        origin: header(&request, "Origin"),
        authorization: header(&request, "Authorization"),
    });
    // A browser that went away mid-answer is not an error of the monitor.
    let _ = request.respond(http_response(response));
}

/// The value of the header `name` of `request`, if it was sent.
fn header<'a>(request: &'a tiny_http::Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|header| header.field.equiv(name))
        .map(|header| header.value.as_str())
}

fn http_response(response: Response) -> HttpResponse<std::io::Cursor<Vec<u8>>> {
    let header = |name: &str, value: &str| {
        Header::from_bytes(name.as_bytes(), value.as_bytes())
            .expect("header names are literals and values are checked ASCII")
    };
    let mut http = HttpResponse::from_data(response.body)
        .with_status_code(response.status)
        .with_header(header("Content-Type", response.content_type))
        // Answers change from one request to the next; a cached one would be a lie.
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"));
    // An origin with characters a header can't carry never equals the configured one, but the
    // configured one comes from the command line: leave the headers out if it can't be sent.
    if let Some(origin) = response.allow_origin.filter(|origin| origin.is_ascii()) {
        http = http
            .with_header(header("Access-Control-Allow-Origin", &origin))
            .with_header(header("Access-Control-Allow-Headers", "Authorization"))
            .with_header(header("Vary", "Origin"));
    }
    http
}

/// A fresh random token, as hex.
fn new_token() -> gpu::Result<String> {
    let bytes: [u8; TOKEN_BYTES] = system::random_bytes()?;
    let mut token = String::with_capacity(2 * TOKEN_BYTES);
    for byte in bytes {
        token.push_str(&format!("{byte:02x}"));
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_hex_and_differ() {
        let first = new_token().expect("a token");
        let second = new_token().expect("a token");
        assert_eq!(first.len(), 2 * TOKEN_BYTES);
        assert!(
            first.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "token: {first}"
        );
        assert_ne!(first, second, "two tokens must not repeat");
    }
}
