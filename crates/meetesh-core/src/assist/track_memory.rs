//! Hints from tracks: when the live conversation is about a track of work, the hint is given that track's
//! status, its open actions and its latest excerpts, which say more than a keyword hit in one old meeting.
//!
//! Matching is by words, like `assist::memory`: the live keywords against each track's name, summary, status,
//! open actions and recent excerpts. It says nothing when it is not sure: fewer than two keywords in common
//! (and no hit on the track's name), or two tracks that match about equally well.

use std::collections::HashSet;

use crate::assist::memory::{plain_excerpt, STOPWORDS};
use crate::db::TrackDetail;
use crate::{Db, Result};

/// What the hint is told about the track.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrackNote {
    pub track_id: i64,
    pub name: String,
    /// The five status lines, as stored.
    pub status: String,
    pub open_actions: Vec<String>,
    /// Newest first: (meeting title, day, excerpt).
    pub excerpts: Vec<(String, String, String)>,
    /// The meeting of each excerpt, in the same order (for source chips).
    pub meeting_ids: Vec<i64>,
}

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\'').to_lowercase())
        .filter(|w| w.chars().count() >= 4 && !w.chars().all(|c| c.is_ascii_digit()) && !STOPWORDS.contains(&w.as_str()))
        .collect()
}

/// How well the live `keywords` fit this track: (score, distinct keywords found). The name counts double.
fn fit(d: &TrackDetail, keywords: &[String]) -> (usize, usize) {
    let name = words(&d.track.name);
    let mut body = words(&d.track.summary);
    body.extend(words(&d.track.status));
    for a in d.actions.iter().filter(|a| !a.done) {
        body.extend(words(&a.text));
    }
    for s in d.segments.iter().take(6) {
        body.extend(words(&s.excerpt));
    }
    let (mut score, mut distinct) = (0, 0);
    for k in keywords {
        let k = k.to_lowercase();
        if name.contains(&k) {
            score += 2;
            distinct += 1;
        } else if body.contains(&k) {
            score += 1;
            distinct += 1;
        }
    }
    (score, distinct)
}

/// The track the live `keywords` are about, with what to tell the hint, or `None` when not sure.
pub fn pick_track(db: &Db, keywords: &[String]) -> Result<Option<TrackNote>> {
    if keywords.is_empty() {
        return Ok(None);
    }
    let mut scored: Vec<(usize, usize, TrackDetail)> = vec![];
    for t in db.tracks()? {
        let d = db.track_detail(t.id)?;
        let (score, distinct) = fit(&d, keywords);
        if distinct >= 2 || (distinct == 1 && score >= 2 && words(&d.track.name).len() == 1) {
            scored.push((score, distinct, d));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    if scored.len() > 1 && scored[0].0 < scored[1].0 + 2 {
        return Ok(None); // two tracks fit about equally: better to say nothing than the wrong one
    }
    let Some((_, _, d)) = scored.into_iter().next() else { return Ok(None) };
    let mut excerpts = vec![];
    let meeting_ids: Vec<i64> = d.segments.iter().take(3).map(|s| s.meeting_id).collect();
    for s in d.segments.iter().take(3) {
        excerpts.push((s.meeting_title.clone(), db.day_label(s.meeting_at).unwrap_or_default(), plain_excerpt(&s.excerpt, 220)));
    }
    Ok(Some(TrackNote {
        track_id: d.track.id,
        name: d.track.name.clone(),
        status: d.track.status.trim().to_string(),
        open_actions: d.actions.iter().filter(|a| !a.done).take(5).map(|a| plain_excerpt(&a.text, 120)).collect(),
        excerpts,
        meeting_ids,
    }))
}

/// The track as lines for the prompt, within `max_chars` (status and actions first, then excerpts).
pub fn block(n: &TrackNote, max_chars: usize) -> String {
    let mut out = format!("Track: {}\n", n.name);
    if !n.status.is_empty() {
        out.push_str(&format!("Status:\n{}\n", n.status));
    }
    if !n.open_actions.is_empty() {
        out.push_str("Open actions:\n");
        for a in &n.open_actions {
            out.push_str(&format!("- {a}\n"));
        }
    }
    for (title, day, text) in &n.excerpts {
        let line = format!("From [{day}, \"{}\"]: {text}\n", title.trim());
        if out.len() + line.len() > max_chars {
            break;
        }
        out.push_str(&line);
    }
    out.trim_end().chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::memory::keywords;
    use crate::assist::prompt::{build_hint_messages, Budget, HintContext};
    use crate::db::seg_state;
    use crate::TranscriptSegment;

    /// Three tracks, written the way a few real meetings sound.
    fn db_with_tracks() -> Db {
        let db = Db::open_in_memory().unwrap();
        let mk = |title: &str, name: &str, summary: &str, status: &str, excerpt: &str, action: &str| {
            let m = db.create_meeting(Some(title)).unwrap();
            let t = db.create_track(name, false).unwrap();
            db.set_track_summary(t, summary).unwrap();
            db.set_track_status(t, status).unwrap();
            db.add_track_segment(Some(t), m.id, 0, 60_000, excerpt, 80, seg_state::ASSIGNED).unwrap();
            db.add_track_action(Some(t), m.id, action).unwrap();
            t
        };
        mk(
            "Customer call: Acme",
            "Acme contract renewal",
            "Renewal of the Acme contract; the liability cap is agreed and the signature waits for their CFO.",
            "Done: liability cap agreed\nBlocked on: Maria Chen, Acme CFO, away until the 21st",
            "Their CFO Maria Chen signs and she is away until the twenty-first. Sixty day exit accepted.",
            "Send Acme the new signature date",
        );
        mk(
            "Weekly product sync",
            "Spring launch",
            "Spring launch of the new pricing page; copy is waiting on legal wording.",
            "In progress: pricing page copy\nNext step: lock copy on Friday",
            "The pricing page disclaimer wording from legal is still open, launch date stays in April.",
            "Lock pricing page copy",
        );
        mk(
            "Hiring sync",
            "Hiring: designer",
            "Hiring a product designer; take-home brief is being prepared and the panel is not booked.",
            "In progress: take-home brief\nNext step: book the panel for Thursday",
            "Dan will share the take-home brief with the candidate; the interview panel needs booking.",
            "Book the interview panel",
        );
        db
    }

    fn live(lines: &[&str]) -> Vec<String> {
        let segs: Vec<TranscriptSegment> = lines.iter().map(|t| TranscriptSegment::new(0, 1000, *t)).collect();
        keywords(&segs, 4)
    }

    #[test]
    fn a_conversation_about_a_track_gets_that_track() {
        let db = db_with_tracks();
        let n = pick_track(&db, &live(&["When does the Acme contract get signed?", "Their CFO is away, the signature waits for her."])).unwrap().unwrap();
        assert_eq!(n.name, "Acme contract renewal");
        assert!(n.status.contains("Blocked on"));
        assert_eq!(n.open_actions, vec!["Send Acme the new signature date"]);
        assert!(n.excerpts[0].0 == "Customer call: Acme");
    }

    #[test]
    fn small_talk_and_unknown_topics_get_nothing() {
        let db = db_with_tracks();
        assert!(pick_track(&db, &live(&["Yeah okay thanks, see you", "bye"])).unwrap().is_none());
        assert!(pick_track(&db, &live(&["Did you see the football match last night? Terrible refereeing."])).unwrap().is_none());
        assert!(pick_track(&db, &[]).unwrap().is_none());
    }

    #[test]
    fn two_tracks_that_fit_equally_give_nothing() {
        let db = db_with_tracks();
        // "pricing" and "interview" are each in exactly one track; with one word each, neither is clear.
        assert!(pick_track(&db, &["pricing".into(), "interview".into()]).unwrap().is_none());
    }

    /// Synthetic bench: what live talk should find, and what it should leave alone. Written by the same
    /// author as the matching rules, so the numbers are optimistic (see docs/bench/tracks/README.md).
    #[test]
    fn bench_on_synthetic_live_talk() {
        let db = db_with_tracks();
        let cases: &[(&[&str], Option<&str>)] = &[
            (&["Is the Acme contract signed yet?", "Who signs for Acme now?"], Some("Acme contract renewal")),
            (&["Maria Chen signs and the CFO is away"], Some("Acme contract renewal")),
            (&["Can we keep the sixty day exit in the Acme renewal?"], Some("Acme contract renewal")),
            (&["What is left for the spring launch?", "The pricing page copy is waiting for legal."], Some("Spring launch")),
            (&["Legal still has the disclaimer wording for the launch."], Some("Spring launch")),
            (&["Did we lock the pricing page copy?"], Some("Spring launch")),
            (&["Who is booking the panel for the designer interviews?"], Some("Hiring: designer")),
            (&["Dan should share the take-home brief with the designer candidate"], Some("Hiring: designer")),
            (&["Have we booked the interview panel for the designer?"], Some("Hiring: designer")),
            (&["How was your weekend? We went hiking."], None),
            (&["Let me share my screen, can you see it?"], None),
            (&["Let's circle back after lunch about the budget."], None),
            (&["The designer told us the contract for the launch is fine"], None), // mixes three tracks: unclear
        ];
        let (mut right, mut wrong, mut silent_ok, mut silent_miss) = (0, 0, 0, 0);
        for (lines, want) in cases {
            let got = pick_track(&db, &live(lines)).unwrap().map(|n| n.name);
            match (want, got.as_deref()) {
                (Some(w), Some(g)) if *w == g => right += 1,
                (Some(_), None) => silent_miss += 1,
                (None, None) => silent_ok += 1,
                _ => wrong += 1,
            }
        }
        println!("TRACK_HINT_BENCH right={right} wrong={wrong} correctly_silent={silent_ok} missed={silent_miss} of {}", cases.len());
        assert_eq!(wrong, 0, "never the wrong track");
        assert!(right >= 8, "right={right} missed={silent_miss}");
    }

    #[test]
    fn the_prompt_carries_the_track_and_names_the_meeting() {
        let db = db_with_tracks();
        let n = pick_track(&db, &live(&["When does the Acme contract get signed?", "Their CFO is away."])).unwrap();
        let ctx = HintContext { recent: vec![TranscriptSegment::new(0, 1000, "When is it signed?")], track: n, ..Default::default() };
        let m = build_hint_messages(&ctx, Budget::default());
        assert!(m[1].content.contains("Track: Acme contract renewal") && m[1].content.contains("Blocked on"));
        assert!(m[0].content.contains("name the meeting"), "the system prompt asks for the source");
        let none = build_hint_messages(&HintContext { recent: vec![TranscriptSegment::new(0, 1000, "Hi")], ..Default::default() }, Budget::default());
        assert!(!none[1].content.contains("Track:"));
    }
}
