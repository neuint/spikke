//! Answering the peers that connect: one question after the other on each connection.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Instant;

use rustls::{ServerConnection, StreamOwned};

use crate::platform::link::endpoint::{IDLE_CLOSE, IDLE_POLL, IO_TIMEOUT, Link};
use crate::platform::link::http::{self, Answer, MAX_BODY_BYTES, Question};
use crate::platform::link::pinned_keys;

impl Link {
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
                http::read_head(&mut stream, Vec::new())?
            } else {
                // Between two questions: wait for the first bytes of the next one, looking
                // now and then whether the connection should still be kept.
                let Some(begun) = await_question(&mut stream, keep)? else {
                    stream.conn.send_close_notify();
                    return stream.flush();
                };
                http::read_head(&mut stream, begun)?
            };
            first = false;
            let from = stream
                .conn
                .peer_certificates()
                .and_then(|certificates| certificates.first())
                .and_then(pinned_keys::public_key_of);
            let wants_more = !head.lines().any(|line| line == "Connection: close");
            let mut understood = true;
            let answer = match http::question(&head) {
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

/// What a question that isn't understood is answered.
fn only_get() -> Answer {
    Answer {
        status: 400,
        content_type: "application/json".to_string(),
        body: br#"{"error":"the link only takes GET"}"#.to_vec(),
    }
}
