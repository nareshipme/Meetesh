//! The saved conversation with Meetesh ("Chat"): one thread, kept on this computer. Each answer keeps
//! the places it was based on, so the chips under it still work after a restart.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{now, Db};
use crate::Result;

/// One saved message. `sources` is only filled for answers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatEntry {
    pub id: i64,
    pub role: String,
    pub text: String,
    pub sources: Vec<crate::assist::chat::ChatSource>,
    pub created_at: i64,
}

impl Db {
    pub fn add_chat_message(&self, role: &str, text: &str, sources: &[crate::assist::chat::ChatSource]) -> Result<i64> {
        let json = serde_json::to_string(sources).unwrap_or_else(|_| "[]".into());
        self.conn.execute(
            "INSERT INTO chat_messages (role, text, sources, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![role, text, json, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The last `limit` messages, oldest first.
    pub fn chat_history(&self, limit: usize) -> Result<Vec<ChatEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, role, text, sources, created_at FROM (SELECT * FROM chat_messages ORDER BY id DESC LIMIT ?1) ORDER BY id",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let sources: String = r.get(3)?;
            Ok(ChatEntry {
                id: r.get(0)?,
                role: r.get(1)?,
                text: r.get(2)?,
                sources: serde_json::from_str(&sources).unwrap_or_default(),
                created_at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn delete_chat_message(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM chat_messages WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_chat(&self) -> Result<()> {
        self.conn.execute("DELETE FROM chat_messages", [])?;
        Ok(())
    }
}
