//! The HTTP loop on the loopback address: one request at a time, and one that may wait for
//! events on a thread of its own.

use std::thread::Scope;

use tiny_http::{Header, Method as HttpMethod, Response as HttpResponse, Server};

use crate::commands::monitor::serve::POLL;
use crate::commands::monitor::{Method, Monitor, Request, Response};
use crate::platform::error;
use crate::platform::interrupt::Interrupt;

/// Answers the browser's requests one at a time until Ctrl-C.
pub(super) fn browser_loop<'scope>(
    scope: &'scope Scope<'scope, '_>,
    server: &Server,
    monitor: &'scope Monitor,
    interrupt: &Interrupt,
) -> error::Result<()> {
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
