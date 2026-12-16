//! Which pages a browser may connect from. A browser lets any page open a WebSocket to this
//! machine and says which page asked in `Origin`; a page of another site must not reach a run.
//! A client that isn't a browser sends no `Origin`.

/// Whether `origin`, the `Origin` header of a handshake, is a page served by this machine:
/// `http` or `https` from `localhost`, `127.0.0.1` or `[::1]`, on any port.
#[must_use]
pub(super) fn is_local(origin: &str) -> bool {
    let Some(host) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let host = match host.rsplit_once(':') {
        Some((name, port)) if !name.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_of_this_machine_are_local() {
        for local in [
            "http://localhost:3000",
            "http://127.0.0.1",
            "https://[::1]:8080",
        ] {
            assert!(is_local(local), "{local}");
        }
        let elsewhere = [
            "https://example.com",
            "http://localhost.example.com",
            "http://127.0.0.1.example.com:80",
            "file://",
            "null",
            "http://[::1]x:1",
        ];
        for other in elsewhere {
            assert!(!is_local(other), "{other}");
        }
    }
}
