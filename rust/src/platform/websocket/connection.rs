//! One client, on a thread of its own: the handshake, the greeting, then in turns what it sent
//! and the newest message for it. Each turn waits at most [`POLL`] for the client, and a message
//! that can't be written at once stays the only one on its way until it is: a client that
//! doesn't read misses messages, and holds up nothing.

use std::io::{self, ErrorKind};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tungstenite::handshake::HandshakeError;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::platform::websocket::hub::Shared;
use crate::platform::websocket::origin;

/// The longest a turn waits for what a client sends, and for a write to go out.
const POLL: Duration = Duration::from_millis(2);

/// The longest a client may take over its handshake.
const HANDSHAKE: Duration = Duration::from_secs(5);

/// The largest message a client may send.
const MAX_MESSAGE_BYTES: usize = 16 << 20;

/// Serves the client of `stream` until it leaves or the hub is dropped.
pub(super) fn serve<T>(stream: TcpStream, shared: &Shared<T>) {
    let Ok(mut socket) = handshake(stream) else {
        return;
    };
    if socket.send(Message::text((shared.greeting)())).is_err() {
        return;
    }
    // The number of the newest message the client was given, and whether it is still on its
    // way.
    let mut given = 0u64;
    let mut on_its_way = false;
    while !shared.stop.load(Ordering::Relaxed) {
        match socket.read() {
            Ok(Message::Text(text)) => answer(&mut socket, shared, &text),
            Ok(Message::Binary(bytes)) => {
                answer(&mut socket, shared, &String::from_utf8_lossy(&bytes))
            }
            Ok(_) => {}
            Err(Error::Io(e)) if waits(&e) => {}
            Err(_) => return,
        }
        if on_its_way {
            match socket.flush() {
                Ok(()) => on_its_way = false,
                Err(Error::Io(e)) if waits(&e) => continue,
                Err(_) => return,
            }
        }
        let (number, newest) = shared.newest();
        if number > given {
            given = number;
            match socket.send(Message::text(&*newest)) {
                Ok(()) => {}
                Err(Error::Io(e)) if waits(&e) => on_its_way = true,
                Err(_) => return,
            }
        }
    }
    let _ = socket.close(None);
    let _ = socket.flush();
}

/// Keeps the signals of `text` for the run, or tells the client why it can't have them.
fn answer<T>(socket: &mut WebSocket<TcpStream>, shared: &Shared<T>, text: &str) {
    match (shared.parse)(text) {
        Ok(items) => shared.keep(items),
        // A reply that can't go out now is sent with the next message.
        Err(reply) => {
            let _ = socket.send(Message::text(reply));
        }
    }
}

/// Whether `error` only says that the client had nothing for this turn, or took nothing.
fn waits(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// The handshake of a client that isn't a page of another site, done in [`HANDSHAKE`].
fn handshake(stream: TcpStream) -> Result<WebSocket<TcpStream>, ()> {
    stream.set_nonblocking(false).map_err(drop)?;
    stream.set_read_timeout(Some(POLL)).map_err(drop)?;
    stream.set_write_timeout(Some(POLL)).map_err(drop)?;
    let config = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE_BYTES));
    let deadline = Instant::now() + HANDSHAKE;
    let mut started = tungstenite::accept_hdr_with_config(stream, check_origin, Some(config));
    loop {
        match started {
            Ok(socket) => return Ok(socket),
            Err(HandshakeError::Interrupted(halfway)) if Instant::now() < deadline => {
                started = halfway.handshake();
            }
            Err(_) => return Err(()),
        }
    }
}

/// Refuses a browser's handshake from a page that isn't of this machine.
// The signature is the one tungstenite calls back.
#[allow(clippy::result_large_err)]
fn check_origin(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    let Some(asked) = request.headers().get("origin") else {
        return Ok(response);
    };
    if asked.to_str().is_ok_and(origin::is_local) {
        return Ok(response);
    }
    let mut refusal = ErrorResponse::new(Some("only pages of this machine may connect".into()));
    *refusal.status_mut() = StatusCode::FORBIDDEN;
    Err(refusal)
}
