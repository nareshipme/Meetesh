//! Tracks of work in the database (see `crate::tracks`). A track is a thread of work that comes back across
//! meetings; a meeting can touch several. Everything is made automatically and every correction can be undone:
//! `snapshot` takes a copy of the three tables before a change and `restore` puts it back.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{clean_name, now, Db};
use crate::{Error, Result};

/// Segment states. `assigned`: part of a track. `candidate`: a topic that belongs to no track yet (it may become
/// one if it comes back). `unfiled`: the person took it out of a track; it is never put back there.
pub mod seg_state {
    pub const ASSIGNED: &str = "assigned";
    pub const CANDIDATE: &str = "candidate";
    pub const UNFILED: &str = "unfiled";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: i64,
    pub name: String,
    /// "auto" (words counted by the app), "model" (written by the notes model) or "user" (a name the person chose is never replaced).
    pub name_source: String,
    pub summary: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub meetings: u32,
    pub open_actions: u32,
    /// "none", "now", "next" or "later". Set by the person; the app only suggests.
    pub priority: String,
    /// Done / In progress / Blocked on / Next step / Changed, five lines (see `tracks::commitments`).
    pub status: String,
    /// What the person says the track is about ("" for tracks found by the app).
    pub description: String,
    /// Place inside its Now / Next / Later column, lowest first; ties keep the most recently touched thread on top.
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackSegment {
    pub id: i64,
    pub track_id: Option<i64>,
    pub meeting_id: i64,
    pub meeting_title: String,
    pub meeting_at: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub excerpt: String,
    pub words: u32,
    pub state: String,
    pub rejected_from: Option<i64>,
    /// Put here by the person: filing the meeting again keeps it.
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackAction {
    pub id: i64,
    pub track_id: Option<i64>,
    pub meeting_id: i64,
    pub text: String,
    pub done: bool,
    /// A later meeting seems to say this is done; the person decides.
    pub closed_hint: String,
    pub created_at: i64,
    /// Who it is for and who asked, when the words said so; empty otherwise.
    pub owner: String,
    pub asker: String,
    /// The day it is due (midnight UTC), when the words gave one.
    pub due_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackDetail {
    pub track: Track,
    pub segments: Vec<TrackSegment>,
    pub actions: Vec<TrackAction>,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    tracks: Vec<(i64, String, String, String, i64, i64, String, String, String, i64)>,
    segments: Vec<(i64, Option<i64>, i64, i64, i64, String, u32, String, Option<i64>, i64)>,
    actions: Vec<(i64, Option<i64>, i64, String, bool, String, i64, String, String, Option<i64>, i64, String)>,
}

const SEG_COLS: &str = "s.id, s.track_id, s.meeting_id, m.title, m.created_at, s.start_ms, s.end_ms, s.excerpt, s.words, s.state, s.rejected_from, s.pinned";

fn seg_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TrackSegment> {
    Ok(TrackSegment {
        id: r.get(0)?,
        track_id: r.get(1)?,
        meeting_id: r.get(2)?,
        meeting_title: r.get(3)?,
        meeting_at: r.get(4)?,
        start_ms: r.get(5)?,
        end_ms: r.get(6)?,
        excerpt: r.get(7)?,
        words: r.get(8)?,
        state: r.get(9)?,
        rejected_from: r.get(10)?,
        pinned: r.get::<_, i64>(11)? != 0,
    })
}

fn action_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TrackAction> {
    Ok(TrackAction { id: r.get(0)?, track_id: r.get(1)?, meeting_id: r.get(2)?, text: r.get(3)?, done: r.get::<_, i64>(4)? != 0, closed_hint: r.get(5)?, created_at: r.get(6)?, owner: r.get(7)?, asker: r.get(8)?, due_at: r.get(9)? })
}

impl Db {
    pub fn tracks(&self) -> Result<Vec<Track>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id, t.name, t.name_source, t.summary, t.created_at, t.updated_at,
                    (SELECT COUNT(DISTINCT meeting_id) FROM track_segments WHERE track_id = t.id AND state = 'assigned'),
                    (SELECT COUNT(*) FROM track_actions WHERE track_id = t.id AND done = 0 AND hold < 2),
                    t.priority, t.status, t.description, t.sort_order
               FROM tracks t ORDER BY t.updated_at DESC, t.id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Track { id: r.get(0)?, name: r.get(1)?, name_source: r.get(2)?, summary: r.get(3)?, created_at: r.get(4)?, updated_at: r.get(5)?, meetings: r.get(6)?, open_actions: r.get(7)?, priority: r.get(8)?, status: r.get(9)?, description: r.get(10)?, sort_order: r.get(11)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn track_detail(&self, id: i64) -> Result<TrackDetail> {
        let track = self.tracks()?.into_iter().find(|t| t.id == id).ok_or_else(|| Error::Other("No such track".into()))?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SEG_COLS} FROM track_segments s JOIN meetings m ON m.id = s.meeting_id
              WHERE s.track_id = ?1 AND s.state = 'assigned' ORDER BY m.created_at DESC, s.start_ms"
        ))?;
        let segments = stmt.query_map(params![id], seg_row)?.collect::<std::result::Result<_, _>>()?;
        let mut stmt = self.conn.prepare("SELECT id, track_id, meeting_id, text, done, closed_hint, created_at, owner, asker, due_at FROM track_actions WHERE track_id = ?1 AND hold < 2 ORDER BY done, created_at DESC, id DESC")?;
        let actions = stmt.query_map(params![id], action_row)?.collect::<std::result::Result<_, _>>()?;
        Ok(TrackDetail { track, segments, actions })
    }

    /// Segments of one meeting (to show which tracks it touched), and of the stored candidates.
    pub fn track_segments_of_meeting(&self, meeting_id: i64) -> Result<Vec<TrackSegment>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {SEG_COLS} FROM track_segments s JOIN meetings m ON m.id = s.meeting_id WHERE s.meeting_id = ?1 ORDER BY s.start_ms"))?;
        let rows: Vec<_> = stmt.query_map(params![meeting_id], seg_row)?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// Every action that came out of one meeting (also those not filed under a thread), open ones first.
    pub fn meeting_actions(&self, meeting_id: i64) -> Result<Vec<TrackAction>> {
        let mut stmt = self.conn.prepare("SELECT id, track_id, meeting_id, text, done, closed_hint, created_at, owner, asker, due_at FROM track_actions WHERE meeting_id = ?1 AND hold < 2 ORDER BY done, id")?;
        let rows: Vec<_> = stmt.query_map(params![meeting_id], action_row)?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn candidate_segments(&self) -> Result<Vec<TrackSegment>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {SEG_COLS} FROM track_segments s JOIN meetings m ON m.id = s.meeting_id WHERE s.state = 'candidate' ORDER BY m.created_at DESC LIMIT 200"))?;
        let rows: Vec<_> = stmt.query_map([], seg_row)?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn track_actions_open(&self, track_id: i64) -> Result<Vec<TrackAction>> {
        let mut stmt = self.conn.prepare("SELECT id, track_id, meeting_id, text, done, closed_hint, created_at, owner, asker, due_at FROM track_actions WHERE track_id = ?1 AND done = 0 AND hold < 2")?;
        let rows: Vec<_> = stmt.query_map(params![track_id], action_row)?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn create_track(&self, name: &str, user_named: bool) -> Result<i64> {
        let name = clean_name(name)?;
        if name.is_empty() {
            return Err(Error::Other("A track needs a name".into()));
        }
        let t = now();
        self.conn.execute("INSERT INTO tracks (name, name_source, summary, created_at, updated_at) VALUES (?1, ?2, '', ?3, ?3)", params![name, if user_named { "user" } else { "auto" }, t])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// A title written by the notes model. Never replaces a name the person chose; says whether it was used.
    pub fn set_model_track_name(&self, id: i64, name: &str) -> Result<bool> {
        let name = clean_name(name)?;
        if name.is_empty() {
            return Ok(false);
        }
        let n = self.conn.execute("UPDATE tracks SET name = ?1, name_source = 'model' WHERE id = ?2 AND name_source <> 'user'", params![name, id])?;
        Ok(n > 0)
    }

    /// What the title writer is shown: the track's own text, a few excerpts (newest first) and its open actions.
    pub fn track_title_input(&self, id: i64) -> Result<(String, String, String, Vec<String>, Vec<String>)> {
        let d = self.track_detail(id)?;
        let excerpts = d.segments.iter().take(4).map(|s| s.excerpt.clone()).collect();
        let actions = d.actions.iter().filter(|a| !a.done).take(5).map(|a| a.text.clone()).collect();
        Ok((d.track.name, d.track.description, d.track.summary, excerpts, actions))
    }

    /// A track the person starts by hand, with a line or two on what it is about.
    pub fn create_track_described(&self, name: &str, description: &str) -> Result<i64> {
        let id = self.create_track(name, true)?;
        self.set_track_description(id, description)?;
        Ok(id)
    }

    pub fn set_track_description(&self, id: i64, description: &str) -> Result<()> {
        let d: String = description.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(600).collect();
        let n = self.conn.execute("UPDATE tracks SET description = ?1, updated_at = ?2 WHERE id = ?3", params![d, now(), id])?;
        if n == 0 {
            return Err(Error::Other("No such track".into()));
        }
        Ok(())
    }

    /// Meetings that have a transcript but have never been looked at for tracks, oldest first (tracks form in the order
    /// the meetings happened).
    pub fn meetings_not_yet_filed(&self) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id FROM meetings m
              WHERE m.status <> 'recording'
                AND EXISTS (SELECT 1 FROM transcript_segments t WHERE t.meeting_id = m.id)
                AND NOT EXISTS (SELECT 1 FROM track_segments s WHERE s.meeting_id = m.id)
              ORDER BY m.created_at, m.id",
        )?;
        let ids = stmt.query_map([], |r| r.get::<_, i64>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    /// Every meeting with a transcript, oldest first (to look at all of them again).
    pub fn meetings_with_transcript(&self) -> Result<Vec<i64>> {
        let mut stmt = self.conn.prepare("SELECT m.id FROM meetings m WHERE m.status <> 'recording' AND EXISTS (SELECT 1 FROM transcript_segments t WHERE t.meeting_id = m.id) ORDER BY m.created_at, m.id")?;
        let ids = stmt.query_map([], |r| r.get::<_, i64>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(ids)
    }

    pub fn rename_track(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        if name.is_empty() {
            return Err(Error::Other("A track needs a name".into()));
        }
        self.conn.execute("UPDATE tracks SET name = ?1, name_source = 'user' WHERE id = ?2", params![name, id])?;
        Ok(())
    }

    pub fn set_track_summary(&self, id: i64, summary: &str) -> Result<()> {
        self.conn.execute("UPDATE tracks SET summary = ?1, updated_at = ?2 WHERE id = ?3", params![summary, now(), id])?;
        Ok(())
    }

    /// Put `from`'s segments and actions into `into`, and remove `from`.
    pub fn merge_tracks(&self, from: i64, into: i64) -> Result<()> {
        if from == into {
            return Err(Error::Other("Choose two different tracks".into()));
        }
        self.conn.execute("UPDATE track_segments SET track_id = ?1 WHERE track_id = ?2", params![into, from])?;
        self.conn.execute("UPDATE track_segments SET rejected_from = ?1 WHERE rejected_from = ?2", params![into, from])?;
        self.conn.execute("UPDATE track_actions SET track_id = ?1 WHERE track_id = ?2", params![into, from])?;
        self.conn.execute("DELETE FROM tracks WHERE id = ?1", params![from])?;
        self.conn.execute("UPDATE tracks SET updated_at = ?1 WHERE id = ?2", params![now(), into])?;
        Ok(())
    }

    /// Remove a track. Its segments become candidates again (they may form a track later), its actions lose their track.
    pub fn delete_track(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE track_segments SET state = 'unfiled' WHERE track_id = ?1", params![id])?;
        self.conn.execute("DELETE FROM tracks WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Remove several tracks at once (all or none).
    pub fn delete_tracks(&self, ids: &[i64]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.delete_track(*id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Merge several tracks into one (all or none). `into` may be among `from`; it is left alone.
    pub fn merge_tracks_into(&self, from: &[i64], into: i64) -> Result<()> {
        let from: Vec<i64> = from.iter().copied().filter(|f| *f != into).collect();
        if from.is_empty() {
            return Err(Error::Other("Choose at least two different tracks".into()));
        }
        let tx = self.conn.unchecked_transaction()?;
        for f in from {
            self.merge_tracks(f, into)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Set the priority of several tracks at once (all or none).
    pub fn set_tracks_priority(&self, ids: &[i64], priority: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.set_track_priority(*id, priority)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Tick or untick several action items at once.
    pub fn set_actions_done(&self, ids: &[i64], done: bool) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.set_action_done(*id, done)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Remove several action items at once (see `delete_action`).
    pub fn delete_actions(&self, ids: &[i64]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.delete_action(*id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Move some of a track's segments (and nothing else) into a new track.
    pub fn split_track(&self, id: i64, segment_ids: &[i64], new_name: &str) -> Result<i64> {
        let new = self.create_track(new_name, true)?;
        for s in segment_ids {
            self.conn.execute("UPDATE track_segments SET track_id = ?1 WHERE id = ?2 AND track_id = ?3", params![new, s, id])?;
        }
        Ok(new)
    }

    /// "Not this track": the segment leaves the track and is never put back in it.
    pub fn reject_segment(&self, segment_id: i64) -> Result<()> {
        self.conn.execute("UPDATE track_segments SET rejected_from = track_id, track_id = NULL, state = 'unfiled' WHERE id = ?1", params![segment_id])?;
        Ok(())
    }

    pub fn move_segment(&self, segment_id: i64, track_id: i64) -> Result<()> {
        self.conn.execute("UPDATE track_segments SET track_id = ?1, state = 'assigned' WHERE id = ?2", params![track_id, segment_id])?;
        Ok(())
    }

    pub fn set_action_done(&self, id: i64, done: bool) -> Result<()> {
        self.conn.execute("UPDATE track_actions SET done = ?1, closed_hint = '' WHERE id = ?2", params![done as i64, id])?;
        Ok(())
    }

    pub fn set_action_hint(&self, id: i64, hint: &str) -> Result<()> {
        self.conn.execute("UPDATE track_actions SET closed_hint = ?1 WHERE id = ?2", params![hint, id])?;
        Ok(())
    }

    pub fn add_track_segment(&self, track_id: Option<i64>, meeting_id: i64, start_ms: i64, end_ms: i64, excerpt: &str, words: u32, state: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO track_segments (track_id, meeting_id, start_ms, end_ms, excerpt, words, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![track_id, meeting_id, start_ms, end_ms, excerpt, words, state],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The person says this stretch belongs to this track. Whatever the app had filed over the same stretch of the meeting is
    /// replaced; filing the meeting again keeps it.
    pub fn pin_segment(&self, track_id: i64, meeting_id: i64, start_ms: i64, end_ms: i64, excerpt: &str, words: u32) -> Result<i64> {
        self.drop_overlapping(Some(track_id), meeting_id, start_ms, end_ms)?;
        self.conn.execute(
            "INSERT INTO track_segments (track_id, meeting_id, start_ms, end_ms, excerpt, words, state, pinned) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'assigned', 1)",
            params![track_id, meeting_id, start_ms, end_ms, excerpt, words],
        )?;
        self.conn.execute("UPDATE tracks SET updated_at = ?1 WHERE id = ?2", params![now(), track_id])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The person says this stretch is not about this track: it is not offered for it again.
    pub fn reject_for_track(&self, track_id: i64, meeting_id: i64, start_ms: i64, end_ms: i64, excerpt: &str, words: u32) -> Result<()> {
        self.conn.execute(
            "INSERT INTO track_segments (track_id, meeting_id, start_ms, end_ms, excerpt, words, state, rejected_from) VALUES (NULL, ?1, ?2, ?3, ?4, ?5, 'unfiled', ?6)",
            params![meeting_id, start_ms, end_ms, excerpt, words, track_id],
        )?;
        Ok(())
    }

    /// Remove the app's own filing over a stretch (not what the person pinned, and not what they rejected for other tracks).
    fn drop_overlapping(&self, track_id: Option<i64>, meeting_id: i64, start_ms: i64, end_ms: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM track_segments WHERE meeting_id = ?1 AND start_ms < ?3 AND ?2 < end_ms AND pinned = 0
               AND (state IN ('assigned','candidate') OR (state = 'unfiled' AND rejected_from IS ?4))",
            params![meeting_id, start_ms, end_ms, track_id],
        )?;
        Ok(())
    }

    /// Who owns an action, who asked for it and when it is due (what the words said; the person can correct it).
    pub fn set_action_details(&self, id: i64, owner: &str, asker: &str, due_at: Option<i64>) -> Result<()> {
        self.conn.execute("UPDATE track_actions SET owner = ?2, asker = ?3, due_at = ?4 WHERE id = ?1", params![id, owner, asker, due_at])?;
        Ok(())
    }

    /// Put a thread in a Now / Next / Later column at a place: just before `before` (a thread of that column), or at the
    /// end when `before` is `None`. The column is numbered again so the order is exact; other columns are not touched.
    pub fn place_track(&self, id: i64, priority: &str, before: Option<i64>) -> Result<()> {
        if !["now", "next", "later"].contains(&priority) {
            return Err(Error::Other("Place a thread in Now, Next or Later".into()));
        }
        let tracks = self.tracks()?;
        if !tracks.iter().any(|t| t.id == id) {
            return Err(Error::Other("No such thread".into()));
        }
        let mut lane: Vec<&Track> = tracks.iter().filter(|t| t.priority == priority && t.id != id).collect();
        lane.sort_by_key(|t| t.sort_order); // stable: equal values keep the list's most-recent-first order
        let mut ids: Vec<i64> = lane.iter().map(|t| t.id).collect();
        let at = before.and_then(|b| ids.iter().position(|x| *x == b)).unwrap_or(ids.len());
        ids.insert(at, id);
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE tracks SET priority = ?2 WHERE id = ?1", params![id, priority])?;
        for (i, tid) in ids.iter().enumerate() {
            tx.execute("UPDATE tracks SET sort_order = ?2 WHERE id = ?1", params![tid, (i as i64) * 10])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The priority of a track: `none`, `now`, `next` or `later`. Only the person sets it.
    pub fn set_track_priority(&self, id: i64, priority: &str) -> Result<()> {
        if !["none", "now", "next", "later"].contains(&priority) {
            return Err(Error::Other("Priority is none, now, next or later".into()));
        }
        self.conn.execute("UPDATE tracks SET priority = ?2 WHERE id = ?1", params![id, priority])?;
        Ok(())
    }

    /// The five-line status of a track (does not count as a change of the track).
    pub fn set_track_status(&self, id: i64, status: &str) -> Result<()> {
        self.conn.execute("UPDATE tracks SET status = ?2 WHERE id = ?1", params![id, status])?;
        Ok(())
    }

    /// Change what an action item says. It then survives filing its meeting again (and the original wording is not added back).
    pub fn edit_action(&self, id: i64, text: &str) -> Result<()> {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(500).collect();
        if text.is_empty() {
            return Err(Error::Other("An action item needs some text.".into()));
        }
        self.conn.execute(
            "UPDATE track_actions SET orig_text = CASE WHEN orig_text = '' THEN text ELSE orig_text END, text = ?2, hold = MAX(hold, 1) WHERE id = ?1",
            params![id, text],
        )?;
        Ok(())
    }

    /// Change what an action item says, who it is for and when it is due. `owner` may be empty (nobody named);
    /// `due` is a day as `YYYY-MM-DD` (stored as that day's midnight UTC) or empty for no date. Kept when its
    /// meeting is filed again, like `edit_action`.
    pub fn edit_action_details(&self, id: i64, text: &str, owner: &str, due: &str) -> Result<()> {
        let due = due.trim();
        let due_at: Option<i64> = if due.is_empty() {
            None
        } else {
            let ok = due.len() == 10 && due.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
            let t: Option<i64> = if ok { self.conn.query_row("SELECT CAST(strftime('%s', ?1) AS INTEGER)", params![due], |r| r.get(0))? } else { None };
            Some(t.ok_or_else(|| Error::Other("The due date must look like 2026-12-21.".into()))?)
        };
        let owner: String = owner.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(60).collect();
        self.edit_action(id, text)?;
        self.conn.execute("UPDATE track_actions SET owner = ?2, due_at = ?3, hold = MAX(hold, 1) WHERE id = ?1", params![id, owner, due_at])?;
        Ok(())
    }

    /// Remove an action item for good: it is hidden everywhere and not made again when its meeting is filed again.
    pub fn delete_action(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE track_actions SET hold = 2 WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// The newest meeting that has something filed under a thread.
    pub fn track_latest_meeting(&self, track_id: i64) -> Result<Option<i64>> {
        Ok(self.conn.query_row("SELECT MAX(meeting_id) FROM track_segments WHERE track_id = ?1 AND state = 'assigned'", params![track_id], |r| r.get(0))?)
    }

    /// (thread id, name, when its newest meeting was, open actions) for threads marked Now or Next: what the "quiet" nudge reads.
    pub fn marked_thread_activity(&self) -> Result<Vec<(i64, String, Option<i64>, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id, t.name,
                    (SELECT MAX(m.created_at) FROM track_segments s JOIN meetings m ON m.id = s.meeting_id WHERE s.track_id = t.id AND s.state = 'assigned'),
                    (SELECT COUNT(*) FROM track_actions a WHERE a.track_id = t.id AND a.done = 0 AND a.hold < 2)
               FROM tracks t WHERE t.priority IN ('now','next')",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// (action id, thread id, text, owner, due time) of open actions that have a due time: what the "due" nudge reads.
    pub fn open_actions_with_due(&self) -> Result<Vec<(i64, Option<i64>, String, String, i64)>> {
        let mut stmt = self.conn.prepare("SELECT id, track_id, text, owner, due_at FROM track_actions WHERE done = 0 AND hold < 2 AND due_at IS NOT NULL")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// (action id, thread id, text, owner, who asked) of open actions that name someone who asked: what the "senior asked" nudge reads.
    pub fn open_actions_asked(&self) -> Result<Vec<(i64, Option<i64>, String, String, String)>> {
        let mut stmt = self.conn.prepare("SELECT id, track_id, text, owner, asker FROM track_actions WHERE done = 0 AND hold < 2 AND TRIM(asker) <> ''")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// For tests that need a meeting from a particular day.
    #[cfg(test)]
    pub(crate) fn set_meeting_created_at(&self, id: i64, at: i64) {
        self.conn.execute("UPDATE meetings SET created_at = ?1 WHERE id = ?2", params![at, id]).unwrap();
    }

    /// Remove an action item completely (only for undoing one that was just added; `delete_action` is the normal way).
    pub fn purge_action(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM track_actions WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Whether the person already edited or removed an action item of this meeting that the notes word like this.
    pub fn action_is_held(&self, meeting_id: i64, text: &str) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM track_actions WHERE meeting_id = ?1 AND hold > 0 AND (text = ?2 OR orig_text = ?2)",
            params![meeting_id, text],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn add_track_action(&self, track_id: Option<i64>, meeting_id: i64, text: &str) -> Result<i64> {
        self.conn.execute("INSERT INTO track_actions (track_id, meeting_id, text, done, closed_hint, created_at) VALUES (?1, ?2, ?3, 0, '', ?4)", params![track_id, meeting_id, text, now()])?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Forget what was automatically worked out for a meeting, ahead of working it out again. What the person decided
    /// (segments they took out of a track, actions they ticked) stays.
    pub fn clear_automatic_tracks(&self, meeting_id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM track_segments WHERE meeting_id = ?1 AND state IN ('assigned','candidate') AND pinned = 0", params![meeting_id])?;
        self.conn.execute("DELETE FROM track_actions WHERE meeting_id = ?1 AND done = 0 AND hold = 0", params![meeting_id])?;
        Ok(())
    }

    /// Tracks left with no segments (all their meetings were deleted or re-filed) are removed, unless the person named them.
    pub fn drop_empty_tracks(&self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM tracks WHERE name_source IN ('auto','model') AND NOT EXISTS (SELECT 1 FROM track_segments WHERE track_id = tracks.id AND state = 'assigned')",
            [],
        )?;
        Ok(())
    }

    pub fn tracks_snapshot(&self) -> Result<String> {
        let tracks = self.conn.prepare("SELECT id, name, name_source, summary, created_at, updated_at, priority, status, description, sort_order FROM tracks")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
        let segments = self.conn.prepare("SELECT id, track_id, meeting_id, start_ms, end_ms, excerpt, words, state, rejected_from, pinned FROM track_segments")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
        let actions = self.conn.prepare("SELECT id, track_id, meeting_id, text, done, closed_hint, created_at, owner, asker, due_at, hold, orig_text FROM track_actions")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? != 0, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?)))?.collect::<std::result::Result<Vec<_>, _>>()?;
        serde_json::to_string(&Snapshot { tracks, segments, actions }).map_err(|e| Error::Other(e.to_string()))
    }

    /// Put the tracks back as a `tracks_snapshot` had them (undo). Segments of meetings deleted since are skipped.
    pub fn tracks_restore(&self, snapshot: &str) -> Result<()> {
        let s: Snapshot = serde_json::from_str(snapshot).map_err(|e| Error::Other(e.to_string()))?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM track_actions", [])?;
        tx.execute("DELETE FROM track_segments", [])?;
        tx.execute("DELETE FROM tracks", [])?;
        for t in &s.tracks {
            tx.execute("INSERT INTO tracks (id, name, name_source, summary, created_at, updated_at, priority, status, description, sort_order) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![t.0, t.1, t.2, t.3, t.4, t.5, t.6, t.7, t.8, t.9])?;
        }
        for g in &s.segments {
            let exists: i64 = tx.query_row("SELECT COUNT(*) FROM meetings WHERE id = ?1", params![g.2], |r| r.get(0))?;
            if exists == 0 {
                continue;
            }
            tx.execute("INSERT INTO track_segments (id, track_id, meeting_id, start_ms, end_ms, excerpt, words, state, rejected_from, pinned) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)", params![g.0, g.1, g.2, g.3, g.4, g.5, g.6, g.7, g.8, g.9])?;
        }
        for a in &s.actions {
            let exists: i64 = tx.query_row("SELECT COUNT(*) FROM meetings WHERE id = ?1", params![a.2], |r| r.get(0))?;
            if exists == 0 {
                continue;
            }
            tx.execute("INSERT INTO track_actions (id, track_id, meeting_id, text, done, closed_hint, created_at, owner, asker, due_at, hold, orig_text) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)", params![a.0, a.1, a.2, a.3, a.4 as i64, a.5, a.6, a.7, a.8, a.9, a.10, a.11])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod meeting_actions_tests {
    use super::*;

    #[test]
    fn a_meetings_actions_list_open_first_and_only_that_meeting() {
        let db = Db::open_in_memory().unwrap();
        let m1 = db.create_meeting(Some("one")).unwrap().id;
        let m2 = db.create_meeting(Some("two")).unwrap().id;
        for (m, t) in [(m1, "send the draft"), (m1, "book a room"), (m2, "other meeting")] {
            db.conn.execute("INSERT INTO track_actions (track_id, meeting_id, text, created_at) VALUES (NULL, ?1, ?2, 1)", params![m, t]).unwrap();
        }
        let first = db.meeting_actions(m1).unwrap();
        assert_eq!(first.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["send the draft", "book a room"]);
        db.set_actions_done(&[first[0].id], true).unwrap();
        let after = db.meeting_actions(m1).unwrap();
        assert_eq!(after[0].text, "book a room", "open first");
        assert!(after[1].done);
        assert!(db.meeting_actions(m2).unwrap().len() == 1);
    }
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn a_thread_can_be_placed_inside_a_column_and_the_order_is_kept() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_track("A", true).unwrap();
        let b = db.create_track("B", true).unwrap();
        let c = db.create_track("C", true).unwrap();
        let order = |db: &Db, lane: &str| {
            let mut v: Vec<_> = db.tracks().unwrap().into_iter().filter(|t| t.priority == lane).collect();
            v.sort_by_key(|t| t.sort_order);
            v.into_iter().map(|t| t.id).collect::<Vec<_>>()
        };
        db.place_track(a, "now", None).unwrap();
        db.place_track(b, "now", None).unwrap();
        db.place_track(c, "now", None).unwrap();
        assert_eq!(order(&db, "now"), vec![a, b, c]);
        db.place_track(c, "now", Some(a)).unwrap(); // C before A
        assert_eq!(order(&db, "now"), vec![c, a, b]);
        db.place_track(a, "later", None).unwrap(); // to another column, at its end
        assert_eq!(order(&db, "now"), vec![c, b]);
        assert_eq!(order(&db, "later"), vec![a]);
        db.place_track(b, "later", Some(a)).unwrap();
        assert_eq!(order(&db, "later"), vec![b, a]);
        assert!(db.place_track(a, "none", None).is_err());
        assert!(db.place_track(999, "now", None).is_err());
        // the undo snapshot keeps the order
        let snap = db.tracks_snapshot().unwrap();
        db.place_track(a, "later", Some(b)).unwrap();
        db.tracks_restore(&snap).unwrap();
        assert_eq!(order(&db, "later"), vec![b, a]);
    }
}
