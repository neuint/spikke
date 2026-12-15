//! A machine's identity on the encrypted link: an Ed25519 key pair in a file only its owner can
//! read, and the public half that other machines list to let it in.

use std::error::Error;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::Path;
use std::str::FromStr;

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, UnparsedPublicKey};
use rcgen::{CertificateParams, KeyPair, PKCS_ED25519};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::platform::error;

/// Size of an Ed25519 public key in bytes.
pub const PUBLIC_KEY_BYTES: usize = 32;

/// Size of an Ed25519 signature in bytes.
pub const SIGNATURE_BYTES: usize = 64;

/// How a public key starts when written out.
const PREFIX: &str = "ed25519:";

/// An Ed25519 public key. Written as `ed25519:` and 64 hex digits.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicKey([u8; PUBLIC_KEY_BYTES]);

impl PublicKey {
    /// The key with these bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; PUBLIC_KEY_BYTES]) -> PublicKey {
        PublicKey(bytes)
    }

    /// The key's bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; PUBLIC_KEY_BYTES] {
        &self.0
    }

    /// Whether `signature` is what the holder of this key's private half signed `message` with.
    #[must_use]
    pub fn verifies(&self, message: &[u8], signature: &[u8]) -> bool {
        UnparsedPublicKey::new(&ED25519, &self.0)
            .verify(message, signature)
            .is_ok()
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{PREFIX}")?;
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

impl FromStr for PublicKey {
    type Err = Box<dyn Error>;

    fn from_str(text: &str) -> error::Result<PublicKey> {
        let bad = || format!("a public key is {PREFIX} and 64 hex digits, got '{text}'");
        let hex = text.strip_prefix(PREFIX).ok_or_else(bad)?;
        if hex.len() != 2 * PUBLIC_KEY_BYTES || !hex.is_ascii() {
            return Err(bad().into());
        }
        let mut bytes = [0u8; PUBLIC_KEY_BYTES];
        for (k, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).map_err(|_| bad())?;
        }
        Ok(PublicKey(bytes))
    }
}

/// A key pair: what a machine proves itself with.
pub struct Identity {
    key_pair: KeyPair,
}

impl Identity {
    /// Makes a new key pair and writes it to the new file `path`, readable by its owner only.
    /// Refuses a path that exists: an identity is never overwritten.
    pub fn create(path: &Path) -> error::Result<Identity> {
        let shown = path.display();
        let key_pair =
            KeyPair::generate_for(&PKCS_ED25519).map_err(|e| format!("making a key pair: {e}"))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("creating {shown}: {e}"))?;
        file.write_all(key_pair.serialize_pem().as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|e| format!("writing {shown}: {e}"))?;
        Ok(Identity { key_pair })
    }

    /// Reads the key pair in `path`. Refuses a file that others than its owner can read, as the
    /// key in it would no longer prove anything.
    pub fn load(path: &Path) -> error::Result<Identity> {
        let shown = path.display();
        let metadata = fs::metadata(path).map_err(|e| format!("opening {shown}: {e}"))?;
        if metadata.mode() & 0o077 != 0 {
            return Err(format!(
                "{shown} can be read by other users, so its key is not secret: run chmod 600 on \
                 it, or make a new key"
            )
            .into());
        }
        let text = fs::read_to_string(path).map_err(|e| format!("reading {shown}: {e}"))?;
        let key_pair = KeyPair::from_pkcs8_pem_and_sign_algo(&text, &PKCS_ED25519)
            .map_err(|e| format!("{shown} is not a key made by spikke key new: {e}"))?;
        Ok(Identity { key_pair })
    }

    /// The public half: what other machines list to let this one in.
    ///
    /// # Panics
    ///
    /// Never for a loaded or created identity: both are Ed25519, whose public key is 32 bytes.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        let bytes: [u8; PUBLIC_KEY_BYTES] = self
            .key_pair
            .public_key_raw()
            .try_into()
            .expect("an Ed25519 public key is 32 bytes");
        PublicKey(bytes)
    }

    /// Signs `message`: anyone with the public key can check it came from this identity,
    /// whoever passes it on.
    pub fn sign(&self, message: &[u8]) -> error::Result<[u8; SIGNATURE_BYTES]> {
        let pair = Ed25519KeyPair::from_pkcs8_maybe_unchecked(&self.key_pair.serialize_der())
            .map_err(|e| format!("reading the key to sign with: {e}"))?;
        let signature: [u8; SIGNATURE_BYTES] = pair
            .sign(message)
            .as_ref()
            .try_into()
            .map_err(|_| "an Ed25519 signature is 64 bytes")?;
        Ok(signature)
    }

    /// A self-signed certificate carrying the public key, and the private key, in the forms TLS
    /// takes. The certificate is only a container: peers look at the key in it, nothing else.
    pub fn certificate(&self) -> error::Result<(CertificateDer<'static>, PrivateKeyDer<'static>)> {
        let certificate = CertificateParams::new(vec!["spikke".to_string()])
            .and_then(|params| params.self_signed(&self.key_pair))
            .map_err(|e| format!("making the certificate for the key: {e}"))?;
        let key = PrivatePkcs8KeyDer::from(self.key_pair.serialize_der());
        Ok((certificate.der().clone(), PrivateKeyDer::Pkcs8(key)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_created_identity_loads_with_the_same_public_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.key");
        let created = Identity::create(&path).expect("create");
        let mode = fs::metadata(&path).expect("metadata").mode();
        assert_eq!(mode & 0o777, 0o600, "only the owner may read the key");
        let loaded = Identity::load(&path).expect("load");
        assert_eq!(loaded.public_key(), created.public_key());
        let other = Identity::create(&dir.path().join("b.key")).expect("create");
        assert_ne!(other.public_key(), created.public_key());
    }

    #[test]
    fn a_signature_is_checked_with_the_public_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let identity = Identity::create(&dir.path().join("a.key")).expect("a key");
        let other = Identity::create(&dir.path().join("b.key")).expect("a key");
        let signature = identity.sign(b"tick 7").expect("signature");
        assert!(identity.public_key().verifies(b"tick 7", &signature));
        assert!(!identity.public_key().verifies(b"tick 8", &signature));
        assert!(!other.public_key().verifies(b"tick 7", &signature));
        assert!(!identity.public_key().verifies(b"tick 7", &signature[..63]));
    }

    #[test]
    fn create_never_overwrites() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.key");
        fs::write(&path, "mine").expect("write");
        let err = Identity::create(&path).err().expect("refused").to_string();
        assert!(err.contains("creating"), "{err}");
        assert_eq!(fs::read_to_string(&path).expect("read"), "mine");
    }

    #[test]
    fn load_refuses_a_key_others_can_read_and_a_file_that_is_no_key() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("a.key");
        Identity::create(&path).expect("create");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
        let err = Identity::load(&path).err().expect("refused").to_string();
        assert!(err.contains("chmod 600"), "{err}");

        let junk = dir.path().join("junk.key");
        fs::write(&junk, "not a key").expect("write");
        fs::set_permissions(&junk, fs::Permissions::from_mode(0o600)).expect("chmod");
        let err = Identity::load(&junk).err().expect("refused").to_string();
        assert!(err.contains("not a key made by spikke"), "{err}");
    }

    #[test]
    fn public_keys_parse_and_display() {
        let text = format!("ed25519:{}", "0f".repeat(32));
        let key: PublicKey = text.parse().expect("a key");
        assert_eq!(key, PublicKey::from_bytes([0x0f; 32]));
        assert_eq!(key.to_string(), text);
        let short = format!("ed25519:{}", "0f".repeat(31));
        let not_hex = format!("ed25519:{}", "zz".repeat(32));
        for bad in ["", "0f0f", "rsa:00", short.as_str(), not_hex.as_str()] {
            assert!(bad.parse::<PublicKey>().is_err(), "{bad:?} should fail");
        }
    }
}
