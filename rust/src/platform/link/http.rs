//! What travels over a connection: a question (`GET`, or `POST` with a body) and its answer,
//! in the subset of HTTP/1.1 the link speaks.

use std::io::{self, Read};

use crate::platform::identity::PublicKey;

/// The most bytes of a question or of an answer's head that are read.
const MAX_HEAD_BYTES: usize = 8 << 10;

/// The largest answer body accepted from a peer: above the monitor's 1 MiB of records per
/// request, with room for lists.
pub(super) const MAX_BODY_BYTES: usize = 4 << 20;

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

/// Reads up to the blank line that ends a head, of which `begun` was read already. Returns the head as text and the bytes already
/// read past it.
pub(super) fn read_head(stream: &mut impl Read, begun: Vec<u8>) -> io::Result<(String, Vec<u8>)> {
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
pub(super) fn question(head: &str) -> Option<(&str, Option<usize>)> {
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
pub(super) fn read_answer(stream: &mut impl Read) -> io::Result<(Answer, bool)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::TcpListener;
    use std::thread;

    use crate::platform::link::endpoint::Link;
    use crate::platform::link::testing;

    #[test]
    fn a_question_can_carry_bytes_and_says_who_asked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (
            testing::identity(dir.path(), "a.key"),
            testing::identity(dir.path(), "b.key"),
        );
        let server = Link::try_new(&b, vec![testing::peer("a", "127.0.0.1:1", &a)]).expect("link");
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
                        testing::json(200, "{}")
                    })
                    .expect("answered");
                seen.expect("a question")
            });
            let client = Link::try_new(&a, vec![testing::peer("b", &address, &b)]).expect("link");
            let answer = client.send("b", "/replica/vote", &sent).expect("an answer");
            (serving.join().expect("served"), answer)
        });
        assert_eq!(answer.status, 200);
        assert_eq!(seen.url, "/replica/vote");
        assert_eq!(seen.body.as_deref(), Some(sent.as_slice()));
        assert_eq!(seen.from, Some(a.public_key()));
    }
}
