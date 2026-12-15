//! "Find related meetings" for one track: look through every meeting for stretches that read like the track and offer
//! them. Nothing is attached by itself: the person adds each one or says it is not this track (and it is then never
//! offered for that track again). Keyword likeness only, on this computer; no model.

use super::text::{counts, cosine, Counts, Idf};
use super::{stretches, Config};
use crate::db::Db;
use crate::Result;
use serde::{Deserialize, Serialize};

/// A stretch of a meeting that looks like it belongs to a track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub meeting_id: i64,
    pub meeting_title: String,
    pub meeting_at: i64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub excerpt: String,
    pub words: u32,
    /// 0 to 1: how much of the stretch's telling vocabulary the track shares.
    pub score: f32,
    /// The track it is in now, if the app filed it under another one (adding it moves it).
    pub now_in: Option<String>,
}

/// What the track is about: its name and description, plus what is already filed under it.
fn profile_text(db: &Db, track_id: i64) -> Result<String> {
    let d = db.track_detail(track_id)?;
    let mut text = format!("{} {} {}", d.track.name, d.track.description, d.track.summary);
    for s in d.segments.iter().take(12) {
        text.push(' ');
        text.push_str(&s.excerpt);
    }
    Ok(text)
}

/// The most likely stretches first, at most `limit`. A track with nothing to go on (no description and nothing in it) offers nothing.
pub fn gather(db: &Db, track_id: i64, cfg: &Config, limit: usize) -> Result<Vec<Suggestion>> {
    let profile = counts(&profile_text(db, track_id)?);
    if profile.values().sum::<f32>() < 2.0 {
        return Ok(vec![]);
    }
    let tracks = db.tracks()?;
    // every stretch of every meeting, so the word weights come from all the text
    struct Cand {
        meeting_id: i64,
        title: String,
        at: i64,
        start_ms: i64,
        end_ms: i64,
        text: String,
        words: u32,
        counts: Counts,
        now_in: Option<String>,
    }
    let mut cands: Vec<Cand> = vec![];
    for mid in db.meetings_with_transcript()? {
        let meeting = db.get_meeting(mid)?;
        let existing = db.track_segments_of_meeting(mid)?;
        for p in stretches(&db.get_transcript(mid)?, cfg) {
            let overlaps = |k: &&crate::db::TrackSegment| k.start_ms < p.end_ms && p.start_ms < k.end_ms;
            if existing.iter().filter(overlaps).any(|k| k.track_id == Some(track_id) && k.state == "assigned") {
                continue; // already in this track
            }
            if existing.iter().filter(overlaps).any(|k| k.rejected_from == Some(track_id)) {
                continue; // the person said it is not this track
            }
            let now_in = existing
                .iter()
                .filter(overlaps)
                .find(|k| k.state == "assigned" && k.track_id.is_some())
                .and_then(|k| tracks.iter().find(|t| Some(t.id) == k.track_id).map(|t| t.name.clone()));
            let c = counts(&p.text);
            cands.push(Cand { meeting_id: mid, title: meeting.title.clone(), at: meeting.created_at, start_ms: p.start_ms, end_ms: p.end_ms, text: p.text.chars().take(1500).collect(), words: p.words, counts: c, now_in });
        }
    }
    let idf = Idf::new(std::iter::once(&profile).chain(cands.iter().map(|c| &c.counts)));
    let mut out: Vec<Suggestion> = cands
        .into_iter()
        .filter(|c| c.words >= cfg.min_words)
        .map(|c| {
            let score = cosine(&c.counts, &profile, &idf);
            Suggestion { meeting_id: c.meeting_id, meeting_title: c.title, meeting_at: c.at, start_ms: c.start_ms, end_ms: c.end_ms, excerpt: c.text, words: c.words, score, now_in: c.now_in }
        })
        .filter(|s| s.score >= cfg.gather_at)
        .collect();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap().then(b.meeting_at.cmp(&a.meeting_at)));
    out.truncate(limit);
    Ok(out)
}

/// The person adds a suggestion to the track.
pub fn accept(db: &Db, track_id: i64, s: &Suggestion) -> Result<()> {
    db.pin_segment(track_id, s.meeting_id, s.start_ms, s.end_ms, &s.excerpt, s.words)?;
    Ok(())
}

/// The person says a suggestion is not this track: it will not be offered for it again.
pub fn reject(db: &Db, track_id: i64, s: &Suggestion) -> Result<()> {
    db.reject_for_track(track_id, s.meeting_id, s.start_ms, s.end_ms, &s.excerpt, s.words)
}
