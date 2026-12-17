//! Looking at meetings in other ways: which category a meeting probably is (suggested, never applied by itself),
//! and which tracks and named speakers each meeting has (so the list can be grouped by them).

use std::collections::HashMap;

use rusqlite::params;
use serde::Serialize;

use super::Db;
use crate::Result;

/// A suggested category for a meeting that has none, with the reason shown to the person.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CategorySuggestion {
    pub meeting_id: i64,
    pub title: String,
    pub category: String,
    pub reason: String,
}

/// Tracks and named speakers of one meeting.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct MeetingFacets {
    pub meeting_id: i64,
    pub tracks: Vec<String>,
    pub speakers: Vec<String>,
}

/// (category, words that point to it). A word in the title counts 3, in the first minutes of the transcript 1.
const RULES: &[(&str, &[&str])] = &[
    ("Stand-up", &["stand-up", "standup", "stand up", "daily", "scrum"]),
    ("1:1", &["1:1", "1-1", "1 on 1", "one-on-one", "one on one", "catch-up", "catch up", "check-in", "check in"]),
    ("Planning", &["planning", "roadmap", "sprint", "kickoff", "kick-off", "kick off", "prioriti", "backlog"]),
    ("Review", &["review", "retro", "retrospective", "postmortem", "post-mortem", "demo"]),
    ("Customer", &["customer", "client", "prospect", "sales call", "onboarding call"]),
    ("Interview", &["interview", "candidate", "hiring", "screening"]),
];

/// The category a meeting most likely is, from its title and the start of its transcript, with the reason.
/// `None` when nothing points clearly (at least a word in the title, or three in the text). Plain rules, no model.
pub fn suggest_category(title: &str, start_of_transcript: &str) -> Option<(&'static str, String)> {
    let title = title.to_lowercase();
    let text = start_of_transcript.to_lowercase();
    let mut best: Option<(&'static str, usize, String)> = None;
    for (cat, words) in RULES {
        let mut score = 0;
        let mut why = String::new();
        for w in *words {
            if title.contains(w) {
                score += 3;
                if why.is_empty() {
                    why = format!("the title says \"{}\"", w.trim());
                }
            }
            let n = text.matches(w).count().min(3);
            if n > 0 {
                score += n;
                if why.is_empty() {
                    why = format!("the first minutes say \"{}\"", w.trim());
                }
            }
        }
        if score >= 3 && best.as_ref().map_or(true, |b| score > b.1) {
            best = Some((cat, score, why));
        }
    }
    best.map(|(c, _, why)| (c, why))
}

impl Db {
    /// The category rules applied to one meeting (None when it has one already, or nothing points clearly).
    fn category_suggestion_for(&self, m: &crate::Meeting) -> Result<Option<CategorySuggestion>> {
        if !m.category.is_empty() {
            return Ok(None);
        }
        let mut start = String::new();
        for s in self.get_transcript(m.id)?.iter().take(40) {
            start.push_str(&s.text);
            start.push(' ');
            if start.len() > 2_000 {
                break;
            }
        }
        Ok(suggest_category(&m.title, &start).map(|(cat, why)| CategorySuggestion { meeting_id: m.id, title: m.title.clone(), category: cat.to_string(), reason: why }))
    }

    /// Suggestions for meetings with no category (newest first). Nothing is saved.
    pub fn suggest_categories(&self) -> Result<Vec<CategorySuggestion>> {
        let mut out = Vec::new();
        for m in self.list_meetings()? {
            if let Some(s) = self.category_suggestion_for(&m)? {
                out.push(s);
            }
        }
        Ok(out)
    }

    /// After a meeting's notes are written (only when the person switched the feature on): work out a category and
    /// keep it as a pending suggestion on that meeting. It is never applied here. A meeting that already has a
    /// category, or whose suggestion was already shown and answered, gets nothing new.
    pub fn store_category_suggestion(&self, meeting_id: i64) -> Result<Option<CategorySuggestion>> {
        let key = format!("category_suggestion.{meeting_id}");
        if self.get_setting(&key)?.is_some() {
            return Ok(None);
        }
        let m = self.get_meeting(meeting_id)?;
        let Some(s) = self.category_suggestion_for(&m)? else { return Ok(None) };
        self.set_setting(&key, &format!("{}\t{}", s.category, s.reason))?;
        Ok(Some(s))
    }

    /// The suggestion waiting on a meeting, if the meeting still has no category.
    pub fn pending_category_suggestion(&self, meeting_id: i64) -> Result<Option<CategorySuggestion>> {
        let Some(v) = self.get_setting(&format!("category_suggestion.{meeting_id}"))? else { return Ok(None) };
        let Some((category, reason)) = v.split_once('\t') else { return Ok(None) }; // "" = already answered
        let m = self.get_meeting(meeting_id)?;
        if !m.category.is_empty() {
            return Ok(None);
        }
        Ok(Some(CategorySuggestion { meeting_id, title: m.title, category: category.to_string(), reason: reason.to_string() }))
    }

    /// Answer a pending suggestion: accepting sets the category (the person's own choice from then on); either way it
    /// is not suggested again for this meeting.
    pub fn answer_category_suggestion(&self, meeting_id: i64, accept: bool) -> Result<crate::Meeting> {
        let pending = self.pending_category_suggestion(meeting_id)?;
        self.set_setting(&format!("category_suggestion.{meeting_id}"), "")?;
        match (accept, pending) {
            (true, Some(s)) => self.set_category(meeting_id, &s.category),
            _ => self.get_meeting(meeting_id),
        }
    }

    /// For each meeting: the tracks it is filed under and the speakers the person named.
    pub fn meeting_facets(&self) -> Result<Vec<MeetingFacets>> {
        let mut by: HashMap<i64, MeetingFacets> = HashMap::new();
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT s.meeting_id, t.name FROM track_segments s JOIN tracks t ON t.id = s.track_id WHERE s.state = 'assigned' ORDER BY t.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, name) = row?;
            by.entry(id).or_insert_with(|| MeetingFacets { meeting_id: id, ..Default::default() }).tracks.push(name);
        }
        let mut stmt = self.conn.prepare("SELECT DISTINCT meeting_id, name FROM speaker_names ORDER BY name COLLATE NOCASE")?;
        let rows = stmt.query_map(params![], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, name) = row?;
            by.entry(id).or_insert_with(|| MeetingFacets { meeting_id: id, ..Default::default() }).speakers.push(name);
        }
        let mut v: Vec<_> = by.into_values().collect();
        v.sort_by_key(|f| f.meeting_id);
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::TranscriptSegment;

    #[test]
    fn titles_and_openings_point_to_a_category_and_vague_ones_to_none() {
        assert_eq!(suggest_category("Daily standup", "").unwrap().0, "Stand-up");
        assert_eq!(suggest_category("Priya / Dan 1:1", "").unwrap().0, "1:1");
        assert_eq!(suggest_category("Q3 roadmap planning", "we should review the backlog").unwrap().0, "Planning");
        assert_eq!(suggest_category("Meeting on Tue 3 Nov", "thanks for joining the interview, tell me about the candidate role, interview next").unwrap().0, "Interview");
        assert!(suggest_category("Meeting on Tue 3 Nov, 3:45 PM", "ok so the thing about the deploy is").is_none());
        assert!(suggest_category("Notes", "one review mention only").is_none(), "one word in the text is not enough");
        let (_, why) = suggest_category("Sprint demo", "").unwrap();
        assert!(why.contains("title"), "{why}");
    }

    #[test]
    fn only_meetings_without_a_category_get_a_suggestion_and_nothing_is_saved() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("Daily standup")).unwrap();
        let b = db.create_meeting(Some("Customer call with Acme")).unwrap();
        let c = db.create_meeting(Some("Quick chat")).unwrap();
        db.set_category(b.id, "Review").unwrap();
        db.replace_transcript(c.id, "m", &[TranscriptSegment::new(0, 1_000, "hello")]).unwrap();
        let s = db.suggest_categories().unwrap();
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!((s[0].meeting_id, s[0].category.as_str()), (a.id, "Stand-up"));
        assert_eq!(db.get_meeting(a.id).unwrap().category, "", "suggesting does not apply");
    }

    #[test]
    fn meetings_report_their_tracks_and_named_speakers() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        db.replace_transcript(m.id, "m", &[{ let mut s = TranscriptSegment::new(0, 1_000, "x"); s.speaker = Some(0); s }]).unwrap();
        db.set_speaker_name(m.id, 0, "Priya").unwrap();
        let f = db.meeting_facets().unwrap();
        assert_eq!(f, vec![MeetingFacets { meeting_id: m.id, tracks: vec![], speakers: vec!["Priya".into()] }]);
    }

    #[test]
    fn a_stored_suggestion_waits_on_the_meeting_and_is_never_applied_by_itself() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Daily standup")).unwrap();
        let other = db.create_meeting(Some("Meeting on Tue 3 Nov")).unwrap();
        assert_eq!(db.store_category_suggestion(m.id).unwrap().unwrap().category, "Stand-up");
        assert_eq!(db.store_category_suggestion(other.id).unwrap(), None, "nothing points clearly: nothing is stored");
        assert_eq!(db.get_meeting(m.id).unwrap().category, "", "storing a suggestion must not set the category");
        let p = db.pending_category_suggestion(m.id).unwrap().unwrap();
        assert_eq!((p.category.as_str(), p.reason.as_str()), ("Stand-up", "the title says \"standup\""));
        assert_eq!(db.pending_category_suggestion(other.id).unwrap(), None);
    }

    #[test]
    fn accepting_sets_the_category_and_declining_does_not_and_neither_comes_back() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("Daily standup")).unwrap();
        let b = db.create_meeting(Some("Sprint planning")).unwrap();
        db.store_category_suggestion(a.id).unwrap();
        db.store_category_suggestion(b.id).unwrap();
        assert_eq!(db.answer_category_suggestion(a.id, true).unwrap().category, "Stand-up");
        assert_eq!(db.answer_category_suggestion(b.id, false).unwrap().category, "");
        for id in [a.id, b.id] {
            assert_eq!(db.pending_category_suggestion(id).unwrap(), None);
            assert_eq!(db.store_category_suggestion(id).unwrap(), None, "an answered suggestion is not made again");
        }
    }

    #[test]
    fn a_suggestion_disappears_when_the_person_picks_a_category_themselves() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Daily standup")).unwrap();
        db.store_category_suggestion(m.id).unwrap();
        db.set_category(m.id, "Mine").unwrap();
        assert_eq!(db.pending_category_suggestion(m.id).unwrap(), None);
        assert_eq!(db.answer_category_suggestion(m.id, true).unwrap().category, "Mine", "a stale suggestion never overwrites their choice");
    }

    #[test]
    fn a_meeting_that_already_has_a_category_is_not_given_a_suggestion() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Daily standup")).unwrap();
        db.set_category(m.id, "1:1").unwrap();
        assert_eq!(db.store_category_suggestion(m.id).unwrap(), None);
    }
}
