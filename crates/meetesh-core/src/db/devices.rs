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

/// Which phone frames a meeting recorded with the phone as its microphone covers, and where they sit on the meeting's
/// clock (phase 3b of docs/design/phone-companion.md). Frames are numbered from 1 and last half a second.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PhoneSource {
    pub device_id: i64,
    pub session: String,
    /// The first frame that went into the meeting.
    pub first_seq: u32,
    /// Where on the meeting's clock (ms) that first frame starts.
    pub clock_base_ms: i64,
    /// The last frame that went into the meeting; `None` while it is still being recorded.
    pub last_seq: Option<u32>,
}

const FRAME_MS: i64 = 500;

impl PhoneSource {
    /// Where on the meeting's clock (ms) frame `seq` starts; `None` for a frame before the first one.
    pub fn time_of_frame(&self, seq: u32) -> Option<i64> {
        seq.checked_sub(self.first_seq).map(|n| self.clock_base_ms + n as i64 * FRAME_MS)
    }

    /// The frame that starts at `ms` on the meeting's clock, rounded down; `None` before the first frame.
    pub fn frame_at(&self, ms: i64) -> Option<u32> {
        let n = (ms - self.clock_base_ms).div_euclid(FRAME_MS);
        if ms < self.clock_base_ms {
            return None;
        }
        u32::try_from(n).ok().and_then(|n| self.first_seq.checked_add(n))
    }

    /// Whether the frames `[from, to)` lie entirely inside what the meeting covers. A meeting that is still being
    /// recorded covers nothing yet that can be patched.
    pub fn covers(&self, from: u32, to: u32) -> bool {
        match self.last_seq {
            Some(last) => from >= self.first_seq && to > from && to - 1 <= last,
            None => false,
        }
    }
}

/// How a late stretch of frames `[from, to)` divides: the parts that lie inside a finished meeting's frames, as
/// `(meeting_id, from, to)`, and the frames left over, which belong to no meeting.
pub fn plan_late_stretch(sources: &[(i64, PhoneSource)], from: u32, to: u32) -> (Vec<(i64, u32, u32)>, Vec<(u32, u32)>) {
    let mut inside: Vec<(i64, u32, u32)> = vec![];
    for (id, s) in sources {
        let Some(last) = s.last_seq else { continue };
        let (lo, hi) = (from.max(s.first_seq), to.min(last.saturating_add(1)));
        if lo < hi {
            inside.push((*id, lo, hi));
        }
    }
    inside.sort_by_key(|p| p.1);
    let mut left = vec![];
    let mut at = from;
    for &(_, lo, hi) in &inside {
        if lo > at {
            left.push((at, lo));
        }
        at = at.max(hi);
    }
    if at < to {
        left.push((at, to));
    }
    (inside, left)
}

impl Db {
    /// Note that a meeting is recording with a phone's frames, starting at `first_seq` at `clock_base_ms`. A meeting
    /// that is continued keeps its first note.
    pub fn phone_source_start(&self, meeting_id: i64, device_id: i64, session: &str, first_seq: u32, clock_base_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO meeting_phone_source (meeting_id, device_id, session, first_seq, clock_base_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![meeting_id, device_id, session, first_seq, clock_base_ms],
        )?;
        Ok(())
    }

    /// The recording ended after frame `last_seq`.
    pub fn phone_source_finish(&self, meeting_id: i64, last_seq: u32) -> Result<()> {
        self.conn.execute("UPDATE meeting_phone_source SET last_seq = ?2 WHERE meeting_id = ?1", params![meeting_id, last_seq])?;
        Ok(())
    }

    /// Seconds of sound that reached a meeting late from the phone and were put into it (0 = none, or told already).
    pub fn phone_added_secs(&self, meeting_id: i64) -> Result<u32> {
        Ok(self.get_setting(&format!("phone.added.{meeting_id}"))?.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    /// Note that `secs` more seconds of late phone sound were put into the meeting.
    pub fn phone_added_add(&self, meeting_id: i64, secs: u32) -> Result<()> {
        let total = self.phone_added_secs(meeting_id)?.saturating_add(secs);
        self.set_setting(&format!("phone.added.{meeting_id}"), &total.to_string())
    }

    /// The person has seen it, or wrote the notes again.
    pub fn phone_added_clear(&self, meeting_id: i64) -> Result<()> {
        self.set_setting(&format!("phone.added.{meeting_id}"), "0")
    }

    /// Every meeting that was recorded from this phone session, with where its frames sit.
    pub fn phone_sources_of(&self, device_id: i64, session: &str) -> Result<Vec<(i64, PhoneSource)>> {
        let mut stmt = self.conn.prepare(
            "SELECT meeting_id, first_seq, clock_base_ms, last_seq FROM meeting_phone_source WHERE device_id = ?1 AND session = ?2 ORDER BY first_seq",
        )?;
        let rows = stmt.query_map(params![device_id, session], |r| {
            Ok((r.get(0)?, PhoneSource { device_id, session: session.to_string(), first_seq: r.get(1)?, clock_base_ms: r.get(2)?, last_seq: r.get(3)? }))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn phone_source(&self, meeting_id: i64) -> Result<Option<PhoneSource>> {
        Ok(self
            .conn
            .query_row(
                "SELECT device_id, session, first_seq, clock_base_ms, last_seq FROM meeting_phone_source WHERE meeting_id = ?1",
                params![meeting_id],
                |r| Ok(PhoneSource { device_id: r.get(0)?, session: r.get(1)?, first_seq: r.get(2)?, clock_base_ms: r.get(3)?, last_seq: r.get(4)? }),
            )
            .ok())
    }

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
    fn a_meetings_phone_frames_map_to_its_clock_and_back() {
        let db = Db::open_in_memory().unwrap();
        let a = db.add_device("A", "ha", 1).unwrap();
        let m = db.create_meeting(Some("Standup")).unwrap().id;
        assert!(db.phone_source(m).unwrap().is_none());
        db.phone_source_start(m, a, "s1", 41, 60_000).unwrap();
        db.phone_source_start(m, a, "s1", 99, 1).unwrap(); // continuing keeps the first note
        let src = db.phone_source(m).unwrap().unwrap();
        assert_eq!((src.first_seq, src.clock_base_ms, src.last_seq), (41, 60_000, None));
        assert_eq!(src.time_of_frame(41), Some(60_000));
        assert_eq!(src.time_of_frame(43), Some(61_000));
        assert_eq!(src.time_of_frame(40), None);
        assert_eq!(src.frame_at(61_249), Some(43));
        assert_eq!(src.frame_at(59_999), None);
        assert!(!src.covers(41, 50), "still recording: nothing to patch yet");
        db.phone_source_finish(m, 100).unwrap();
        let src = db.phone_source(m).unwrap().unwrap();
        assert!(src.covers(41, 101) && src.covers(60, 70));
        assert!(!src.covers(40, 50) && !src.covers(90, 102) && !src.covers(70, 70));
    }

    #[test]
    fn late_lines_fall_into_the_transcript_by_time_without_repeats() {
        use crate::asr::TranscriptSegment as T;
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap().id;
        db.replace_transcript(m, "fake", &[T::new(0, 2000, "first"), T::new(30_000, 32_000, "last")]).unwrap();
        let added = db.add_late_lines(m, vec![T::new(10_000, 12_000, "in the gap"), T::new(30_500, 31_500, "LAST")]).unwrap();
        assert_eq!(added, 1, "the repeat of 'last' is left out");
        let texts: Vec<String> = db.get_transcript(m).unwrap().into_iter().map(|s| s.text).collect();
        assert_eq!(texts, ["first", "in the gap", "last"]);
    }

    #[test]
    fn a_late_stretch_is_divided_between_the_meetings_it_overlaps_and_what_is_left() {
        let src = |first, last| PhoneSource { device_id: 1, session: "s".into(), first_seq: first, clock_base_ms: 0, last_seq: last };
        let sources = vec![(10, src(1, Some(100))), (11, src(200, Some(300))), (12, src(400, None))];
        // wholly inside one meeting
        assert_eq!(plan_late_stretch(&sources, 20, 60), (vec![(10, 20, 60)], vec![]));
        // runs from a meeting into the gap after it, then into the next meeting
        assert_eq!(plan_late_stretch(&sources, 90, 250), (vec![(10, 90, 101), (11, 200, 250)], vec![(101, 200)]));
        // a meeting still recording claims nothing; frames before the first meeting are left
        assert_eq!(plan_late_stretch(&sources, 410, 450), (vec![], vec![(410, 450)]));
        assert_eq!(plan_late_stretch(&[], 5, 9), (vec![], vec![(5, 9)]));
        // the last frame of a meeting is included, the next one is not
        assert_eq!(plan_late_stretch(&sources, 100, 102), (vec![(10, 100, 101)], vec![(101, 102)]));
    }

    #[test]
    fn the_meetings_of_a_phone_session_are_listed_in_order() {
        let db = Db::open_in_memory().unwrap();
        let a = db.add_device("A", "ha", 1).unwrap();
        let (m1, m2, m3) = (db.create_meeting(Some("1")).unwrap().id, db.create_meeting(Some("2")).unwrap().id, db.create_meeting(Some("3")).unwrap().id);
        db.phone_source_start(m2, a, "s1", 200, 0).unwrap();
        db.phone_source_start(m1, a, "s1", 1, 0).unwrap();
        db.phone_source_start(m3, a, "s2", 1, 0).unwrap();
        db.phone_source_finish(m1, 100).unwrap();
        let got = db.phone_sources_of(a, "s1").unwrap();
        assert_eq!(got.iter().map(|(id, s)| (*id, s.first_seq, s.last_seq)).collect::<Vec<_>>(), vec![(m1, 1, Some(100)), (m2, 200, None)]);
    }

    #[test]
    fn late_phone_sound_added_to_a_meeting_is_counted_until_seen() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap().id;
        assert_eq!(db.phone_added_secs(m).unwrap(), 0);
        db.phone_added_add(m, 30).unwrap();
        db.phone_added_add(m, 45).unwrap();
        assert_eq!(db.phone_added_secs(m).unwrap(), 75);
        db.phone_added_clear(m).unwrap();
        assert_eq!(db.phone_added_secs(m).unwrap(), 0);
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

