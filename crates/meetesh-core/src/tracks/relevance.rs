//! Which threads matter to this person, from their profile (name, role, what they work on) and what is open for them.
//!
//! This only ever SUGGESTS: a thread the person has not marked Now / Next / Later may be offered as "Suggested Now"
//! with the reason; their own priorities always win, nothing is changed by itself, and the order of lists is not
//! touched. Plain word matching, no model.

use std::collections::HashSet;

use serde::Serialize;

use super::text::terms;
use crate::db::{Db, Profile, Track, TrackAction};
use crate::Result;

/// How much evidence a thread needs before it is offered.
pub const THRESHOLD: u32 = 3;
const MAX_SUGGESTIONS: usize = 3;

/// A thread offered as "Suggested Now", with why.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ThreadSuggestion {
    pub track_id: i64,
    pub name: String,
    pub score: u32,
    /// For the person to read: "mentions fintech, pricing; 2 open actions for you".
    pub reason: String,
}

/// The words of the profile that say what the person works on (role and the "about" text; not their name).
pub fn profile_words(p: &Profile) -> Vec<String> {
    let mut seen = HashSet::new();
    terms(&format!("{} {}", p.role, p.about)).into_iter().filter(|w| seen.insert(w.clone())).collect()
}

/// Score one thread. A profile word counts 3 in the thread's name or description, 1 in its summary, status line or
/// action items; each open action owned by the person counts 2 (at most 6 in all).
pub fn score(profile: &Profile, track: &Track, open_actions: &[TrackAction]) -> (u32, String) {
    let words = profile_words(profile);
    let names = profile.all_names();
    let strong: HashSet<String> = terms(&format!("{} {}", track.name, track.description)).into_iter().collect();
    let weak: HashSet<String> = terms(&format!("{} {} {}", track.summary, track.status, open_actions.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().join(" "))).into_iter().collect();
    let mut total = 0;
    let mut matched: Vec<&str> = Vec::new();
    for w in &words {
        let s = if strong.contains(w) { 3 } else if weak.contains(w) { 1 } else { 0 };
        if s > 0 {
            total += s;
            if matched.len() < 3 {
                matched.push(w);
            }
        }
    }
    let mine = open_actions.iter().filter(|a| !a.done && !a.owner.is_empty() && names.contains(&a.owner.trim().to_lowercase())).count() as u32;
    total += (mine * 2).min(6);
    let mut parts = Vec::new();
    if !matched.is_empty() {
        parts.push(format!("mentions {}", matched.join(", ")));
    }
    if mine > 0 {
        parts.push(format!("{mine} open action{} for you", if mine == 1 { "" } else { "s" }));
    }
    (total, parts.join("; "))
}

fn hidden_key(track_id: i64) -> String {
    format!("thread_suggestion_hidden.{track_id}")
}

/// Threads with no priority that look relevant to the person, best first (at most three). Needs something in the
/// profile or actions owned by the person, so an empty profile gives nothing. Nothing is saved.
pub fn suggest_now(db: &Db) -> Result<Vec<ThreadSuggestion>> {
    let profile = db.profile()?;
    let mut out = Vec::new();
    for t in db.tracks()?.into_iter().filter(|t| t.priority == "none") {
        if db.get_setting(&hidden_key(t.id))?.is_some() {
            continue;
        }
        let open = db.track_actions_open(t.id)?;
        let (s, reason) = score(&profile, &t, &open);
        if s >= THRESHOLD {
            out.push(ThreadSuggestion { track_id: t.id, name: t.name, score: s, reason });
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then(a.track_id.cmp(&b.track_id)));
    out.truncate(MAX_SUGGESTIONS);
    Ok(out)
}

/// "Not this one": stop offering a thread as Suggested Now.
pub fn hide_suggestion(db: &Db, track_id: i64) -> Result<()> {
    db.set_setting(&hidden_key(track_id), "1")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(role: &str, about: &str) -> Profile {
        Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], role: role.into(), about: about.into(), senior: vec![] }
    }

    fn setup() -> (Db, i64, i64, i64) {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Sync")).unwrap();
        let fin = db.create_track("Fintech pricing model", true).unwrap();
        let office = db.create_track("Office move", true).unwrap();
        let acme = db.create_track("Acme renewal", true).unwrap();
        for t in [fin, office, acme] {
            db.add_track_segment(Some(t), m.id, 0, 1000, "text", 1, "assigned").unwrap();
        }
        (db, fin, office, acme)
    }

    #[test]
    fn nothing_is_suggested_for_an_empty_profile() {
        let (db, ..) = setup();
        assert!(suggest_now(&db).unwrap().is_empty());
    }

    #[test]
    fn a_thread_named_with_the_persons_work_words_is_suggested_with_the_reason() {
        let (db, fin, ..) = setup();
        db.set_profile(&profile("product lead", "I work on fintech pricing for small banks")).unwrap();
        let s = suggest_now(&db).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].track_id, fin);
        assert!(s[0].reason.starts_with("mentions fintech, pricing"), "{}", s[0].reason);
    }

    #[test]
    fn open_actions_owned_by_the_person_count_by_any_of_their_names() {
        let (db, _, _, acme) = setup();
        db.set_profile(&profile("", "")).unwrap();
        let m = db.list_meetings().unwrap()[0].id;
        let a = db.add_track_action(Some(acme), m, "Send the redline").unwrap();
        db.set_action_details(a, "priya", "", None).unwrap();
        assert!(suggest_now(&db).unwrap().is_empty(), "one action alone is not enough");
        let b = db.add_track_action(Some(acme), m, "Call legal").unwrap();
        db.set_action_details(b, "Priya Nair", "", None).unwrap();
        let s = suggest_now(&db).unwrap();
        assert_eq!(s[0].track_id, acme);
        assert_eq!(s[0].reason, "2 open actions for you");
        db.set_action_done(a, true).unwrap();
        db.set_action_done(b, true).unwrap();
        assert!(suggest_now(&db).unwrap().is_empty(), "finished actions do not count");
    }

    #[test]
    fn the_persons_own_priority_wins_and_a_hidden_suggestion_stays_hidden() {
        let (db, fin, ..) = setup();
        db.set_profile(&profile("product lead", "fintech pricing")).unwrap();
        assert_eq!(suggest_now(&db).unwrap().len(), 1);
        hide_suggestion(&db, fin).unwrap();
        assert!(suggest_now(&db).unwrap().is_empty());
        let (db2, fin2, ..) = setup();
        db2.set_profile(&profile("product lead", "fintech pricing")).unwrap();
        db2.set_track_priority(fin2, "later").unwrap();
        assert!(suggest_now(&db2).unwrap().is_empty(), "a thread they already placed is never offered");
    }

    #[test]
    fn suggesting_changes_nothing() {
        let (db, fin, ..) = setup();
        db.set_profile(&profile("product lead", "fintech pricing")).unwrap();
        let before = db.tracks().unwrap();
        suggest_now(&db).unwrap();
        assert_eq!(db.tracks().unwrap(), before);
        assert_eq!(db.tracks().unwrap().iter().find(|t| t.id == fin).unwrap().priority, "none");
    }

    #[test]
    fn at_most_three_best_first_and_weak_matches_alone_are_not_enough() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Sync")).unwrap();
        db.set_profile(&profile("engineer", "kubernetes migration observability tracing")).unwrap();
        for (i, n) in ["Kubernetes migration", "Observability tracing plan", "Kubernetes tracing", "Kubernetes migration observability tracing", "Lunch menu"].iter().enumerate() {
            let t = db.create_track(n, true).unwrap();
            db.add_track_segment(Some(t), m.id, 0, 1, "x", 1, "assigned").unwrap();
            let _ = i;
        }
        let s = suggest_now(&db).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].name, "Kubernetes migration observability tracing");
        assert!(s.windows(2).all(|w| w[0].score >= w[1].score));
        // a profile word only in a summary (1 point) is not enough
        let weak = db.create_track("Quarterly review", true).unwrap();
        db.set_track_summary(weak, "we talked about tracing once").ok();
        assert!(!suggest_now(&db).unwrap().iter().any(|x| x.track_id == weak));
    }
}
