//! The browser's side: the `Host`, `Origin` and token checks, the page, and the routes under
//! `/api/`.

use crate::commands::monitor::http::{self, JSON, Method, Request, Response};
use crate::commands::monitor::service::Monitor;
use crate::commands::monitor::web_assets;

impl Monitor {
    /// Answers one request.
    #[must_use]
    pub fn respond(&self, request: &Request<'_>) -> Response {
        // A page on another site can make a browser send requests to a local port, and can even
        // point its own domain at 127.0.0.1. The Host and Origin checks refuse both; the token
        // keeps out other programs on this machine.
        if !request.host.is_some_and(|host| self.is_own_host(host)) {
            return Response::error(403, "this monitor only answers on its loopback address");
        }
        let allow_origin = match request.origin {
            None => None,
            Some(origin) if self.is_own_origin(origin) => None,
            Some(origin) if self.dev_origin.as_deref() == Some(origin) => Some(origin.to_string()),
            Some(_) => return Response::error(403, "requests from other sites are refused"),
        };
        let mut response = match request.method {
            Method::Options if allow_origin.is_some() => Response::new(204, JSON, Vec::new()),
            Method::Get => self.get(request),
            Method::Options | Method::Other => {
                Response::error(405, "the monitor only reads: use GET")
            }
        };
        response.allow_origin = allow_origin;
        response
    }

    fn is_own_host(&self, host: &str) -> bool {
        host == format!("127.0.0.1:{}", self.port) || host == format!("localhost:{}", self.port)
    }

    fn is_own_origin(&self, origin: &str) -> bool {
        origin
            .strip_prefix("http://")
            .is_some_and(|host| self.is_own_host(host))
    }

    fn get(&self, request: &Request<'_>) -> Response {
        let (path, query) = request.url.split_once('?').unwrap_or((request.url, ""));
        let Some(api_path) = path.strip_prefix("/api/") else {
            // The page and its scripts carry no secrets and are loaded by the browser itself,
            // which can't add the token: they are served without it.
            return match web_assets::find(path) {
                Some(asset) => Response::new(200, asset.content_type, asset.bytes.to_vec()),
                None => Response::error(404, "no such file"),
            };
        };
        if !self.has_token(request.authorization) {
            return Response::error(
                401,
                "missing or wrong token: open the link the monitor printed",
            );
        }
        let parts: Vec<String> = api_path.split('/').map(http::percent_decode).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["machines"] => Response::json(200, &self.machines()),
            ["replicas"] => Response::json(200, &self.list_everywhere()),
            ["replicas", name, rest @ ..] => match http::query_value(query, "machine") {
                Some(machine) if machine != self.name() => {
                    self.forward(&machine, name, rest, query)
                }
                _ => self.local(name, rest, query),
            },
            _ => Response::error(404, "no such request"),
        }
    }

    /// Whether `authorization` is `Bearer <token>`. Compared without stopping at the first
    /// difference, so the time taken says nothing about the token.
    fn has_token(&self, authorization: Option<&str>) -> bool {
        let Some(given) = authorization.and_then(|value| value.strip_prefix("Bearer ")) else {
            return false;
        };
        let (given, token) = (given.as_bytes(), self.token.as_bytes());
        let mut difference = given.len() ^ token.len();
        for (a, b) in given.iter().zip(token) {
            difference |= usize::from(a ^ b);
        }
        difference == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::commands::monitor::testing::{self, PORT, TOKEN};

    #[test]
    fn the_api_needs_the_token() {
        let monitor = testing::monitor(&[]);
        for authorization in [
            None,
            Some("Bearer wrong"),
            Some("Bearer secre"),
            Some("secret"),
            Some("Bearer secret2"),
        ] {
            let request = Request {
                authorization,
                ..testing::get("/api/replicas")
            };
            assert_eq!(
                monitor.respond(&request).status,
                401,
                "authorization: {authorization:?}"
            );
        }
        assert_eq!(monitor.respond(&testing::get("/api/replicas")).status, 200);
    }

    #[test]
    fn the_page_is_served_without_the_token() {
        let request = Request {
            authorization: None,
            ..testing::get("/?token=secret")
        };
        let response = testing::monitor(&[]).respond(&request);
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "text/html; charset=utf-8");
        let missing = Request {
            authorization: None,
            ..testing::get("/no/such/file.js")
        };
        assert_eq!(testing::monitor(&[]).respond(&missing).status, 404);
    }

    #[test]
    fn other_hosts_and_sites_are_refused() {
        let monitor = testing::monitor(&[]);
        for host in [
            None,
            Some("evil.example:7700"),
            Some("127.0.0.1:7701"),
            Some("127.0.0.1"),
        ] {
            let request = Request {
                host,
                ..testing::get("/api/replicas")
            };
            assert_eq!(monitor.respond(&request).status, 403, "host: {host:?}");
        }
        let local = Request {
            host: Some("localhost:7700"),
            ..testing::get("/api/replicas")
        };
        assert_eq!(monitor.respond(&local).status, 200);

        let foreign = Request {
            origin: Some("https://evil.example"),
            ..testing::get("/api/replicas")
        };
        assert_eq!(monitor.respond(&foreign).status, 403);
        let own = Request {
            origin: Some("http://127.0.0.1:7700"),
            ..testing::get("/api/replicas")
        };
        let response = monitor.respond(&own);
        assert_eq!((response.status, response.allow_origin), (200, None));
    }

    #[test]
    fn the_development_origin_may_read_and_ask_first() {
        let monitor = testing::monitor(&[]);
        let origin = Some("http://localhost:3000");
        let read = monitor.respond(&Request {
            origin,
            ..testing::get("/api/replicas")
        });
        assert_eq!(read.status, 200);
        assert_eq!(read.allow_origin.as_deref(), origin);

        // The browser's question before the real request carries no token.
        let ask = Request {
            method: Method::Options,
            origin,
            authorization: None,
            ..testing::get("/api/replicas")
        };
        let answer = monitor.respond(&ask);
        assert_eq!(answer.status, 204);
        assert_eq!(answer.allow_origin.as_deref(), origin);

        let without = Monitor::new(&[], TOKEN.to_string(), PORT, None);
        assert_eq!(
            without
                .respond(&Request {
                    origin,
                    ..testing::get("/api/replicas")
                })
                .status,
            403
        );
    }

    #[test]
    fn only_get_is_answered() {
        let monitor = testing::monitor(&[]);
        let post = Request {
            method: Method::Other,
            ..testing::get("/api/replicas")
        };
        assert_eq!(monitor.respond(&post).status, 405);
        let options = Request {
            method: Method::Options,
            ..testing::get("/api/replicas")
        };
        assert_eq!(monitor.respond(&options).status, 405);
    }
}
