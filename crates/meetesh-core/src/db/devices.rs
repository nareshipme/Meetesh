//! Phones paired with the laptop (see `sync::pairing`). Only a hash of each phone's key is stored.

use rusqlite::params;

use super::Db;
use crate::sync::pairing::hash_key;
use crate::Result;

/// A phone the person paired.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    /// When it last connected (0 = never since pairing).
    pub last_seen: i64,
    pub revoked: bool,
}

impl Db {
    pub(crate) fn add_device(&self, name: &str, key_hash: &str, now: i64) -> Result<i64> {
        self.conn.execute("INSERT INTO paired_devices (name, key_hash, created_at, last_seen, revoked) VALUES (?1, ?2, ?3, 0, 0)", params![name, key_hash, now])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The paired phones, newest first.
    pub fn devices(&self) -> Result<Vec<Device>> {
        let mut stmt = self.conn.prepare("SELECT id, name, created_at, last_seen, revoked FROM paired_devices ORDER BY created_at DESC, id DESC")?;
        let rows = stmt.query_map([], |r| Ok(Device { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, last_seen: r.get(3)?, revoked: r.get::<_, i64>(4)? != 0 }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The phone this key belongs to, if it is paired and not revoked (and note that it connected).
    pub fn authenticate_device(&self, key: &str, now: i64) -> Result<Option<Device>> {
        let h = hash_key(key.trim());
        let id: Option<i64> = self.conn.query_row("SELECT id FROM paired_devices WHERE key_hash = ?1 AND revoked = 0", params![h], |r| r.get(0)).ok();
        let Some(id) = id else { return Ok(None) };
        self.conn.execute("UPDATE paired_devices SET last_seen = ?2 WHERE id = ?1", params![id, now])?;
        Ok(self.devices()?.into_iter().find(|d| d.id == id))
    }

    /// Stop trusting a phone. Its key stops working at once; the entry stays in the list as revoked.
    pub fn revoke_device(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE paired_devices SET revoked = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }
}

