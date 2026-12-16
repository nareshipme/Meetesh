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
    /// Suggestions for meetings with no category (newest first). Nothing is saved.
    pub fn suggest_categories(&self) -> Result<Vec<CategorySuggestion>> {
        let meetings = self.list_meetings()?;
        let mut out = Vec::new();
        for m in meetings.into_iter().filter(|m| m.category.is_empty()) {
            let mut start = String::new();
            for s in self.get_transcript(m.id)?.iter().take(40) {
                start.push_str(&s.text);
                start.push(' ');
                if start.len() > 2_000 {
                    break;
                }
            }
            if let Some((cat, why)) = suggest_category(&m.title, &start) {
                out.push(CategorySuggestion { meeting_id: m.id, title: m.title, category: cat.to_string(), reason: why });
            }
        }
        Ok(out)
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
}
