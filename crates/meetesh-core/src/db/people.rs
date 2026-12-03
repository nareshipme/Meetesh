//! Remembered voices in the database (see `crate::people`). Everything here is only written when the person has
//! turned People on, and every part of it can be removed: one person, or all voice data at once.

use rusqlite::params;
use serde::Serialize;

use super::{clean_name, now, Db};
use crate::people::{best_match, Profile, SpeakerPrint, EMBED_DIM};
use crate::{Error, Result};

/// A person keeps their newest this many fingerprints (a few meetings is plenty, and old ones age out).
pub const MAX_SAMPLES_PER_PERSON: usize = 20;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PersonInfo {
    pub id: i64,
    pub name: String,
    /// How many meetings' fingerprints are kept for them.
    pub samples: u32,
}

/// "Speaker 2 sounds like Priya".
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Suggestion {
    pub speaker: u8,
    pub person_id: i64,
    pub name: String,
    /// How alike the voices are, 0 to 1 (shown as a rough confidence, never as a certainty).
    pub score: f32,
}

fn to_blob(e: &[f32]) -> Vec<u8> {
    e.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn from_blob(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() != EMBED_DIM * 4 {
        return None; // a different model's size: ignored, never half-used
    }
    Some(b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

impl Db {
    /// Keep the fingerprint of each speaker of a meeting (replacing earlier ones).
    pub fn store_meeting_voices(&self, meeting_id: i64, prints: &[SpeakerPrint]) -> Result<()> {
        self.get_meeting(meeting_id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM meeting_voices WHERE meeting_id = ?1", params![meeting_id])?;
        for p in prints {
            tx.execute(
                "INSERT INTO meeting_voices (meeting_id, speaker, embedding, seconds) VALUES (?1, ?2, ?3, ?4)",
                params![meeting_id, p.speaker, to_blob(&p.embedding), p.seconds],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Speakers of this meeting that have a fingerprint (so can be remembered).
    pub fn meeting_voice_speakers(&self, meeting_id: i64) -> Result<Vec<u8>> {
        let mut stmt = self.conn.prepare("SELECT speaker FROM meeting_voices WHERE meeting_id = ?1 ORDER BY speaker")?;
        let rows = stmt.query_map(params![meeting_id], |r| r.get::<_, i64>(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?.into_iter().filter_map(|n| u8::try_from(n).ok()).collect())
    }

    pub fn people(&self) -> Result<Vec<PersonInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.id, p.name, (SELECT COUNT(*) FROM voice_samples v WHERE v.person_id = p.id) FROM people p ORDER BY p.name COLLATE NOCASE, p.id",
        )?;
        let rows = stmt.query_map([], |r| Ok(PersonInfo { id: r.get(0)?, name: r.get(1)?, samples: r.get(2)? }))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Everyone remembered, with their fingerprints, for matching.
    pub fn profiles(&self) -> Result<Vec<Profile>> {
        let mut out = vec![];
        for p in self.people()? {
            let mut stmt = self.conn.prepare("SELECT embedding FROM voice_samples WHERE person_id = ?1 ORDER BY id")?;
            let rows = stmt.query_map(params![p.id], |r| r.get::<_, Vec<u8>>(0))?;
            let samples = rows.collect::<std::result::Result<Vec<_>, _>>()?.iter().filter_map(|b| from_blob(b)).collect();
            out.push(Profile { person_id: p.id, name: p.name, samples });
        }
        Ok(out)
    }

    fn meeting_voice(&self, meeting_id: i64, speaker: u8) -> Result<(Vec<f32>, f32)> {
        let row: Option<(Vec<u8>, f64)> = self
            .conn
            .query_row("SELECT embedding, seconds FROM meeting_voices WHERE meeting_id = ?1 AND speaker = ?2", params![meeting_id, speaker], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok();
        row.and_then(|(b, s)| from_blob(&b).map(|e| (e, s as f32)))
            .ok_or_else(|| Error::Other("There is no voice fingerprint for that speaker (it is made when the meeting finishes, with voice recognition on)".into()))
    }

    fn add_sample(&self, person_id: i64, embedding: &[f32], seconds: f32, meeting_id: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO voice_samples (person_id, embedding, seconds, meeting_id, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![person_id, to_blob(embedding), seconds, meeting_id, now()],
        )?;
        // only the newest few are kept
        self.conn.execute(
            "DELETE FROM voice_samples WHERE person_id = ?1 AND id NOT IN (SELECT id FROM voice_samples WHERE person_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![person_id, MAX_SAMPLES_PER_PERSON as i64],
        )?;
        Ok(())
    }

    /// Remember this speaker's voice as `name`: an existing person of that name gets one more fingerprint, otherwise a
    /// new person is made. The speaker is named in the meeting too.
    pub fn remember_voice(&self, meeting_id: i64, speaker: u8, name: &str) -> Result<PersonInfo> {
        let name = clean_name(name)?;
        if name.is_empty() {
            return Err(Error::Other("Give the person a name first".into()));
        }
        let (embedding, seconds) = self.meeting_voice(meeting_id, speaker)?;
        let existing: Option<i64> = self.conn.query_row("SELECT id FROM people WHERE name = ?1 COLLATE NOCASE", params![name], |r| r.get(0)).ok();
        let id = match existing {
            Some(id) => id,
            None => {
                self.conn.execute("INSERT INTO people (name, created_at) VALUES (?1, ?2)", params![name, now()])?;
                self.conn.last_insert_rowid()
            }
        };
        self.add_sample(id, &embedding, seconds, meeting_id)?;
        self.set_speaker_name(meeting_id, speaker, &name)?;
        Ok(self.people()?.into_iter().find(|p| p.id == id).expect("just made"))
    }

    /// "Yes, that is Priya": the speaker is named, and the voice is added to Priya's fingerprints.
    pub fn confirm_voice(&self, meeting_id: i64, speaker: u8, person_id: i64) -> Result<PersonInfo> {
        let person = self.people()?.into_iter().find(|p| p.id == person_id).ok_or_else(|| Error::Other("That person is no longer remembered".into()))?;
        self.remember_voice(meeting_id, speaker, &person.name)
    }

    /// "No, that is not Priya": do not suggest her for this speaker again.
    pub fn dismiss_voice_suggestion(&self, meeting_id: i64, speaker: u8, person_id: i64) -> Result<()> {
        self.conn.execute("INSERT OR IGNORE INTO voice_dismissals (meeting_id, speaker, person_id) VALUES (?1, ?2, ?3)", params![meeting_id, speaker, person_id])?;
        Ok(())
    }

    /// Names to suggest for the speakers of a meeting: only speakers with a fingerprint, not named yet, whose voice is
    /// clearly closest to one remembered person (see `best_match`), and not a suggestion that was said no to.
    pub fn speaker_suggestions(&self, meeting_id: i64, threshold: f32, margin: f32) -> Result<Vec<Suggestion>> {
        let profiles = self.profiles()?;
        let named: Vec<u8> = self.get_transcript(meeting_id)?.iter().filter(|s| s.speaker_name.is_some()).filter_map(|s| s.speaker).collect();
        let mut out = vec![];
        for speaker in self.meeting_voice_speakers(meeting_id)? {
            if named.contains(&speaker) {
                continue;
            }
            let (embedding, _) = self.meeting_voice(meeting_id, speaker)?;
            let dismissed: Vec<i64> = {
                let mut stmt = self.conn.prepare("SELECT person_id FROM voice_dismissals WHERE meeting_id = ?1 AND speaker = ?2")?;
                let rows = stmt.query_map(params![meeting_id, speaker], |r| r.get(0))?;
                rows.collect::<std::result::Result<Vec<_>, _>>()?
            };
            // someone already refused for this speaker is out of the running, so the next best can be offered
            let candidates: Vec<Profile> = profiles.iter().filter(|p| !dismissed.contains(&p.person_id)).cloned().collect();
            if let Some(m) = best_match(&embedding, &candidates, threshold, margin) {
                out.push(Suggestion { speaker, person_id: m.person_id, name: m.name, score: m.score });
            }
        }
        Ok(out)
    }

    pub fn rename_person(&self, id: i64, name: &str) -> Result<()> {
        let name = clean_name(name)?;
        if name.is_empty() {
            return Err(Error::Other("A person needs a name".into()));
        }
        let n = self.conn.execute("UPDATE people SET name = ?1 WHERE id = ?2", params![name, id])?;
        if n == 0 {
            return Err(Error::Other("That person is no longer remembered".into()));
        }
        Ok(())
    }

    /// Forget one person and all their fingerprints. Meetings keep the names already written in them.
    pub fn delete_person(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM people WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Delete every voice fingerprint: all people and all per-meeting ones. Names already written in meetings stay.
    pub fn forget_all_voices(&self) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for table in ["voice_dismissals", "voice_samples", "meeting_voices", "people"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
