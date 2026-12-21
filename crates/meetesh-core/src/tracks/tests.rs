use super::*;
use crate::TranscriptSegment;

/// A tiny deterministic random source, so the synthetic meetings are the same on every run.
pub struct Lcg(u64);
impl Lcg {
    pub fn new(seed: u64) -> Self {
        Lcg(seed)
    }
    pub fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

pub const CONTRACT: &[&str] = &["vendor", "contract", "pricing", "renewal", "legal", "clause", "invoice", "negotiation", "discount", "signature", "procurement", "terms"];
pub const LAUNCH: &[&str] = &["release", "rollout", "feature", "marketing", "beta", "changelog", "launch", "customers", "announcement", "landing", "waitlist", "pilot"];
pub const HIRING: &[&str] = &["candidate", "interview", "offer", "recruiter", "headcount", "resume", "engineer", "onboarding", "salary", "referral", "panel", "shortlist"];
pub const INFRA: &[&str] = &["database", "migration", "latency", "server", "deploy", "cluster", "backup", "outage", "replica", "index", "queue", "rollback"];
pub const CHAT: &[&str] = &["weekend", "coffee", "weather", "holiday", "lunch", "traffic", "movie", "birthday", "football", "garden", "trip", "dinner"];
const GLUE: &[&str] = &["we", "should", "talk", "about", "the", "and", "then", "it", "is", "for", "with", "that", "so", "on", "to", "a", "have", "can", "will", "of"];

/// `n` lines about a topic: each line mixes the topic's words with everyday words, so topics overlap in the little words only.
pub fn lines_about(topic: &[&str], n: usize, rng: &mut Lcg) -> Vec<String> {
    (0..n)
        .map(|_| {
            let mut words: Vec<&str> = vec![];
            for _ in 0..4 {
                words.push(topic[rng.next(topic.len())]);
            }
            for _ in 0..7 {
                words.push(GLUE[rng.next(GLUE.len())]);
            }
            for i in (1..words.len()).rev() {
                words.swap(i, rng.next(i + 1));
            }
            words.join(" ")
        })
        .collect()
}

/// Small talk: different words every time (nobody chats about the same thing in the same words twice).
pub fn chat_lines(n: usize, rng: &mut Lcg) -> Vec<String> {
    let syll = ["ba", "ko", "ri", "mu", "tel", "san", "vor", "lin", "dek", "pa", "zun", "fo", "gar", "hel", "mik", "nor"];
    (0..n)
        .map(|_| {
            let mut words: Vec<String> = (0..4).map(|_| format!("{}{}{}", syll[rng.next(16)], syll[rng.next(16)], syll[rng.next(16)])).collect();
            for _ in 0..7 {
                words.push(GLUE[rng.next(GLUE.len())].to_string());
            }
            words.join(" ")
        })
        .collect()
}

pub fn add_meeting(db: &Db, title: &str, lines: &[String], actions: &[&str]) -> i64 {
    let m = db.create_meeting(Some(title)).unwrap();
    for (i, l) in lines.iter().enumerate() {
        db.append_transcript_segment(m.id, "test", &TranscriptSegment::new(i as i64 * 4000, i as i64 * 4000 + 3500, l.clone())).unwrap();
    }
    if !actions.is_empty() {
        let notes = format!("## Summary\nTalked.\n\n## Action items\n{}", actions.iter().map(|a| format!("- {a}\n")).collect::<String>());
        db.set_summary(m.id, &notes, "test").unwrap();
    }
    m.id
}

fn track_of(db: &Db, meeting: i64, ms: i64) -> Option<i64> {
    db.track_segments_of_meeting(meeting).unwrap().into_iter().find(|s| s.start_ms <= ms && ms <= s.end_ms && s.state == seg_state::ASSIGNED).and_then(|s| s.track_id)
}

#[test]
fn a_meeting_about_two_topics_is_cut_where_the_topic_changes() {
    let mut r = Lcg::new(1);
    let mut lines = lines_about(CONTRACT, 14, &mut r);
    lines.extend(lines_about(LAUNCH, 14, &mut r));
    let t: Vec<TranscriptSegment> = lines.iter().enumerate().map(|(i, l)| TranscriptSegment::new(i as i64 * 4000, i as i64 * 4000 + 3500, l.clone())).collect();
    let parts = stretches(&t, &Config::default());
    assert_eq!(parts.len(), 2, "{:?}", parts.iter().map(|p| (p.start_ms, p.words)).collect::<Vec<_>>());
    let cut = parts[1].start_ms / 4000;
    assert!((cut - 14).abs() <= 2, "cut at line {cut}");
}

#[test]
fn one_topic_stays_one_stretch() {
    let mut r = Lcg::new(2);
    let lines = lines_about(INFRA, 30, &mut r);
    let t: Vec<TranscriptSegment> = lines.iter().enumerate().map(|(i, l)| TranscriptSegment::new(i as i64 * 4000, i as i64 * 4000 + 3500, l.clone())).collect();
    assert_eq!(stretches(&t, &Config::default()).len(), 1);
}

#[test]
fn small_talk_and_a_one_off_meeting_make_no_track() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(3);
    let id = add_meeting(&db, "Chat", &chat_lines(12, &mut r), &[]);
    let f = file_meeting(&db, &HeuristicModel, id, &Config::default()).unwrap();
    assert_eq!((f.new_tracks, f.joined), (0, 0));
    assert!(db.tracks().unwrap().is_empty());
}

#[test]
fn a_topic_that_comes_back_becomes_a_track_and_the_third_meeting_joins_it() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(4);
    let a = add_meeting(&db, "Mon sync", &lines_about(CONTRACT, 12, &mut r), &[]);
    assert_eq!(file_meeting(&db, &HeuristicModel, a, &Config::default()).unwrap().new_tracks, 0, "once is not a track");
    let b = add_meeting(&db, "Wed sync", &lines_about(CONTRACT, 12, &mut r), &[]);
    let fb = file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    assert_eq!(fb.new_tracks, 1);
    let tracks = db.tracks().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].meetings, 2, "the first meeting's stretch was brought in too");
    let c = add_meeting(&db, "Fri sync", &lines_about(CONTRACT, 12, &mut r), &[]);
    let fc = file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
    assert_eq!((fc.joined, fc.new_tracks), (1, 0));
    assert_eq!(db.tracks().unwrap()[0].meetings, 3);
}

#[test]
fn one_meeting_can_touch_two_tracks_and_actions_follow_their_topic() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(5);
    for _ in 0..2 {
        let c = add_meeting(&db, "contract", &lines_about(CONTRACT, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
        let l = add_meeting(&db, "launch", &lines_about(LAUNCH, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, l, &Config::default()).unwrap();
    }
    assert_eq!(db.tracks().unwrap().len(), 2);
    let mut lines = lines_about(CONTRACT, 12, &mut r);
    lines.extend(lines_about(LAUNCH, 12, &mut r));
    let m = add_meeting(&db, "Big sync", &lines, &["Send the renewal invoice to the vendor", "Publish the beta changelog for customers"]);
    let f = file_meeting(&db, &HeuristicModel, m, &Config::default()).unwrap();
    assert_eq!(f.joined, 2);
    let t1 = track_of(&db, m, 5_000).unwrap();
    let t2 = track_of(&db, m, 20 * 4_000).unwrap();
    assert_ne!(t1, t2);
    let d1 = db.track_detail(t1).unwrap();
    let d2 = db.track_detail(t2).unwrap();
    assert!(d1.actions.iter().any(|a| a.text.contains("invoice")));
    assert!(d2.actions.iter().any(|a| a.text.contains("changelog")));
    assert!(!d1.actions.iter().any(|a| a.text.contains("changelog")));
}

#[test]
fn filing_again_replaces_its_own_work_and_keeps_what_the_person_decided() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(6);
    let a = add_meeting(&db, "a", &lines_about(HIRING, 12, &mut r), &[]);
    file_meeting(&db, &HeuristicModel, a, &Config::default()).unwrap();
    let b = add_meeting(&db, "b", &lines_about(HIRING, 12, &mut r), &[]);
    file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    let before = db.tracks().unwrap();
    file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    assert_eq!(db.tracks().unwrap().len(), before.len(), "no duplicate track");
    // "not this track" sticks across another filing
    let t = db.tracks().unwrap()[0].id;
    let seg = db.track_detail(t).unwrap().segments.into_iter().find(|s| s.meeting_id == b).unwrap();
    db.reject_segment(seg.id).unwrap();
    file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    assert!(db.track_detail(t).map(|d| d.segments.iter().all(|s| s.meeting_id != b)).unwrap_or(true));
}

#[test]
fn corrections_work_and_can_be_undone() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(7);
    for _ in 0..2 {
        let c = add_meeting(&db, "c", &lines_about(CONTRACT, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
        let l = add_meeting(&db, "l", &lines_about(LAUNCH, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, l, &Config::default()).unwrap();
    }
    let snap = db.tracks_snapshot().unwrap();
    let ts = db.tracks().unwrap();
    assert_eq!(ts.len(), 2);
    db.rename_track(ts[0].id, "  Vendor   deal ").unwrap();
    assert_eq!(db.tracks().unwrap().iter().find(|t| t.id == ts[0].id).unwrap().name, "Vendor deal");
    db.merge_tracks(ts[0].id, ts[1].id).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 1);
    assert_eq!(db.tracks().unwrap()[0].meetings, 4);
    db.tracks_restore(&snap).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 2, "undo brings the merged track back");
    assert_eq!(db.tracks().unwrap().iter().map(|t| t.meetings).sum::<u32>(), 4);
    let t = db.tracks().unwrap()[0].id;
    db.delete_track(t).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 1);
}

#[test]
fn a_removed_track_stays_removed_when_meetings_are_filed_again_or_a_new_one_comes() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(31);
    let mut ids = vec![];
    for _ in 0..3 {
        let c = add_meeting(&db, "contract", &lines_about(CONTRACT, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
        ids.push(c);
    }
    let t = db.tracks().unwrap();
    assert_eq!(t.len(), 1, "a track exists to remove");
    db.delete_track(t[0].id).unwrap();
    assert!(db.tracks().unwrap().is_empty());
    for c in &ids {
        file_meeting(&db, &HeuristicModel, *c, &Config::default()).unwrap();
    }
    assert!(db.tracks().unwrap().is_empty(), "filing the same meetings again does not bring it back");
    let n = add_meeting(&db, "contract again", &lines_about(CONTRACT, 12, &mut r), &[]);
    file_meeting(&db, &HeuristicModel, n, &Config::default()).unwrap();
    assert!(db.tracks().unwrap().is_empty(), "one new meeting on the removed topic is not enough to remake it");
}

#[test]
fn an_action_you_edited_or_removed_stays_that_way_when_its_meeting_is_filed_again() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(41);
    for _ in 0..2 {
        let c = add_meeting(&db, "contract", &lines_about(CONTRACT, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
    }
    let m = add_meeting(&db, "Sync", &lines_about(CONTRACT, 12, &mut r), &["Send the renewal invoice to the vendor", "Review the contract terms with legal"]);
    file_meeting(&db, &HeuristicModel, m, &Config::default()).unwrap();
    let t = db.tracks().unwrap().remove(0);
    let acts = db.track_detail(t.id).unwrap().actions;
    assert_eq!(acts.len(), 2);
    let invoice = acts.iter().find(|a| a.text.starts_with("Send")).unwrap().id;
    let legal = acts.iter().find(|a| a.text.starts_with("Review")).unwrap().id;
    assert!(db.edit_action(invoice, "   ").is_err(), "empty text is refused");
    db.edit_action(invoice, "Send the *corrected* invoice").unwrap();
    db.delete_action(legal).unwrap();
    let snap_text = |db: &Db| db.track_detail(t.id).unwrap().actions.into_iter().map(|a| a.text).collect::<Vec<_>>();
    assert_eq!(snap_text(&db), vec!["Send the *corrected* invoice".to_string()]);
    assert_eq!(db.tracks().unwrap()[0].open_actions, 1, "the removed one is not counted");
    file_meeting(&db, &HeuristicModel, m, &Config::default()).unwrap();
    assert_eq!(snap_text(&db), vec!["Send the *corrected* invoice".to_string()], "filing again keeps the edit and does not bring the removed one or the old wording back");
    // undo of a removal brings it back as it was
    let snap = db.tracks_snapshot().unwrap();
    db.delete_action(invoice).unwrap();
    assert!(snap_text(&db).is_empty());
    db.tracks_restore(&snap).unwrap();
    assert_eq!(snap_text(&db).len(), 1);
}

#[test]
fn who_an_action_is_for_and_when_it_is_due_can_be_set_by_hand_and_stays() {
    let db = Db::open_in_memory().unwrap();
    let m = db.create_meeting(Some("Sync")).unwrap().id;
    let t = db.create_track("Acme", true).unwrap();
    let a = db.add_track_action(Some(t), m, "Send the invoice").unwrap();
    db.edit_action_details(a, "Send the invoice", "Maria", "2026-12-21").unwrap();
    let got = |db: &Db| db.track_detail(t).unwrap().actions.remove(0);
    assert_eq!((got(&db).owner.as_str(), got(&db).due_at), ("Maria", Some(1_797_811_200)));
    assert!(db.edit_action_details(a, "x", "", "21/12/2026").is_err(), "a date in another shape is refused, nothing changes");
    assert!(db.edit_action_details(a, "x", "", "2026-13-40").is_err());
    assert_eq!(got(&db).owner, "Maria");
    db.edit_action_details(a, "Send the invoice", "", "").unwrap();
    assert_eq!((got(&db).owner.as_str(), got(&db).due_at), ("", None), "both can be cleared");
}

#[test]
fn several_tracks_and_actions_can_be_changed_at_once_and_a_bad_one_changes_nothing() {
    let db = Db::open_in_memory().unwrap();
    let a = db.create_track("A", true).unwrap();
    let b = db.create_track("B", true).unwrap();
    let c = db.create_track("C", true).unwrap();
    db.set_tracks_priority(&[a, b], "now").unwrap();
    assert!(db.set_tracks_priority(&[c, a], "urgent").is_err());
    let pri = |db: &Db| db.tracks().unwrap().into_iter().map(|t| (t.name, t.priority)).collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(pri(&db)["A"], "now");
    assert_eq!(pri(&db)["C"], "none", "the failed call changed nothing");
    assert!(db.merge_tracks_into(&[a], a).is_err(), "merging a track into itself is refused");
    db.merge_tracks_into(&[a, b, c], a).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 1);
    let d = db.create_track("D", true).unwrap();
    let e = db.create_track("E", true).unwrap();
    db.delete_tracks(&[d, e]).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 1);
    let m = db.create_meeting(Some("m")).unwrap().id;
    let x = db.add_track_action(Some(a), m, "one").unwrap();
    let y = db.add_track_action(Some(a), m, "two").unwrap();
    db.add_track_action(Some(a), m, "three").unwrap();
    db.set_actions_done(&[x, y], true).unwrap();
    assert_eq!(db.tracks().unwrap()[0].open_actions, 1);
    db.delete_actions(&[x, y]).unwrap();
    assert_eq!(db.track_detail(a).unwrap().actions.len(), 1);
}

#[test]
fn a_track_made_by_hand_keeps_its_description_and_meetings_not_yet_looked_at_are_listed_oldest_first() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(51);
    let a = add_meeting(&db, "first", &lines_about(CONTRACT, 12, &mut r), &[]);
    let b = add_meeting(&db, "second", &lines_about(LAUNCH, 12, &mut r), &[]);
    let empty = db.create_meeting(Some("no transcript")).unwrap().id;
    assert_eq!(db.meetings_not_yet_filed().unwrap(), vec![a, b], "a meeting with no transcript is not listed");
    file_meeting(&db, &HeuristicModel, a, &Config::default()).unwrap();
    assert_eq!(db.meetings_not_yet_filed().unwrap(), vec![b], "looked at once, even if it made no track");
    assert_eq!(db.meetings_with_transcript().unwrap(), vec![a, b]);
    let _ = empty;
    let t = db.create_track_described("Vendor deal", "  the renewal\n and pricing with Acme ").unwrap();
    assert_eq!(db.tracks().unwrap().iter().find(|x| x.id == t).unwrap().description, "the renewal and pricing with Acme");
    assert!(db.create_track_described("   ", "x").is_err());
    let snap = db.tracks_snapshot().unwrap();
    db.delete_track(t).unwrap();
    db.tracks_restore(&snap).unwrap();
    assert_eq!(db.tracks().unwrap().iter().find(|x| x.id == t).unwrap().description, "the renewal and pricing with Acme", "undo keeps it");
    db.set_track_description(t, "").unwrap();
    assert!(db.set_track_description(9999, "x").is_err());
}

#[test]
fn find_related_meetings_offers_the_right_stretches_and_remembers_what_you_said() {
    use crate::tracks::gather::{accept, gather, reject};
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(77);
    let c1 = add_meeting(&db, "vendor call", &lines_about(CONTRACT, 14, &mut r), &[]);
    let c2 = add_meeting(&db, "legal check", &lines_about(CONTRACT, 14, &mut r), &[]);
    let l1 = add_meeting(&db, "launch plan", &lines_about(LAUNCH, 14, &mut r), &[]);
    let h1 = add_meeting(&db, "hiring", &lines_about(HIRING, 14, &mut r), &[]);
    let _ = (l1, h1);
    let cfg = Config::default();
    let t = db.create_track_described("Vendor deal", "the vendor contract renewal: pricing, legal clauses and the signature").unwrap();
    let got = gather(&db, t, &cfg, 10).unwrap();
    let ids: Vec<i64> = got.iter().map(|s| s.meeting_id).collect();
    assert!(ids.contains(&c1) && ids.contains(&c2), "both contract meetings are offered: {ids:?}");
    assert!(got.iter().all(|s| s.meeting_id == c1 || s.meeting_id == c2), "nothing about launches or hiring: {got:?}");
    assert!(got.windows(2).all(|w| w[0].score >= w[1].score), "best first");
    // a track with nothing to go on offers nothing
    let blank = db.create_track("x", true).unwrap();
    assert!(gather(&db, blank, &cfg, 10).unwrap().is_empty());
    // add one, reject one
    let first = got[0].clone();
    accept(&db, t, &first).unwrap();
    let d = db.track_detail(t).unwrap();
    assert_eq!(d.segments.len(), 1);
    assert!(d.segments[0].pinned);
    let second = gather(&db, t, &cfg, 10).unwrap().into_iter().next().unwrap();
    assert!(!(second.meeting_id == first.meeting_id && second.start_ms == first.start_ms), "what was added is not offered again");
    reject(&db, t, &second).unwrap();
    let again = gather(&db, t, &cfg, 10).unwrap();
    assert!(!again.iter().any(|s| s.meeting_id == second.meeting_id && s.start_ms == second.start_ms), "what was rejected is not offered again");
    // filing the meeting again leaves the added stretch where it is
    file_meeting(&db, &HeuristicModel, first.meeting_id, &cfg).unwrap();
    let d = db.track_detail(t).unwrap();
    assert!(d.segments.iter().any(|s| s.meeting_id == first.meeting_id && s.pinned), "still there after filing the meeting again");
    // undo round-trips the pin
    let snap = db.tracks_snapshot().unwrap();
    db.delete_track(t).unwrap();
    db.tracks_restore(&snap).unwrap();
    assert!(db.track_detail(t).unwrap().segments.iter().any(|s| s.pinned));
}

#[test]
fn a_model_title_never_replaces_a_name_you_chose_and_empty_tracks_it_named_still_go() {
    let db = Db::open_in_memory().unwrap();
    let auto = db.create_track("Contract Vendor", false).unwrap();
    let mine = db.create_track("My name", true).unwrap();
    assert!(db.set_model_track_name(auto, "Acme contract renewal: liability cap and signing date").unwrap());
    assert!(!db.set_model_track_name(mine, "Something else").unwrap(), "a name you chose stays");
    assert!(!db.set_model_track_name(auto, "   ").unwrap());
    let ts = db.tracks().unwrap();
    assert_eq!(ts.iter().find(|t| t.id == auto).unwrap().name_source, "model");
    assert_eq!(ts.iter().find(|t| t.id == mine).unwrap().name, "My name");
    db.drop_empty_tracks().unwrap();
    let ts = db.tracks().unwrap();
    assert_eq!(ts.len(), 1, "an empty track the model named goes like any found by the app; yours stays");
    assert_eq!(ts[0].id, mine);
}

#[test]
fn a_later_meeting_that_says_done_suggests_closing_an_open_action() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(8);
    let a = add_meeting(&db, "a", &lines_about(CONTRACT, 12, &mut r), &["Send the renewal invoice to the vendor"]);
    file_meeting(&db, &HeuristicModel, a, &Config::default()).unwrap();
    let mut lines = lines_about(CONTRACT, 12, &mut r);
    lines[3] = "the renewal invoice for the vendor is done and sent".into();
    let b = add_meeting(&db, "b", &lines, &[]);
    file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    let t = db.tracks().unwrap()[0].id;
    let actions = db.track_detail(t).unwrap().actions;
    let a1 = actions.iter().find(|a| a.text.contains("invoice")).unwrap();
    assert!(!a1.done, "never closed without the person");
    assert!(a1.closed_hint.contains("done"), "{:?}", a1.closed_hint);
}

#[test]
fn deleting_a_meeting_removes_its_stretches_and_an_emptied_track() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(9);
    let a = add_meeting(&db, "a", &lines_about(INFRA, 12, &mut r), &[]);
    file_meeting(&db, &HeuristicModel, a, &Config::default()).unwrap();
    let b = add_meeting(&db, "b", &lines_about(INFRA, 12, &mut r), &[]);
    file_meeting(&db, &HeuristicModel, b, &Config::default()).unwrap();
    assert_eq!(db.tracks().unwrap().len(), 1);
    db.delete_meeting(a).unwrap();
    db.delete_meeting(b).unwrap();
    db.drop_empty_tracks().unwrap();
    assert!(db.tracks().unwrap().is_empty());
}

#[test]
fn action_items_are_read_from_the_notes() {
    let notes = "## Summary\nx\n\n## Decisions\n- d\n\n## Action items\n- Alice sends the deck\n- Bob books the room\n\n## Other\n- not an action";
    assert_eq!(action_items(notes), ["Alice sends the deck", "Bob books the room"]);
    assert!(action_items("").is_empty());
}

/// Lines about a topic where each topic word is, with probability `noise`, a word from another topic instead
/// (real meetings mix threads: the launch needs the contract signed, the hire needs the headcount approved).
fn noisy_lines(topic: usize, n: usize, noise: f32, rng: &mut Lcg) -> Vec<String> {
    let topics = [CONTRACT, LAUNCH, HIRING, INFRA];
    (0..n)
        .map(|_| {
            let mut words: Vec<&str> = vec![];
            for _ in 0..4 {
                let t = if (rng.next(1000) as f32) < noise * 1000.0 { (topic + 1 + rng.next(3)) % 4 } else { topic };
                words.push(topics[t][rng.next(12)]);
            }
            for _ in 0..7 {
                words.push(GLUE[rng.next(GLUE.len())]);
            }
            for i in (1..words.len()).rev() {
                words.swap(i, rng.next(i + 1));
            }
            words.join(" ")
        })
        .collect()
}

#[derive(Default, Debug)]
struct Score {
    stretches: usize,
    boundary_hits: usize,
    boundaries: usize,
    assigned_right: usize,
    assigned: usize,
    recurring: usize,
    recurring_filed: usize,
    chat: usize,
    chat_filed: usize,
    tracks: usize,
}

/// Twelve meetings of one to three stretches each over four real topics, some small talk, and a one-off topic.
fn simulate(seed: u64, noise: f32) -> Score {
    simulate_with(seed, noise, &Config::default())
}

fn simulate_with(seed: u64, noise: f32, cfg: &Config) -> Score {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(seed);
    let mut sc = Score::default();
    // (meeting id, per-line truth: Some(topic) or None for chat), kept to judge the result at the end
    let mut truth: Vec<(i64, Vec<Option<usize>>)> = vec![];
    let mut seen = [0usize; 4];
    for m in 0..12 {
        let mut lines = vec![];
        let mut lt: Vec<Option<usize>> = vec![];
        let k = 1 + r.next(3);
        let mut cuts = 0;
        for j in 0..k {
            let n = 10 + r.next(8);
            // one in five stretches is small talk; topic 3 appears only once (a one-off)
            let t = if r.next(5) == 0 { None } else { Some(if m == 5 && j == 0 { 3 } else { r.next(3) }) };
            let l = match t {
                Some(t) => noisy_lines(t, n, noise, &mut r),
                None => chat_lines(n, &mut r),
            };
            if j > 0 {
                cuts += 1;
            }
            lt.extend(std::iter::repeat(t).take(l.len()));
            lines.extend(l);
        }
        let _ = cuts;
        let id = add_meeting(&db, &format!("m{m}"), &lines, &[]);
        file_meeting(&db, &HeuristicModel, id, cfg).unwrap();
        truth.push((id, lt));
        for t in truth.last().unwrap().1.iter().flatten().copied().collect::<std::collections::BTreeSet<_>>() {
            seen[t] += 1;
        }
    }
    // judge: for every true stretch (a run of one label), where did its middle end up?
    let tracks = db.tracks().unwrap();
    sc.tracks = tracks.len();
    let mut majority: std::collections::HashMap<i64, usize> = Default::default();
    {
        let mut votes: std::collections::HashMap<i64, [usize; 5]> = Default::default();
        for (id, lt) in &truth {
            for s in db.track_segments_of_meeting(*id).unwrap() {
                if let (Some(t), seg_state::ASSIGNED) = (s.track_id, s.state.as_str()) {
                    let mid = ((s.start_ms + s.end_ms) / 2 / 4000) as usize;
                    let label = lt.get(mid.min(lt.len() - 1)).copied().flatten().unwrap_or(4);
                    votes.entry(t).or_default()[label] += 1;
                }
            }
        }
        for (t, v) in votes {
            majority.insert(t, (0..5).max_by_key(|&i| v[i]).unwrap());
        }
    }
    let mut counted = [0usize; 4];
    for (id, lt) in &truth {
        let mut runs: Vec<(usize, usize, Option<usize>)> = vec![];
        for (i, l) in lt.iter().enumerate() {
            match runs.last_mut() {
                Some(r) if r.2 == *l => r.1 = i + 1,
                _ => runs.push((i, i + 1, *l)),
            }
        }
        sc.boundaries += runs.len() - 1;
        let segs = db.track_segments_of_meeting(*id).unwrap();
        let found: Vec<i64> = segs.iter().skip(1).map(|s| s.start_ms / 4000).collect();
        for w in runs.windows(2) {
            if found.iter().any(|f| (*f - w[1].0 as i64).abs() <= 2) {
                sc.boundary_hits += 1;
            }
        }
        sc.stretches += runs.len();
        for (a, b, label) in runs {
            let mid = (a + b) / 2;
            let ms = mid as i64 * 4000;
            let assigned = segs.iter().find(|s| s.start_ms <= ms && ms <= s.end_ms && s.state == seg_state::ASSIGNED).and_then(|s| s.track_id);
            match label {
                None => {
                    sc.chat += 1;
                    if assigned.is_some() {
                        sc.chat_filed += 1;
                    }
                }
                Some(t) => {
                    counted[t] += 1;
                    if counted[t] >= 2 && seen[t] >= 2 {
                        sc.recurring += 1;
                        if assigned.is_some() {
                            sc.recurring_filed += 1;
                        }
                    }
                    if let Some(tr) = assigned {
                        sc.assigned += 1;
                        if majority.get(&tr) == Some(&t) {
                            sc.assigned_right += 1;
                        }
                    }
                }
            }
        }
    }
    sc
}

/// `cargo test -p meetesh-core --lib tracks::tests::bench -- --ignored --nocapture`
#[test]
#[ignore]
fn bench() {
    println!("noise | boundaries found | filed under the right track | recurring stretches filed | small talk wrongly filed | tracks made (3 real recurring topics)");
    for noise in [0.0f32, 0.15, 0.3, 0.45] {
        let mut t = Score::default();
        let runs = 40;
        let mut tracks = 0.0;
        for seed in 0..runs {
            let s = simulate(1000 + seed, noise);
            t.stretches += s.stretches;
            t.boundaries += s.boundaries;
            t.boundary_hits += s.boundary_hits;
            t.assigned += s.assigned;
            t.assigned_right += s.assigned_right;
            t.recurring += s.recurring;
            t.recurring_filed += s.recurring_filed;
            t.chat += s.chat;
            t.chat_filed += s.chat_filed;
            tracks += s.tracks as f32;
        }
        let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f32 / b as f32 };
        println!(
            "{:.2} | {:.0}% of {} | {:.0}% of {} | {:.0}% of {} | {:.0}% of {} | {:.1} per run",
            noise, pct(t.boundary_hits, t.boundaries), t.boundaries, pct(t.assigned_right, t.assigned), t.assigned, pct(t.recurring_filed, t.recurring), t.recurring, pct(t.chat_filed, t.chat), t.chat, tracks / runs as f32
        );
    }
}

#[test]
#[ignore]
fn sweep() {
    for (window, drop, join, margin) in [(6usize, 0.15f32, 0.22f32, 0.04f32), (6, 0.25, 0.22, 0.04), (6, 0.35, 0.22, 0.04), (8, 0.30, 0.22, 0.04), (6, 0.30, 0.30, 0.08), (6, 0.30, 0.35, 0.10)] {
        let cfg = Config { window, drop_below: drop, join_at: join, join_margin: margin, ..Config::default() };
        let mut line = format!("w{window} drop{drop} join{join} margin{margin}:");
        for noise in [0.0f32, 0.15, 0.3] {
            let (mut right, mut assigned, mut hits, mut bs, mut rf, mut rc, mut cf) = (0, 0, 0, 0, 0, 0, 0);
            for seed in 0..30 {
                let s = simulate_with(2000 + seed, noise, &cfg);
                right += s.assigned_right; assigned += s.assigned; hits += s.boundary_hits; bs += s.boundaries; rf += s.recurring_filed; rc += s.recurring; cf += s.chat_filed;
            }
            line += &format!("  n{noise}: cut {}% right {}% filed {}% chat {}", 100 * hits / bs.max(1), 100 * right / assigned.max(1), 100 * rf / rc.max(1), cf);
        }
        println!("{line}");
    }
}

mod commitments_tests {
    use crate::asr::Source;
    use crate::tracks::commitments::*;
    use crate::TranscriptSegment;

    /// Friday 4 December 2026, 10:00 UTC.
    const FRI: i64 = 1_796_378_400;

    fn day(y: i64, m: i64, d: i64) -> i64 {
        // via the public helper: parse an ISO date
        parse_due(&format!("{y}-{m:02}-{d:02}"), 0).unwrap()
    }

    #[test]
    fn due_dates_from_everyday_words() {
        assert_eq!(parse_due("send it by Friday", FRI), Some(day(2026, 12, 4)), "today is Friday: by Friday is today");
        assert_eq!(parse_due("send it by Monday", FRI), Some(day(2026, 12, 7)));
        assert_eq!(parse_due("review next Tuesday", FRI), Some(day(2026, 12, 8)), "next Tuesday is the one of next week");
        assert_eq!(parse_due("before the 21st", FRI), Some(day(2026, 12, 21)));
        assert_eq!(parse_due("on 21 December", FRI), Some(day(2026, 12, 21)));
        assert_eq!(parse_due("December 3rd", FRI), Some(day(2027, 12, 3)), "a date already gone means next year");
        assert_eq!(parse_due("the 2nd please, by the 2nd", FRI), Some(day(2026, 12, 2).max(day(2027, 1, 2))));
        assert_eq!(parse_due("in 3 days", FRI), Some(day(2026, 12, 7)));
        assert_eq!(parse_due("in 2 weeks", FRI), Some(day(2026, 12, 18)));
        assert_eq!(parse_due("tomorrow", FRI), Some(day(2026, 12, 5)));
        assert_eq!(parse_due("by end of the week", FRI), Some(day(2026, 12, 4)));
        assert_eq!(parse_due("by end of next week", FRI), Some(day(2026, 12, 11)));
        assert_eq!(parse_due("by end of the month", FRI), Some(day(2026, 12, 31)));
        assert_eq!(parse_due("due 2027-01-15", FRI), Some(day(2027, 1, 15)));
    }

    #[test]
    fn no_date_when_there_is_none() {
        for t in ["Send Acme the signature date", "Friday's notes were good", "call it a day", "reach 21 customers", "the may release", ""] {
            assert_eq!(parse_due(t, FRI), None, "{t}");
        }
    }

    #[test]
    fn dates_are_shown_plainly() {
        assert_eq!(show_day(day(2026, 12, 21)), "Mon 21 Dec");
    }

    #[test]
    fn owners_are_named_only_when_the_words_say_so() {
        assert_eq!(owner_of("Priya to review the redline"), "Priya");
        assert_eq!(owner_of("- Dan will send the brief by Friday"), "Dan");
        assert_eq!(owner_of("Owner: Sam"), "Sam");
        assert_eq!(owner_of("Update the footer. Owner: Sam"), "Sam");
        assert_eq!(owner_of("Send the brief (Dan)"), "Dan");
        assert_eq!(owner_of("Ping @maria about the invoice"), "Maria");
        assert_eq!(owner_of("I will check with legal"), "You");
        assert_eq!(owner_of("Send Acme the signature date"), "", "a verb at the start is not a name");
        assert_eq!(owner_of("Legal to confirm the cap"), "", "a team is not a person");
        assert_eq!(owner_of("We should book the panel"), "");
    }

    fn seg(start: i64, text: &str, name: Option<&str>, source: Source) -> TranscriptSegment {
        TranscriptSegment { start_ms: start, end_ms: start + 4000, text: text.into(), source, speaker: None, translation: None, speaker_name: name.map(String::from) }
    }

    #[test]
    fn the_asker_is_whoever_asked_in_the_meeting() {
        let t = vec![
            seg(0, "morning everyone, how was the weekend", Some("Dan"), Source::System),
            seg(5000, "Priya, can you get the redline reviewed before Friday please", Some("Meera"), Source::System),
            seg(10_000, "sure, I will review the redline", Some("Priya"), Source::System),
            seg(15_000, "could you also book the panel for Thursday", None, Source::Mic),
        ];
        let d = details("Priya to review the redline", FRI, &t);
        assert_eq!((d.owner.as_str(), d.asker.as_str()), ("Priya", "Meera"));
        assert_eq!(d.due_at, Some(day(2026, 12, 4)), "the date is in the request line, not in the action");
        let d = details("Book the panel for Thursday", FRI, &t);
        assert_eq!(d.asker, "You", "a request from the recording person with no name");
        assert_eq!(d.due_at, Some(day(2026, 12, 10)));
        let d = details("Send Acme the signature date", FRI, &t);
        assert_eq!((d.asker.as_str(), d.owner.as_str(), d.due_at), ("", "", None), "nothing is guessed");
    }

    #[test]
    fn a_request_put_to_you_makes_the_action_yours_and_a_named_one_is_theirs() {
        let t = vec![
            seg(0, "Can you send the revised budget to finance by Monday", Some("Dan"), Source::System),
            seg(5000, "Priya, can you get the redline reviewed before Friday", Some("Meera"), Source::System),
            seg(10_000, "could you also book the panel for Thursday", None, Source::Mic),
            seg(15_000, "Can we get the roadmap deck updated", Some("Dan"), Source::System),
            seg(20_000, "Dan and Meera, can you check the vendor invoices", Some("Raj"), Source::System),
        ];
        let d = details("Send the revised budget to finance", FRI, &t);
        assert_eq!((d.owner.as_str(), d.asker.as_str()), ("You", "Dan"), "asked of you, by Dan");
        let d = details("Review the redline", FRI, &t);
        assert_eq!((d.owner.as_str(), d.asker.as_str()), ("Priya", "Meera"), "the name before the request");
        let d = details("Book the panel for Thursday", FRI, &t);
        assert_eq!(d.owner, "", "you asked it of someone else, nobody is named: nothing is guessed");
        let d = details("Update the roadmap deck", FRI, &t);
        assert_eq!(d.owner, "", "put to everyone, not to you");
        let d = details("Check the vendor invoices", FRI, &t);
        assert_ne!(d.owner, "You", "put to two named people, not to you");
        // the first-person and second-person forms
        for text in ["I'm going to send the deck", "Let me check with legal", "Me to follow up with Acme", "You to send the notes", "I can take the intro"] {
            assert_eq!(owner_of(text), "You", "{text}");
        }
        assert_eq!(owner_of("Let it go"), "");
    }

    fn item(text: &str, done: bool, owner: &str, due: Option<i64>, closing: bool) -> Item {
        Item { text: text.into(), done, owner: owner.into(), due_at: due, closed_hint: closing }
    }

    #[test]
    fn the_status_line_has_a_fixed_shape_grounded_in_the_items() {
        let items = vec![
            item("Send the redline", true, "Priya", None, false),
            item("Confirm the signature date", false, "Dan", Some(day(2026, 12, 21)), false),
            item("Update the footer", false, "", Some(day(2026, 12, 8)), true),
            item("Waiting on Acme finance for the PO number", false, "", None, false),
        ];
        let ex = vec![("Legal check-in".to_string(), "The cap is agreed. We are still blocked on the signer.".to_string())];
        let s = status(&items, &ex, 2, "Legal check-in");
        assert_eq!(s.done, vec!["Send the redline (Priya)"]);
        assert_eq!(s.in_progress.len(), 2);
        assert_eq!(s.blocked_on.len(), 1, "the item that says waiting on, not a second copy from the excerpt");
        assert!(s.blocked_on[0].contains("Acme finance"));
        assert_eq!(s.next_step, "Update the footer due Tue 8 Dec", "the earliest date");
        assert_eq!(s.changed, "discussed in Legal check-in, 2 new action items, 1 may be done");
        let text = s.to_text();
        assert_eq!(text.lines().count(), 5);
        assert!(text.starts_with("Done: Send the redline (Priya)\nIn progress:"));
    }

    #[test]
    fn an_empty_track_says_dashes_not_inventions() {
        let s = status(&[], &[], 0, "");
        assert_eq!(s.to_text(), "Done: -\nIn progress: -\nBlocked on: -\nNext step: -\nChanged: -");
    }

    #[test]
    fn blocked_is_read_from_the_newest_excerpt_when_no_item_says_it() {
        let ex = vec![("Sync".to_string(), "Design is fine. We are waiting on legal for the final wording.".to_string())];
        let s = status(&[item("Ship the page", false, "", None, false)], &ex, 0, "");
        assert_eq!(s.blocked_on, vec!["We are waiting on legal for the final wording (Sync)"]);
    }
}

#[test]
fn filing_stores_owner_due_date_status_and_priority_survives_undo() {
    let db = Db::open_in_memory().unwrap();
    let mut r = Lcg::new(11);
    for _ in 0..2 {
        let c = add_meeting(&db, "contract", &lines_about(CONTRACT, 12, &mut r), &[]);
        file_meeting(&db, &HeuristicModel, c, &Config::default()).unwrap();
    }
    let m = add_meeting(&db, "Sync", &lines_about(CONTRACT, 12, &mut r), &["Priya to send the renewal invoice to the vendor by 21 December", "Review the contract terms with legal, waiting on procurement"]);
    file_meeting(&db, &HeuristicModel, m, &Config::default()).unwrap();
    let t = db.tracks().unwrap().remove(0);
    let d = db.track_detail(t.id).unwrap();
    let a = d.actions.iter().find(|a| a.text.starts_with("Priya")).expect("filed under the contract track");
    assert_eq!(a.owner, "Priya");
    assert!(a.due_at.is_some());
    assert!(t.status.starts_with("Done: -\nIn progress: "), "{}", t.status);
    assert!(t.status.contains("Blocked on: Review the contract terms"), "{}", t.status);
    assert!(t.status.contains("Next step: Priya to send the renewal invoice to the vendor by 21 December (Priya) due "), "{}", t.status);
    assert_eq!(t.priority, "none");
    db.set_track_priority(t.id, "now").unwrap();
    assert!(db.set_track_priority(t.id, "urgent").is_err());
    let snap = db.tracks_snapshot().unwrap();
    db.delete_track(t.id).unwrap();
    db.tracks_restore(&snap).unwrap();
    let back = db.tracks().unwrap().remove(0);
    assert_eq!((back.priority.as_str(), back.status.as_str()), ("now", t.status.as_str()));
    let a2 = db.track_detail(back.id).unwrap().actions.into_iter().find(|a| a.text.starts_with("Priya")).unwrap();
    assert_eq!((a2.owner.as_str(), a2.due_at), ("Priya", a.due_at));
}

/// Hand-written action items as people actually phrase them, with what a person would say owner and due date are
/// (`None` = nothing to find). Run with `cargo test -p meetesh-core --lib commitments_bench -- --nocapture`.
#[test]
fn commitments_bench() {
    use crate::tracks::commitments::{details, parse_due};
    const FRI: i64 = 1_796_378_400; // Friday 4 Dec 2026
    let d = |y, m, dd| parse_due(&format!("{y}-{m:02}-{dd:02}"), 0);
    let cases: Vec<(&str, &str, Option<i64>)> = vec![
        ("Priya to review the redline by Friday", "Priya", d(2026, 12, 4)),
        ("Dan will send the brief before the 21st", "Dan", d(2026, 12, 21)),
        ("Send the signature date to Acme (Dan) by next Tuesday", "Dan", d(2026, 12, 8)),
        ("Book the panel for Thursday", "", d(2026, 12, 10)),
        ("I'll draft the status update tomorrow", "You", d(2026, 12, 5)),
        ("Owner: Sam. Update the footer by end of the week", "Sam", d(2026, 12, 4)),
        ("Follow up with legal on 21 December", "", d(2026, 12, 21)),
        ("Maria to confirm the headcount in 2 weeks", "Maria", d(2026, 12, 18)),
        ("Share the take-home brief", "", None),
        ("Check the invoice numbers", "", None),
        ("Meera should file the expense report by the end of the month", "Meera", d(2026, 12, 31)),
        ("Ping @arjun about the staging deploy", "Arjun", None),
        ("Review Friday's notes", "", None),
        ("Legal to confirm the liability cap", "", None),
        ("Finish the pricing page copy on Monday", "", d(2026, 12, 7)),
        ("We need to decide on the vendor before December 15", "", d(2026, 12, 15)),
        ("Raj will schedule the interviews next week", "Raj", d(2026, 12, 11)),
        ("Follow-up call with Acme, due 2026-12-18", "", d(2026, 12, 18)),
        ("Prepare the demo for the customer", "", None),
        ("Sneha to send the offer letter today", "Sneha", d(2026, 12, 4)),
        ("Look into the latency spike on the database", "", None),
        ("Dan to fix the rollback script by Wed", "Dan", d(2026, 12, 9)),
        ("Update the roadmap deck in 3 days", "", d(2026, 12, 7)),
        ("Anil: rotate the API keys", "Anil", None),
        ("Collect feedback from the beta users on the 12th", "", d(2026, 12, 12)),
        ("I'm going to send the deck on Monday", "You", d(2026, 12, 7)),
        ("Let me check with legal", "You", None),
        ("Let it go to legal", "", None),
    ];
    let (mut owner_ok, mut owner_has, mut owner_wrong, mut due_ok, mut due_has, mut due_wrong) = (0, 0, 0, 0, 0, 0);
    for (text, owner, due) in &cases {
        let got = details(text, FRI, &[]);
        if !owner.is_empty() {
            owner_has += 1;
            if got.owner == *owner {
                owner_ok += 1;
            }
        }
        if got.owner != *owner && !got.owner.is_empty() {
            owner_wrong += 1;
            println!("WRONG OWNER  {text:?}: got {:?}, wanted {:?}", got.owner, owner);
        }
        if due.is_some() {
            due_has += 1;
            if got.due_at == *due {
                due_ok += 1;
            } else {
                println!("MISSED DUE   {text:?}: got {:?}, wanted {:?}", got.due_at, due);
            }
        }
        if got.due_at.is_some() && got.due_at != *due && due.is_none() {
            due_wrong += 1;
            println!("INVENTED DUE {text:?}: got {:?}", got.due_at);
        }
    }
    println!("owners found {owner_ok}/{owner_has}, wrong or invented {owner_wrong}; due dates right {due_ok}/{due_has}, invented {due_wrong}; {} actions", cases.len());
    assert_eq!(owner_wrong, 0, "never name the wrong person");
    assert_eq!(due_wrong, 0, "never invent a date");
    assert!(owner_ok * 10 >= owner_has * 8 && due_ok * 10 >= due_has * 8, "at least 80% of what is there is found");
}
