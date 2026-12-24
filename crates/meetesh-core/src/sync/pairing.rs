//! Pairing a phone with the laptop.
//!
//! The laptop makes a [`PairingOffer`]: a random one-time secret that expires in minutes. It is shown as a QR code
//! ([`PairPayload`]). The phone sends the secret back with its name; if it matches (once, in time) the laptop makes a
//! long-lived device key, stores only its SHA-256 hash, and hands the key to the phone, once. Later the phone proves
//! itself with that key; the person can revoke a phone at any time.

use sha2::{Digest, Sha256};

use crate::db::Db;
use crate::{Error, Result};

/// How long a pairing offer can be used.
pub const OFFER_TTL_SECS: i64 = 300;
const MAX_NAME: usize = 60;

/// `n` random bytes as lower-case hex.
pub fn random_hex(n: usize) -> Result<String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| Error::Other(format!("no secure random numbers on this device: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

pub(crate) fn hash_key(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().map(|x| format!("{x:02x}")).collect()
}

/// Equal strings, compared without stopping at the first difference.
pub(crate) fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

/// What the QR code carries: where the laptop is, the one-time secret, and the fingerprint of the laptop's certificate
/// (so the phone talks only to this laptop).
#[derive(Debug, Clone, PartialEq)]
pub struct PairPayload {
    pub host: String,
    pub port: u16,
    pub secret: String,
    pub fingerprint: String,
}

impl PairPayload {
    pub fn to_uri(&self) -> String {
        format!("meetesh://pair?host={}&port={}&secret={}&fp={}", self.host, self.port, self.secret, self.fingerprint)
    }

    pub fn parse(uri: &str) -> Result<PairPayload> {
        let bad = || Error::Other("That is not a Meetesh pairing code".into());
        let q = uri.trim().strip_prefix("meetesh://pair?").ok_or_else(bad)?;
        let (mut host, mut port, mut secret, mut fp) = (None, None, None, None);
        for kv in q.split('&') {
            let (k, v) = kv.split_once('=').ok_or_else(bad)?;
            match k {
                "host" => host = Some(v.to_string()),
                "port" => port = v.parse::<u16>().ok(),
                "secret" => secret = Some(v.to_string()),
                "fp" => fp = Some(v.to_string()),
                _ => {}
            }
        }
        let p = PairPayload { host: host.ok_or_else(bad)?, port: port.ok_or_else(bad)?, secret: secret.ok_or_else(bad)?, fingerprint: fp.ok_or_else(bad)? };
        let hex = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_hexdigit());
        let host_ok = !p.host.is_empty() && p.host.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-' || c == b':');
        if !host_ok || !hex(&p.secret) || !hex(&p.fingerprint) {
            return Err(bad());
        }
        Ok(p)
    }
}

/// A one-time pairing secret. Kept in memory by the shell while the pairing screen is open.
#[derive(Debug)]
pub struct PairingOffer {
    secret: String,
    expires_at: i64,
    used: bool,
}

impl PairingOffer {
    pub fn new(now: i64) -> Result<PairingOffer> {
        Ok(PairingOffer { secret: random_hex(16)?, expires_at: now + OFFER_TTL_SECS, used: false })
    }

    pub fn secret(&self) -> &str {
        &self.secret
    }

    pub fn expires_at(&self) -> i64 {
        self.expires_at
    }

    /// The phone presents the secret and its name. On success the phone's new key is returned (this is the only time
    /// it exists in clear on the laptop) and the offer can never be used again, successful or not after a good guess.
    pub fn redeem(&mut self, db: &Db, secret: &str, device_name: &str, now: i64) -> Result<String> {
        if self.used {
            return Err(Error::Other("This pairing code was already used. Make a new one.".into()));
        }
        if now > self.expires_at {
            return Err(Error::Other("This pairing code expired. Make a new one.".into()));
        }
        if !same(&self.secret, secret.trim()) {
            return Err(Error::Other("The pairing code does not match.".into()));
        }
        let name = device_name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(Error::Other("The phone needs a name of up to 60 characters.".into()));
        }
        let key = random_hex(32)?;
        db.add_device(&name, &hash_key(&key), now)?;
        self.used = true;
        Ok(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_phone_pairs_once_with_the_secret_and_is_known_by_its_key() {
        let db = Db::open_in_memory().unwrap();
        let mut offer = PairingOffer::new(NOW).unwrap();
        assert_eq!(offer.secret().len(), 32);
        let secret = offer.secret().to_string();
        let key = offer.redeem(&db, &secret, "  Naresh's   Pixel ", NOW + 10).unwrap();
        assert_eq!(key.len(), 64);
        let d = db.authenticate_device(&key, NOW + 20).unwrap().expect("known");
        assert_eq!((d.name.as_str(), d.last_seen, d.revoked), ("Naresh's Pixel", NOW + 20, false));
        assert!(db.authenticate_device("00", NOW).unwrap().is_none());
        // the key itself is not stored
        assert!(db.devices().unwrap().iter().all(|d| !d.name.contains(&key)));
        // one time only
        assert!(offer.redeem(&db, &secret, "Another", NOW + 30).is_err());
        assert_eq!(db.devices().unwrap().len(), 1);
    }

    #[test]
    fn a_wrong_secret_an_expired_offer_and_a_bad_name_pair_nothing() {
        let db = Db::open_in_memory().unwrap();
        let mut offer = PairingOffer::new(NOW).unwrap();
        let secret = offer.secret().to_string();
        assert!(offer.redeem(&db, "deadbeef", "Phone", NOW).is_err());
        assert!(offer.redeem(&db, &secret, "   ", NOW).is_err());
        assert!(offer.redeem(&db, &secret, &"x".repeat(61), NOW).is_err());
        assert!(offer.redeem(&db, &secret, "Phone", NOW + OFFER_TTL_SECS + 1).is_err());
        assert!(db.devices().unwrap().is_empty());
        // a good try after the failed ones still works (a wrong guess does not use it up)
        assert!(offer.redeem(&db, &secret, "Phone", NOW + 5).is_ok());
    }

    #[test]
    fn a_revoked_phone_stops_working_at_once() {
        let db = Db::open_in_memory().unwrap();
        let mut offer = PairingOffer::new(NOW).unwrap();
        let s = offer.secret().to_string();
        let key = offer.redeem(&db, &s, "Phone", NOW).unwrap();
        let id = db.devices().unwrap()[0].id;
        db.revoke_device(id).unwrap();
        assert!(db.authenticate_device(&key, NOW + 1).unwrap().is_none());
        assert!(db.devices().unwrap()[0].revoked);
    }

    #[test]
    fn the_qr_payload_round_trips_and_rejects_rubbish() {
        let p = PairPayload { host: "192.168.1.20".into(), port: 47821, secret: "ab12".repeat(8), fingerprint: "cd34".repeat(16) };
        assert_eq!(PairPayload::parse(&p.to_uri()).unwrap(), p);
        for bad in ["", "http://x", "meetesh://pair?host=a&port=1", "meetesh://pair?host=a b&port=1&secret=ab&fp=cd", "meetesh://pair?host=h&port=99999&secret=ab&fp=cd", "meetesh://pair?host=h&port=1&secret=zz&fp=cd"] {
            assert!(PairPayload::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn random_values_differ_and_the_comparison_is_exact() {
        assert_ne!(random_hex(16).unwrap(), random_hex(16).unwrap());
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "abcd") && !same("", "a"));
    }
}
