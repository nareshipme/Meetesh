//! The person's own profile: how they are called and what they do. Written by them, kept on this computer, never
//! worked out from meetings. It is used to recognise their name in action items ("Priya to review ...") and
//! to tell Chat who is asking. Nothing else reads it yet (hints and notes do not, see docs/BACKLOG.md B9).

use serde::{Deserialize, Serialize};

use super::Db;
use crate::{Error, Result};

const KEY: &str = "profile";
const MAX_NAME: usize = 60;
const MAX_NICKNAME: usize = 40;
const MAX_NICKNAMES: usize = 10;
const MAX_SENIOR: usize = 20;
const MAX_ROLE: usize = 80;
const MAX_ABOUT: usize = 400;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    /// What the person is called in meetings ("Priya Nair").
    #[serde(default)]
    pub name: String,
    /// Other ways they are named: first name, nickname, how a transcript may spell it.
    #[serde(default)]
    pub nicknames: Vec<String>,
    /// For example "founder" or "engineering manager".
    #[serde(default)]
    pub role: String,
    /// A line or two about what they work on.
    #[serde(default)]
    pub about: String,
    /// People whose requests matter more ("Dana Rao", "my manager's name"): an action they asked you to do is offered
    /// as a nudge on Home. Only what the person writes; nothing is guessed from meetings.
    #[serde(default)]
    pub senior: Vec<String>,
}

fn line(s: &str, max: usize, what: &str) -> Result<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().any(char::is_control) {
        return Err(Error::Other(format!("{what} cannot contain control characters")));
    }
    if s.chars().count() > max {
        return Err(Error::Other(format!("{what} can be at most {max} characters")));
    }
    Ok(s)
}

impl Profile {
    /// Every name the person answers to, lower case, no empties or repeats.
    pub fn all_names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in std::iter::once(&self.name).chain(self.nicknames.iter()) {
            let n = n.trim().to_lowercase();
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
        out
    }

    /// One line for the notes model: who "You" is in the transcript, so what they said or took on can be written with
    /// their name. With `background`, also their role and what they work on, marked as background that must not be
    /// brought into the notes unless the meeting did. Empty without a name.
    pub fn notes_line(&self, background: bool) -> String {
        let name = self.name.trim();
        if name.is_empty() {
            return String::new();
        }
        let first = name.split_whitespace().next().unwrap_or(name);
        let mut s = format!("The lines marked You are {name}");
        if !self.nicknames.is_empty() {
            s.push_str(&format!(" (also called {})", self.nicknames.join(", ")));
        }
        s.push_str(&format!(". Write {first} instead of \"you\" for what they said or agreed to do."));
        let bg = [self.role.trim(), self.about.trim()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(". ");
        if background && !bg.is_empty() {
            s.push_str(&format!(" Background about {first}, never to be mentioned unless the meeting itself did: {bg}."));
        }
        s
    }

    /// One line for the model about who is asking, or empty when the profile has nothing.
    pub fn about_line(&self) -> String {
        let mut s = String::new();
        if !self.name.is_empty() {
            s.push_str(&format!("The person asking is {}", self.name));
            if !self.nicknames.is_empty() {
                s.push_str(&format!(" (also called {})", self.nicknames.join(", ")));
            }
            if !self.role.is_empty() {
                s.push_str(&format!(", {}", self.role));
            }
            s.push('.');
            if !self.about.is_empty() {
                s.push_str(&format!(" {}", self.about));
            }
        }
        s
    }
}

impl Db {
    pub fn profile(&self) -> Result<Profile> {
        Ok(self.get_setting(KEY)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
    }

    /// Save the profile (cleaned: spaces squeezed, empty nicknames dropped). An all-empty profile clears it.
    pub fn set_profile(&self, p: &Profile) -> Result<Profile> {
        let mut nicknames = Vec::new();
        for n in &p.nicknames {
            let n = line(n, MAX_NICKNAME, "A nickname")?;
            if !n.is_empty() && !nicknames.iter().any(|x: &String| x.eq_ignore_ascii_case(&n)) {
                nicknames.push(n);
            }
        }
        if nicknames.len() > MAX_NICKNAMES {
            return Err(Error::Other(format!("At most {MAX_NICKNAMES} nicknames")));
        }
        let mut senior = Vec::new();
        for n in &p.senior {
            let n = line(n, MAX_NAME, "A name")?;
            if !n.is_empty() && !senior.iter().any(|x: &String| x.eq_ignore_ascii_case(&n)) {
                senior.push(n);
            }
        }
        if senior.len() > MAX_SENIOR {
            return Err(Error::Other(format!("At most {MAX_SENIOR} senior people")));
        }
        let clean = Profile { name: line(&p.name, MAX_NAME, "The name")?, nicknames, role: line(&p.role, MAX_ROLE, "The role")?, about: line(&p.about, MAX_ABOUT, "The text")?, senior };
        if clean == Profile::default() {
            self.conn.execute("DELETE FROM settings WHERE key = ?1", rusqlite::params![KEY])?;
        } else {
            self.set_setting(KEY, &serde_json::to_string(&clean).map_err(|e| Error::Other(e.to_string()))?)?;
        }
        Ok(clean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_is_cleaned_saved_cleared_and_limited() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.profile().unwrap(), Profile::default());
        let p = db
            .set_profile(&Profile { name: "  Priya   Nair ".into(), nicknames: vec!["Priya".into(), " ".into(), "priya".into(), "PN".into()], role: "founder".into(), about: "Runs the Acme deal".into(), senior: vec![" Dana  Rao ".into(), "dana rao".into()] })
            .unwrap();
        assert_eq!(p.name, "Priya Nair");
        assert_eq!(p.nicknames, ["Priya", "PN"]);
        assert_eq!(p.senior, ["Dana Rao"]);
        assert_eq!(db.profile().unwrap(), p);
        assert_eq!(p.all_names(), ["priya nair", "priya", "pn"]);
        assert_eq!(p.about_line(), "The person asking is Priya Nair (also called Priya, PN), founder. Runs the Acme deal");
        assert!(db.set_profile(&Profile { name: "x".repeat(61), ..Default::default() }).is_err());
        assert!(db.set_profile(&Profile { nicknames: (0..11).map(|i| format!("n{i}")).collect(), ..Default::default() }).is_err());
        assert!(db.set_profile(&Profile { role: "bell\u{7}".into(), ..Default::default() }).is_err());
        db.set_profile(&Profile::default()).unwrap();
        assert_eq!(db.profile().unwrap(), Profile::default());
        assert_eq!(Profile::default().about_line(), "");
    }

    #[test]
    fn the_notes_line_names_you_and_only_adds_background_when_asked() {
        let p = Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], role: "product lead".into(), about: "fintech pricing".into(), senior: vec![] };
        let plain = p.notes_line(false);
        assert!(plain.contains("lines marked You are Priya Nair") && plain.contains("Write Priya instead"));
        assert!(!plain.contains("fintech") && !plain.contains("product lead"));
        let full = p.notes_line(true);
        assert!(full.contains("product lead. fintech pricing") && full.contains("never to be mentioned unless the meeting itself did"));
        assert_eq!(Profile::default().notes_line(true), "");
    }
}
