//! `spikke monitor`: binds the loopback address, prints the link with a new token, joins the
//! encrypted link when given an identity, and answers until Ctrl-C.

use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use tiny_http::Server;

use crate::commands::monitor::Monitor;
use crate::commands::monitor::browser_socket;
use crate::commands::monitor::peer_socket;
use crate::platform::error;
use crate::platform::identity::Identity;
use crate::platform::interrupt::Interrupt;
use crate::platform::link::{self, Link, Peer};
use crate::platform::system;

/// How long the loop waits for a request before it looks at the Ctrl-C flag again.
pub(super) const POLL: Duration = Duration::from_millis(200);

/// Bytes of randomness in a token: 128 bits, out of reach of guessing.
const TOKEN_BYTES: usize = 16;

/// What this machine's files are listed under when `--name` isn't given.
const DEFAULT_NAME: &str = "local";

/// How a monitor takes part in the encrypted link between machines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkOptions {
    /// The file with this machine's key pair (`--identity`).
    pub identity: PathBuf,
    /// `host:port` to accept peers on (`--listen`); `None` only asks, and is never asked.
    pub listen: Option<String>,
    /// The file listing the other machines (`--peers`); `None` means no peers yet.
    pub peers: Option<PathBuf>,
    /// What this machine's own files are listed under (`--name`).
    pub name: Option<String>,
}

/// This machine's part in the link: the link itself and, with `--listen`, the bound socket.
struct Linked {
    link: Link,
    listener: Option<TcpListener>,
}

/// Loads the identity and the peers file, and binds the link's socket.
fn linked(options: &LinkOptions, name: &str) -> error::Result<(Linked, Identity)> {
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
) -> error::Result<()> {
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
            scope.spawn(move || peer_socket::accept_peers(scope, socket, link, monitor, stop));
        }
        let outcome = browser_socket::browser_loop(scope, &server, &monitor, &interrupt);
        stop.store(true, Ordering::SeqCst);
        monitor.stop();
        outcome
    })
}

/// A fresh random token, as hex.
fn new_token() -> error::Result<String> {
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
