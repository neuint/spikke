//! What the tests of this folder share.

use crate::platform::identity::Identity;
use crate::platform::link::http::Answer;
use crate::platform::link::peer::Peer;

pub(super) fn identity(dir: &std::path::Path, name: &str) -> Identity {
    Identity::create(&dir.join(name)).expect("a key")
}

pub(super) fn peer(name: &str, address: &str, identity: &Identity) -> Peer {
    Peer {
        name: name.to_string(),
        address: address.to_string(),
        key: identity.public_key(),
    }
}

pub(super) fn json(status: u16, body: &str) -> Answer {
    Answer {
        status,
        content_type: "application/json".to_string(),
        body: body.as_bytes().to_vec(),
    }
}
