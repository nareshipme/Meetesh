//! Stars, categories and labels on meetings: what the person says a meeting is, never guessed by the app.

use super::{Db, Meeting};
use crate::{Error, Result};
use rusqlite::params;

/// Offered for every meeting; the person can type their own too.
pub const STARTER_CATEGORIES: &[&str] = &["Stand-up", "1:1", "Planning", "Review", "Customer", "Interview", "Other"];

const MAX_CHARS: usize = 40;

/// A category or label: one line, no control characters, at most 40 characters. Empty is allowed only where the caller says so.
fn clean(text: &str) -> Result<String> {
    let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().any(char::is_control) {
        return Err(Error::Other("That cannot contain control characters".into()));
    }
    if t.chars().count() > MAX_CHARS {
        return Err(Error::Other(format!("That can be at most {MAX_CHARS} characters")));
    }
    Ok(t)
}

impl Db {
    pub fn set_starred(&self, id: i64, starred: bool) -> Result<Meeting> {
        let n = self.conn.execute("UPDATE meetings SET starred = ?1 WHERE id = ?2", params![starred as i64, id])?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    /// An empty category clears it.
    pub fn set_category(&self, id: i64, category: &str) -> Result<Meeting> {
        let c = clean(category)?;
        let n = self.conn.execute("UPDATE meetings SET category = ?1 WHERE id = ?2", params![c, id])?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    pub fn add_label(&self, id: i64, label: &str) -> Result<Meeting> {
        let l = clean(label)?;
        if l.is_empty() {
            return Err(Error::Other("A label needs some text".into()));
        }
        self.get_meeting(id)?;
        self.conn.execute("INSERT OR IGNORE INTO meeting_labels (meeting_id, label) VALUES (?1, ?2)", params![id, l])?;
        self.get_meeting(id)
    }

    pub fn remove_label(&self, id: i64, label: &str) -> Result<Meeting> {
        self.conn.execute("DELETE FROM meeting_labels WHERE meeting_id = ?1 AND label = ?2", params![id, label])?;
        self.get_meeting(id)
    }

    /// The same change on several meetings (all or none).
    pub fn set_meetings_starred(&self, ids: &[i64], starred: bool) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.set_starred(*id, starred)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_meetings_category(&self, ids: &[i64], category: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.set_category(*id, category)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn add_label_to_meetings(&self, ids: &[i64], label: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.add_label(*id, label)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The starter categories, then the ones the person typed that are in use.
    pub fn categories(&self) -> Result<Vec<String>> {
        let mut out: Vec<String> = STARTER_CATEGORIES.iter().map(|s| s.to_string()).collect();
        let mut stmt = self.conn.prepare("SELECT DISTINCT category FROM meetings WHERE category <> '' ORDER BY category COLLATE NOCASE")?;
        for c in stmt.query_map([], |r| r.get::<_, String>(0))? {
            let c = c?;
            if !out.contains(&c) {
                out.push(c);
            }
        }
        Ok(out)
    }

    /// Every label in use, alphabetical.
    pub fn labels(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT DISTINCT label FROM meeting_labels ORDER BY label COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_categories_and_labels_are_kept_cleaned_and_go_with_the_meeting() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("a")).unwrap().id;
        let b = db.create_meeting(Some("b")).unwrap().id;
        assert!(!db.get_meeting(a).unwrap().starred);
        assert!(db.set_starred(a, true).unwrap().starred);
        assert_eq!(db.set_category(a, "  Stand-up ").unwrap().category, "Stand-up");
        assert_eq!(db.set_category(a, "").unwrap().category, "", "empty clears it");
        db.set_category(a, "Board prep").unwrap();
        assert!(db.set_category(a, &"x".repeat(41)).is_err());
        assert_eq!(db.set_category(a, "two\nlines").unwrap().category, "two lines", "a line break becomes a space");
        assert!(db.set_category(a, "bell\u{7}").is_err());
        db.set_category(a, "Board prep").unwrap();
        db.add_label(a, "Acme").unwrap();
        db.add_label(a, "acme deal").unwrap();
        let m = db.add_label(a, "Acme").unwrap();
        assert_eq!(m.labels, vec!["Acme", "acme deal"], "no duplicate, alphabetical");
        assert!(db.add_label(a, "   ").is_err());
        assert!(db.add_label(9999, "x").is_err());
        assert_eq!(db.remove_label(a, "Acme").unwrap().labels, vec!["acme deal"]);
        assert_eq!(db.labels().unwrap(), vec!["acme deal"]);
        let cats = db.categories().unwrap();
        assert_eq!(&cats[..7], STARTER_CATEGORIES);
        assert_eq!(cats[7], "Board prep", "a category the person typed is offered again");
        // several at once, all or none
        assert!(db.set_meetings_starred(&[a, b, 9999], true).is_err());
        assert!(!db.get_meeting(b).unwrap().starred, "nothing changed when one id was unknown");
        db.set_meetings_starred(&[a, b], true).unwrap();
        db.set_meetings_category(&[a, b], "Review").unwrap();
        db.add_label_to_meetings(&[a, b], "q4").unwrap();
        assert!(db.list_meetings().unwrap().iter().all(|m| m.starred && m.category == "Review" && m.labels.contains(&"q4".to_string())));
        db.delete_meeting(a).unwrap();
        assert_eq!(db.labels().unwrap(), vec!["q4"], "labels go with the meeting");
    }
}
