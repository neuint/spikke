//! Another machine of the link: its name, address and public key, and the peers file that
//! lists them.

use crate::platform::error;
use crate::platform::identity::PublicKey;

/// Another machine: what to call it, where it listens, and the key it must prove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The name this machine knows it by.
    pub name: String,
    /// `host:port` of its link listener.
    pub address: String,
    /// Its public key.
    pub key: PublicKey,
}

/// Parses a peers file: one peer per line as `NAME ADDRESS KEY`, with `#` starting a comment.
///
/// Names are letters, digits, `.`, `_` and `-`, and each name and each key appears once.
pub fn parse_peers(text: &str) -> error::Result<Vec<Peer>> {
    let mut peers: Vec<Peer> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let place = format!("line {}", number + 1);
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, address, key] = fields.as_slice() else {
            return Err(format!(
                "{place}: a peer is NAME ADDRESS KEY, like 'fra fra.example.net:7701 \
                 ed25519:…', got '{line}'"
            )
            .into());
        };
        if !is_name(name) {
            return Err(format!(
                "{place}: a name is made of letters, digits, '.', '_' and '-', got '{name}'"
            )
            .into());
        }
        if !is_address(address) {
            return Err(format!("{place}: an address is HOST:PORT, got '{address}'").into());
        }
        let key: PublicKey = key.parse().map_err(|e| format!("{place}: {e}"))?;
        if peers.iter().any(|peer| peer.name == *name) {
            return Err(format!("{place}: the name '{name}' is used twice").into());
        }
        if peers.iter().any(|peer| peer.key == key) {
            return Err(format!("{place}: the key of '{name}' is listed twice").into());
        }
        peers.push(Peer {
            name: (*name).to_string(),
            address: (*address).to_string(),
            key,
        });
    }
    Ok(peers)
}

/// Whether `name` can name a machine: letters, digits, `.`, `_` and `-`, so it needs no escaping
/// anywhere it is written.
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// Whether `address` is `HOST:PORT`: a host that isn't empty, without spaces, and a port number.
#[must_use]
pub fn is_address(address: &str) -> bool {
    address.rsplit_once(':').is_some_and(|(host, port)| {
        !host.is_empty() && !address.contains(char::is_whitespace) && port.parse::<u16>().is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peers_files_parse() {
        let key = format!("ed25519:{}", "ab".repeat(32));
        let other = format!("ed25519:{}", "cd".repeat(32));
        let text = format!(
            "# the others\nfra fra.example.net:7701 {key}\n\niad 10.0.0.2:7701 {other} # east\n"
        );
        let peers = parse_peers(&text).expect("peers");
        assert_eq!(peers.len(), 2);
        assert_eq!(peers[0].name, "fra");
        assert_eq!(peers[0].address, "fra.example.net:7701");
        assert_eq!(peers[1].key, other.parse().expect("a key"));
        assert_eq!(parse_peers("").expect("empty"), []);

        let error = |text: String| parse_peers(&text).unwrap_err().to_string();
        assert!(error(format!("fra {key}")).contains("NAME ADDRESS KEY"));
        assert!(error(format!("fr/a h:1 {key}")).contains("a name is made of"));
        assert!(error(format!("fra host {key}")).contains("HOST:PORT"));
        assert!(is_address("fra.example.net:7701") && is_address("[::1]:7701"));
        for bad in ["host", ":7701", "host:", "host:port", "host:70000", "a b:1"] {
            assert!(!is_address(bad), "{bad}");
        }
        assert!(error("fra h:1 ed25519:00".to_string()).contains("64 hex digits"));
        assert!(error(format!("a h:1 {key}\na h:2 {other}")).contains("line 2: the name"));
        assert!(error(format!("a h:1 {key}\nb h:2 {key}")).contains("listed twice"));
    }
}
