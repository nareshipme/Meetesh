use sha2::{Digest, Sha256};

/// The laptop's self-signed certificate and its private key. The phone trusts exactly this certificate, by the
/// SHA-256 fingerprint carried in the QR code, so no certificate authority is involved.
#[derive(Clone)]
pub struct Identity {
    pub(crate) cert_der: Vec<u8>,
    pub(crate) key_der: Vec<u8>,
}

impl Identity {
    pub fn generate() -> Result<Identity, String> {
        let ck = rcgen::generate_simple_self_signed(vec!["meetesh.local".to_string()]).map_err(|e| e.to_string())?;
        Ok(Identity { cert_der: ck.cert.der().to_vec(), key_der: ck.key_pair.serialize_der() })
    }

    /// Lower-case hex SHA-256 of the certificate, as written in the QR code.
    pub fn fingerprint(&self) -> String {
        fingerprint_of(&self.cert_der)
    }

    /// For keeping it in the app data folder (the same certificate must be used every time, or paired phones stop trusting).
    pub fn to_json(&self) -> String {
        serde_json::json!({ "cert": hex(&self.cert_der), "key": hex(&self.key_der) }).to_string()
    }

    pub fn from_json(text: &str) -> Result<Identity, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let get = |k: &str| v.get(k).and_then(|x| x.as_str()).and_then(unhex).ok_or_else(|| format!("missing {k}"));
        Ok(Identity { cert_der: get("cert")?, key_der: get("key")? })
    }
}

pub(crate) fn fingerprint_of(der: &[u8]) -> String {
    hex(&Sha256::digest(der))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identity_survives_being_saved_and_has_a_stable_fingerprint() {
        let a = Identity::generate().unwrap();
        let b = Identity::from_json(&a.to_json()).unwrap();
        assert_eq!(a.fingerprint(), b.fingerprint());
        assert_eq!(a.fingerprint().len(), 64);
        assert_ne!(a.fingerprint(), Identity::generate().unwrap().fingerprint(), "each one is new");
        assert!(Identity::from_json("{}").is_err());
        assert!(Identity::from_json("nonsense").is_err());
    }
}
