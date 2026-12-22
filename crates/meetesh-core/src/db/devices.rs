//! Phones paired with the laptop (see `sync::pairing`). Only a hash of each phone's key is stored.

use rusqlite::params;

use super::Db;
use crate::sync::pairing::hash_key;
use crate::sync::ranges::Ranges;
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
    /// The frames of a phone's listening session that the laptop holds (empty when none are known).
    pub fn phone_frames(&self, device_id: i64, session: &str) -> Result<Ranges> {
        let text: Option<String> = self
            .conn
            .query_row("SELECT ranges FROM phone_frames WHERE device_id = ?1 AND session = ?2", params![device_id, session], |r| r.get(0))
            .ok();
        Ok(text.map(|t| Ranges::from_text(&t)).unwrap_or_default())
    }

    /// Note that late frames `[from, to)` were saved and still wait to become a meeting.
    pub fn phone_late_add(&self, device_id: i64, session: &str, from: u32, to: u32) -> Result<()> {
        let text: Option<String> = self.conn.query_row("SELECT ranges FROM phone_late WHERE device_id = ?1 AND session = ?2", params![device_id, session], |r| r.get(0)).ok();
        let mut r = text.map(|t| Ranges::from_text(&t)).unwrap_or_default();
        r.insert(from, to);
        self.conn.execute(
            "INSERT INTO phone_late (device_id, session, ranges) VALUES (?1, ?2, ?3)
             ON CONFLICT(device_id, session) DO UPDATE SET ranges = excluded.ranges",
            params![device_id, session, r.to_text()],
        )?;
        Ok(())
    }

    /// Take the waiting late stretches of at least `min_frames` frames (they stop waiting); shorter ones stay. Each is
    /// `(device_id, session, from, to)`.
    pub fn phone_late_take(&self, min_frames: u32) -> Result<Vec<(i64, String, u32, u32)>> {
        let rows: Vec<(i64, String, String)> = {
            let mut stmt = self.conn.prepare("SELECT device_id, session, ranges FROM phone_late")?;
            let it = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            it.collect::<std::result::Result<_, _>>()?
        };
        let mut out = vec![];
        for (dev, session, text) in rows {
            let mut keep = Ranges::new();
            for &(a, b) in Ranges::from_text(&text).pairs() {
                if b - a >= min_frames {
                    out.push((dev, session.clone(), a, b));
                } else {
                    keep.insert(a, b);
                }
            }
            if keep.is_empty() {
                self.conn.execute("DELETE FROM phone_late WHERE device_id = ?1 AND session = ?2", params![dev, session])?;
            } else {
                self.conn.execute("UPDATE phone_late SET ranges = ?3 WHERE device_id = ?1 AND session = ?2", params![dev, session, keep.to_text()])?;
            }
        }
        Ok(out)
    }

    /// Replace what is known of the frames the laptop holds for a phone's listening session.
    pub fn phone_frames_set(&self, device_id: i64, session: &str, frames: &Ranges) -> Result<()> {
        self.conn.execute(
            "INSERT INTO phone_frames (device_id, session, ranges) VALUES (?1, ?2, ?3)
             ON CONFLICT(device_id, session) DO UPDATE SET ranges = excluded.ranges",
            params![device_id, session, frames.to_text()],
        )?;
        Ok(())
    }

    /// Note that frames `[from, to)` of a phone's listening session now are on the laptop (merged with what was known).
    pub fn phone_frames_add(&self, device_id: i64, session: &str, from: u32, to: u32) -> Result<()> {
        let mut r = self.phone_frames(device_id, session)?;
        r.insert(from, to);
        self.conn.execute(
            "INSERT INTO phone_frames (device_id, session, ranges) VALUES (?1, ?2, ?3)
             ON CONFLICT(device_id, session) DO UPDATE SET ranges = excluded.ranges",
            params![device_id, session, r.to_text()],
        )?;
        Ok(())
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_stretches_wait_until_long_enough_and_are_taken_once() {
        let db = Db::open_in_memory().unwrap();
        let a = db.add_device("A", "ha", 1).unwrap();
        for n in 1..=30 {
            db.phone_late_add(a, "s1", n, n + 1).unwrap();
        }
        db.phone_late_add(a, "s1", 100, 105).unwrap();
        assert_eq!(db.phone_late_take(20).unwrap(), vec![(a, "s1".to_string(), 1, 31)], "the short stretch stays");
        assert!(db.phone_late_take(20).unwrap().is_empty(), "taken once");
        db.phone_late_add(a, "s1", 105, 130).unwrap();
        assert_eq!(db.phone_late_take(20).unwrap(), vec![(a, "s1".to_string(), 100, 130)], "it grew and joined");
    }

    #[test]
    fn the_frames_the_laptop_holds_are_kept_per_phone_and_session() {
        let db = Db::open_in_memory().unwrap();
        let a = db.add_device("A", "ha", 1).unwrap();
        let b = db.add_device("B", "hb", 2).unwrap();
        assert!(db.phone_frames(a, "s1").unwrap().is_empty());
        db.phone_frames_add(a, "s1", 0, 40).unwrap();
        db.phone_frames_add(a, "s1", 60, 100).unwrap();
        db.phone_frames_add(a, "s1", 40, 60).unwrap();
        db.phone_frames_add(a, "s1", 40, 60).unwrap();
        assert_eq!(db.phone_frames(a, "s1").unwrap().pairs(), &[(0, 100)]);
        assert!(db.phone_frames(a, "s2").unwrap().is_empty());
        assert!(db.phone_frames(b, "s1").unwrap().is_empty());
    }
}

