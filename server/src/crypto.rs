// Secrets at rest: mailbox passwords, and each message's sender, subject, preview and source,
// are kept encrypted with a key held in a file next to the database (data/secret.key,
// readable by this user only). In clear: the account and mailbox addresses, and each
// message's date and read state. Someone who gets into the machine gets the key too.
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};
use std::path::Path;

pub struct Key(XChaCha20Poly1305);

/// Read the key, or make one the first time.
pub fn load_key(dir: &Path) -> Result<Key, String> {
    let path = dir.join("secret.key");
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            use std::io::Write;
            let mut b = vec![0u8; 32];
            OsRng.fill_bytes(&mut b);
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
            let mut f = o.open(&path).map_err(|e| format!("can't create {}: {e}", path.display()))?;
            f.write_all(&b).map_err(|e| format!("can't write {}: {e}", path.display()))?;
            b
        }
    };
    if bytes.len() != 32 {
        return Err(format!("{} is not a 32-byte key", path.display()));
    }
    Ok(Key(XChaCha20Poly1305::new(chacha20poly1305::Key::from_slice(&bytes))))
}

impl Key {
    /// The nonce (24 bytes) followed by the sealed bytes.
    pub fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut out = nonce.to_vec();
        out.extend(self.0.encrypt(&nonce, plain).expect("encryption does not fail"));
        out
    }

    pub fn seal_str(&self, s: &str) -> Vec<u8> {
        self.seal(s.as_bytes())
    }

    /// Sealed text back; "" when it can't be read.
    pub fn open_str(&self, sealed: &[u8]) -> String {
        self.open(sealed).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    }

    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, String> {
        if sealed.len() < 24 {
            return Err("sealed data too short".into());
        }
        let (n, ct) = sealed.split_at(24);
        self.0.decrypt(XNonce::from_slice(n), ct).map_err(|_| "can't decrypt (wrong key?)".to_string())
    }
}

/// A new sign-in token: what the app keeps, and its hash, which is what the database keeps.
pub fn new_token() -> (String, String) {
    use base64::Engine;
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    let hash = token_hash(&token);
    (token, hash)
}

pub fn token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash_password(pw: &str) -> String {
    use argon2::password_hash::{PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut OsRng);
    argon2::Argon2::default().hash_password(pw.as_bytes(), &salt).expect("argon2 hash").to_string()
}

pub fn check_password(pw: &str, stored: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(stored).map(|h| argon2::Argon2::default().verify_password(pw.as_bytes(), &h).is_ok()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    #[test]
    fn password_round_trip() {
        let h = super::hash_password("motdepasse123");
        assert!(super::check_password("motdepasse123", &h));
        assert!(!super::check_password("autre", &h));
    }
}
