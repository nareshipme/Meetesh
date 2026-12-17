//! Tracks of work, found by themselves. Most people have a few threads of work that come back in meeting after
//! meeting ("the vendor contract", "the Q3 launch"). After a meeting's notes are written, this splits its transcript
//! into topic stretches and files each stretch under the track it belongs to, so every track shows a running
//! summary, its open action items and the meetings that touched it.
//!
//! Rules (the person asked for these):
//! - Fully automatic: no confirmation step. Corrections (rename, merge, split, "not this track", delete) are the safety valve.
//! - A meeting can touch several tracks: filing is by topic stretch, not by whole meeting.
//! - Not every meeting has a track: a stretch joins a track only when it clearly matches one; small talk stays unfiled.
//! - A new track appears only when a topic comes back in a second meeting, or one meeting has a long stretch about
//!   it that comes with action items.
//!
//! Matching is keyword statistics (`text`); the model only writes the track's name and running summary (`TrackModel`).

pub mod commitments;
pub mod gather;
pub mod nudges;
pub mod relevance;
pub mod text;

use crate::db::{seg_state, Db, TrackSegment};
use crate::{Result, TranscriptSegment};
use text::{boundaries, counts, cosine, top_terms, Counts, Idf};

/// Everything that can be tuned. The defaults come from the bench in `docs/bench/tracks`.
#[derive(Debug, Clone)]
pub struct Config {
    /// Lines compared on each side of a gap when looking for a topic change.
    pub window: usize,
    /// A topic stretch has at least this many transcript lines.
    pub min_lines: usize,
    /// Likeness below this across a gap means the topic changed.
    pub drop_below: f32,
    /// A stretch with fewer words than this is small talk and stays unfiled.
    pub min_words: u32,
    /// A stretch joins an existing track at or above this likeness (and clearly beats the runner-up).
    pub join_at: f32,
    pub join_margin: f32,
    /// Two stretches from different meetings are the same topic at or above this likeness.
    pub recur_at: f32,
    /// A single meeting can start a track on its own with at least this many words about it (and an action item).
    pub solo_words: u32,
    /// An action item belongs to a track at or above this likeness to a stretch of the same meeting.
    pub action_at: f32,
    /// "Find related meetings" offers a stretch at or above this likeness to the track.
    pub gather_at: f32,
}

impl Default for Config {
    fn default() -> Self {
        Config { window: 6, min_lines: 6, drop_below: 0.30, min_words: 40, join_at: 0.35, join_margin: 0.10, recur_at: 0.25, solo_words: 120, action_at: 0.12, gather_at: 0.12 }
    }
}

/// What a language model adds: a name and a running summary. `HeuristicModel` is used when no model is available.
pub trait TrackModel {
    /// A short name (two to four words) for a topic, from what was said about it.
    fn name(&self, excerpts: &[&str]) -> String;
    /// The track's running summary, rewritten from the previous one and what a new meeting said about it.
    fn update_summary(&self, previous: &str, meeting_title: &str, excerpt: &str) -> String;
}

/// No model: the name is the topic's most telling words and the summary keeps a short line per meeting.
pub struct HeuristicModel;

impl TrackModel for HeuristicModel {
    fn name(&self, excerpts: &[&str]) -> String {
        let docs: Vec<Counts> = excerpts.iter().map(|e| counts(e)).collect();
        let idf = Idf::new(docs.iter());
        let mut all = Counts::new();
        for d in &docs {
            for (w, c) in d {
                *all.entry(w.clone()).or_default() += c;
            }
        }
        let words: Vec<String> = top_terms(&all, &idf, 3)
            .into_iter()
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            })
            .collect();
        if words.is_empty() { "Untitled track".into() } else { words.join(" ") }
    }

    fn update_summary(&self, previous: &str, meeting_title: &str, excerpt: &str) -> String {
        let first: String = excerpt.split_whitespace().take(40).collect::<Vec<_>>().join(" ");
        let line = format!("- {meeting_title}: {first}…");
        if previous.is_empty() { line } else { format!("{previous}\n{line}") }
    }
}

/// A stretch of one meeting's transcript about one topic.
#[derive(Debug, Clone)]
pub struct Stretch {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
    pub words: u32,
}

/// Split a transcript into topic stretches.
pub fn stretches(transcript: &[TranscriptSegment], cfg: &Config) -> Vec<Stretch> {
    if transcript.is_empty() {
        return vec![];
    }
    let lines: Vec<&str> = transcript.iter().map(|s| s.text.as_str()).collect();
    let mut cuts = boundaries(&lines, cfg.window, cfg.min_lines, cfg.drop_below);
    cuts.insert(0, 0);
    cuts.push(transcript.len());
    cuts.windows(2)
        .map(|w| {
            let part = &transcript[w[0]..w[1]];
            let text = part.iter().map(|s| s.text.trim()).collect::<Vec<_>>().join(" ");
            Stretch {
                start_ms: part.first().map(|s| s.start_ms).unwrap_or(0),
                end_ms: part.last().map(|s| s.end_ms).unwrap_or(0),
                words: text.split_whitespace().count() as u32,
                text,
            }
        })
        .collect()
}

/// The action items in a meeting's notes (the bullets under "Action items").
pub fn action_items(notes: &str) -> Vec<String> {
    let mut out = vec![];
    let mut inside = false;
    for line in notes.lines() {
        let l = line.trim();
        if let Some(h) = l.strip_prefix("##") {
            inside = h.trim().eq_ignore_ascii_case("action items");
        } else if inside {
            if let Some(item) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                if !item.trim().is_empty() {
                    out.push(item.trim().to_string());
                }
            }
        }
    }
    out
}

/// What filing a meeting did (shown in logs and tests).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Filed {
    pub stretches: usize,
    pub joined: usize,
    pub new_tracks: usize,
    pub unfiled: usize,
    pub actions: usize,
}

const DONE_CUES: &[&str] = &["done", "finished", "shipped", "completed", "sent", "merged", "fixed", "delivered", "signed"];

/// File one meeting: split it into topic stretches, put each under the track it belongs to, start a new track when a
/// topic has come back, add its action items to their tracks and keep the running summaries up to date.
/// Safe to run again for the same meeting: what it made before is replaced, what the person decided stays.
pub fn file_meeting(db: &Db, model: &dyn TrackModel, meeting_id: i64, cfg: &Config) -> Result<Filed> {
    let meeting = db.get_meeting(meeting_id)?;
    let transcript = db.get_transcript(meeting_id)?;
    db.clear_automatic_tracks(meeting_id)?;
    db.drop_empty_tracks()?;
    let parts = stretches(&transcript, cfg);
    let mut filed = Filed { stretches: parts.len(), ..Default::default() };

    // What the person already rejected for this meeting must not be put back.
    let kept = db.track_segments_of_meeting(meeting_id)?;

    let tracks = db.tracks()?;
    let candidates: Vec<TrackSegment> = db.candidate_segments()?.into_iter().filter(|c| c.meeting_id != meeting_id).collect();
    // A track is described by its summary and the stretches filed under it.
    let mut profiles: Vec<(i64, Counts)> = vec![];
    for t in &tracks {
        let d = db.track_detail(t.id)?;
        let mut text = t.summary.clone();
        for s in d.segments.iter().take(12) {
            text.push(' ');
            text.push_str(&s.excerpt);
        }
        profiles.push((t.id, counts(&text)));
    }
    let part_counts: Vec<Counts> = parts.iter().map(|p| counts(&p.text)).collect();
    let cand_counts: Vec<Counts> = candidates.iter().map(|c| counts(&c.excerpt)).collect();
    let idf = Idf::new(profiles.iter().map(|p| &p.1).chain(part_counts.iter()).chain(cand_counts.iter()));
    let action_list = action_items(&meeting.summary);
    let action_counts: Vec<Counts> = action_list.iter().map(|a| counts(a)).collect();

    // which track each stretch ended up in (for its actions)
    let mut placed: Vec<Option<i64>> = vec![None; parts.len()];
    for (i, p) in parts.iter().enumerate() {
        let excerpt = p.text.chars().take(1500).collect::<String>();
        if kept.iter().any(|k| (k.state == seg_state::UNFILED || k.pinned) && k.start_ms < p.end_ms && p.start_ms < k.end_ms) {
            filed.unfiled += 1;
            continue; // the person already took this stretch out of a track
        }
        if p.words < cfg.min_words {
            db.add_track_segment(None, meeting_id, p.start_ms, p.end_ms, &excerpt, p.words, seg_state::UNFILED)?;
            filed.unfiled += 1;
            continue; // small talk
        }
        // an existing track?
        let mut scored: Vec<(i64, f32)> = profiles
            .iter()
            .filter(|(id, _)| !kept.iter().any(|k| k.rejected_from == Some(*id) && k.start_ms < p.end_ms && p.start_ms < k.end_ms))
            .map(|(id, c)| (*id, cosine(&part_counts[i], c, &idf)))
            .collect();
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        if let Some(&(id, s)) = scored.first() {
            let margin = s - scored.get(1).map(|x| x.1).unwrap_or(0.0);
            if s >= cfg.join_at && margin >= cfg.join_margin {
                db.add_track_segment(Some(id), meeting_id, p.start_ms, p.end_ms, &excerpt, p.words, seg_state::ASSIGNED)?;
                placed[i] = Some(id);
                filed.joined += 1;
                continue;
            }
        }
        // a topic that came back from an earlier meeting, or a long stretch with action items: a new track
        let echoes: Vec<usize> = (0..candidates.len()).filter(|&c| cosine(&part_counts[i], &cand_counts[c], &idf) >= cfg.recur_at).collect();
        let has_actions = action_counts.iter().any(|a| cosine(&part_counts[i], a, &idf) >= cfg.action_at);
        if !echoes.is_empty() || (p.words >= cfg.solo_words && has_actions) {
            let mut excerpts: Vec<&str> = vec![p.text.as_str()];
            excerpts.extend(echoes.iter().map(|&c| candidates[c].excerpt.as_str()));
            let id = db.create_track(&model.name(&excerpts), false)?;
            for &c in &echoes {
                db.move_segment(candidates[c].id, id)?;
            }
            db.add_track_segment(Some(id), meeting_id, p.start_ms, p.end_ms, &excerpt, p.words, seg_state::ASSIGNED)?;
            let mut summary = String::new();
            for &c in echoes.iter().rev() {
                summary = model.update_summary(&summary, &candidates[c].meeting_title, &candidates[c].excerpt);
            }
            summary = model.update_summary(&summary, &meeting.title, &p.text);
            db.set_track_summary(id, &summary)?;
            placed[i] = Some(id);
            filed.new_tracks += 1;
            continue;
        }
        db.add_track_segment(None, meeting_id, p.start_ms, p.end_ms, &excerpt, p.words, seg_state::CANDIDATE)?;
        filed.unfiled += 1;
    }

    // running summaries of the tracks this meeting joined (new tracks were summarised above)
    for (i, p) in parts.iter().enumerate() {
        if let Some(id) = placed[i] {
            let detail = db.track_detail(id)?;
            let only_here = detail.segments.iter().all(|s| s.meeting_id == meeting_id);
            if !only_here {
                let new = model.update_summary(&detail.track.summary, &meeting.title, &p.text);
                db.set_track_summary(id, &new)?;
            }
        }
    }

    // actions: to the track of the stretch they are closest to, otherwise unfiled
    let mut new_actions: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for (a, ac) in action_list.iter().zip(&action_counts) {
        if db.action_is_held(meeting_id, a)? {
            continue; // the person edited or removed this one
        }
        let best = parts.iter().enumerate().filter(|(i, _)| placed[*i].is_some()).map(|(i, _)| (i, cosine(ac, &part_counts[i], &idf))).max_by(|x, y| x.1.partial_cmp(&y.1).unwrap());
        let track = best.filter(|b| b.1 >= cfg.action_at).and_then(|b| placed[b.0]);
        let id = db.add_track_action(track, meeting_id, a)?;
        let d = commitments::details(a, meeting.created_at, &transcript);
        db.set_action_details(id, &d.owner, &d.asker, d.due_at)?;
        if let Some(t) = track {
            *new_actions.entry(t).or_insert(0) += 1;
        }
        filed.actions += 1;
    }

    // earlier open actions that this meeting seems to close (the person decides)
    for (i, p) in parts.iter().enumerate() {
        let Some(id) = placed[i] else { continue };
        let lower = p.text.to_lowercase();
        let done_said = DONE_CUES.iter().any(|c| lower.split(|ch: char| !ch.is_alphanumeric()).any(|w| w == *c));
        if !done_said {
            continue;
        }
        for a in db.track_actions_open(id)? {
            if a.meeting_id != meeting_id && a.closed_hint.is_empty() && cosine(&counts(&a.text), &part_counts[i], &idf) >= 0.2 {
                db.set_action_hint(a.id, &format!("{} seems to say this is done", meeting.title))?;
            }
        }
    }
    db.drop_empty_tracks()?;

    // the status line of every track this meeting touched
    let mut touched: Vec<i64> = placed.iter().flatten().copied().chain(new_actions.keys().copied()).collect();
    touched.sort_unstable();
    touched.dedup();
    for id in touched {
        refresh_status(db, id, new_actions.get(&id).copied().unwrap_or(0))?;
    }
    Ok(filed)
}

/// Rewrite one track's five-line status from its actions and its newest excerpts. `new_items` is how many action
/// items the meeting just filed brought. Rules only (see `commitments`), so it is instant and can run any time.
pub fn refresh_status(db: &Db, track_id: i64, new_items: usize) -> Result<()> {
    let d = db.track_detail(track_id)?;
    let items: Vec<commitments::Item> = d
        .actions
        .iter()
        .map(|a| commitments::Item { text: a.text.clone(), done: a.done, owner: a.owner.clone(), due_at: a.due_at, closed_hint: !a.closed_hint.is_empty() })
        .collect();
    let excerpts: Vec<(String, String)> = d.segments.iter().map(|s| (s.meeting_title.clone(), s.excerpt.clone())).collect();
    let newest = d.segments.first().map(|s| s.meeting_title.clone()).unwrap_or_default();
    db.set_track_status(track_id, &commitments::status(&items, &excerpts, new_items, &newest).to_text())
}

#[cfg(test)]
mod tests;
