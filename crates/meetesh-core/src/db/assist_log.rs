//! What live assist said during a meeting, kept with the meeting so it can be read again afterwards: every hint
//! (asked for or offered) and every change in the "now discussing" list. Written while recording, read in the
//! meeting's "Assist" tab. It goes away with the meeting.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{now, Db};
use crate::{Error, Result};

pub mod kind {
    pub const HINT: &str = "hint";
    pub const POINTS: &str = "points";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AssistEntry {
    pub id: i64,
    pub meeting_id: i64,
    /// `kind::HINT` or `kind::POINTS`.
    pub kind: String,
    /// Hints: why it was offered ("question", "pause"), empty when the person asked. Points: empty.
    pub trigger: String,
    /// Hints: the hint. Points: the "now discussing" line.
    pub text: String,
    /// Hints: the earlier meetings it drew on ("Title · Mon 16 Nov"). Points: the list of points so far.
    pub items: Vec<String>,
    pub created_at: i64,
}

impl Db {
    /// Keep a hint. Empty text is not kept (there was nothing to say).
    pub fn add_hint_entry(&self, meeting_id: i64, trigger: Option<&str>, text: &str, sources: &[String]) -> Result<()> {
        if text.trim().is_empty() {
            return Ok(());
        }
        self.insert_assist(meeting_id, kind::HINT, trigger.unwrap_or(""), text.trim(), sources)
    }

    /// Keep the "now discussing" state, unless it is the same as the last one kept for this meeting or empty.
    pub fn add_points_entry(&self, meeting_id: i64, now_line: &str, points: &[String]) -> Result<()> {
        if now_line.trim().is_empty() && points.is_empty() {
            return Ok(());
        }
        if let Some(last) = self.assist_log(meeting_id)?.into_iter().rev().find(|e| e.kind == kind::POINTS) {
            if last.text == now_line.trim() && last.items == points {
                return Ok(());
            }
        }
        self.insert_assist(meeting_id, kind::POINTS, "", now_line.trim(), points)
    }

    fn insert_assist(&self, meeting_id: i64, kind: &str, trigger: &str, text: &str, items: &[String]) -> Result<()> {
        let items = serde_json::to_string(items).map_err(|e| Error::Other(e.to_string()))?;
        self.conn.execute(
            "INSERT INTO assist_log (meeting_id, kind, trigger, text, items, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![meeting_id, kind, trigger, text, items, now()],
        )?;
        Ok(())
    }

    /// Everything live assist said in this meeting, oldest first.
    pub fn assist_log(&self, meeting_id: i64) -> Result<Vec<AssistEntry>> {
        let mut stmt = self.conn.prepare("SELECT id, meeting_id, kind, trigger, text, items, created_at FROM assist_log WHERE meeting_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![meeting_id], |r| {
            let items: String = r.get(5)?;
            Ok(AssistEntry {
                id: r.get(0)?,
                meeting_id: r.get(1)?,
                kind: r.get(2)?,
                trigger: r.get(3)?,
                text: r.get(4)?,
                items: serde_json::from_str(&items).unwrap_or_default(),
                created_at: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_with_meeting() -> (Db, i64) {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("t")).unwrap();
        (db, m.id)
    }

    #[test]
    fn hints_and_points_come_back_in_order() {
        let (db, id) = db_with_meeting();
        db.add_points_entry(id, "Pricing", &["Budget".into()]).unwrap();
        db.add_hint_entry(id, Some("question"), "  Ask about the date.  ", &["Kickoff · Mon 16 Nov".into()]).unwrap();
        let log = db.assist_log(id).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].kind, kind::POINTS);
        assert_eq!(log[1].kind, kind::HINT);
        assert_eq!(log[1].trigger, "question");
        assert_eq!(log[1].text, "Ask about the date.");
        assert_eq!(log[1].items, vec!["Kickoff · Mon 16 Nov"]);
    }

    #[test]
    fn unchanged_or_empty_points_and_empty_hints_are_not_kept() {
        let (db, id) = db_with_meeting();
        db.add_points_entry(id, "", &[]).unwrap();
        db.add_points_entry(id, "Pricing", &["a".into()]).unwrap();
        db.add_points_entry(id, "Pricing", &["a".into()]).unwrap();
        db.add_points_entry(id, "Pricing", &["a".into(), "b".into()]).unwrap();
        db.add_hint_entry(id, None, "   ", &[]).unwrap();
        assert_eq!(db.assist_log(id).unwrap().len(), 2);
    }

    #[test]
    fn it_goes_with_the_meeting() {
        let (db, id) = db_with_meeting();
        db.add_hint_entry(id, None, "Say it", &[]).unwrap();
        db.delete_meeting(id).unwrap();
        assert!(db.assist_log(id).unwrap().is_empty());
    }
}
