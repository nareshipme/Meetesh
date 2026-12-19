//! Things worth a look, offered as suggestions on Home: a thread you marked Now or Next that has gone quiet while
//! actions are still open, and an action of yours that is due soon or overdue.
//!
//! Only offered, never done: nothing is changed, and each one can be dismissed (it stays dismissed; a quiet thread is
//! offered again only after it had another meeting and went quiet again). Plain rules, no model.
//!
//! "Someone senior asked": an open action of yours that a person you listed as senior (Settings > Profile) asked for.
//! Nothing is guessed about who is senior; only the names the person wrote count.

use serde::Serialize;

use crate::db::Db;
use crate::Result;

const DAY: i64 = 86_400;
/// A thread is "quiet" after this many days without a meeting.
pub const QUIET_DAYS: i64 = 7;
/// An action is "due soon" this many days ahead.
pub const SOON_DAYS: i64 = 2;
const MAX_NUDGES: usize = 5;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Nudge {
    /// Stable key, used to dismiss it.
    pub key: String,
    /// "quiet", "due" or "senior".
    pub kind: String,
    pub track_id: Option<i64>,
    pub action_id: Option<i64>,
    /// One line: the thread's name or the action's text.
    pub title: String,
    /// Why: "No meeting for 9 days; 2 actions still open." / "Due tomorrow." / "Overdue by 3 days."
    pub detail: String,
    /// Sort weight, higher first (overdue before due before quiet).
    pub urgency: i64,
}

fn dismissed_key(key: &str) -> String {
    format!("nudge_dismissed.{key}")
}

/// Stop offering this nudge.
pub fn dismiss(db: &Db, key: &str) -> Result<()> {
    db.set_setting(&dismissed_key(key), "1")
}

fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Whether two names are the same person: equal ignoring case, or one is a single word that is the other's first word
/// ("Dana" and "Dana Rao"). Names are as the notes wrote them, so this is a hint, not an identity.
fn same_person(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let first = |x: &str| x.split_whitespace().next().unwrap_or("").to_string();
    (!a.contains(' ') && a == first(&b)) || (!b.contains(' ') && b == first(&a))
}

/// What is worth a look at time `now` (seconds since 1970), most urgent first, at most five.
pub fn nudges(db: &Db, now: i64) -> Result<Vec<Nudge>> {
    let mut out: Vec<Nudge> = Vec::new();
    let me: Vec<String> = {
        let mut v = db.profile()?.all_names();
        v.push("you".into());
        v.push("me".into());
        v
    };

    // Quiet threads: marked Now or Next, with open actions, newest meeting at least a week old.
    let rows = db.marked_thread_activity()?;
    for (id, name, last, open) in rows {
        let Some(last) = last else { continue };
        let days = (now - last) / DAY;
        if open > 0 && days >= QUIET_DAYS {
            out.push(Nudge {
                key: format!("quiet:{id}:{last}"),
                kind: "quiet".into(),
                track_id: Some(id),
                action_id: None,
                title: name,
                detail: format!("No meeting for {}; {} still open.", plural(days, "day", "days"), plural(open, "action", "actions")),
                urgency: days,
            });
        }
    }

    // Actions of yours that are due within two days or overdue.
    let rows = db.open_actions_with_due()?;
    for (id, track_id, text, owner, due) in rows {
        if !me.contains(&owner.trim().to_lowercase()) {
            continue;
        }
        let left = due - now;
        if left > SOON_DAYS * DAY {
            continue;
        }
        let detail = if left < 0 {
            format!("Overdue by {}.", plural((-left + DAY - 1) / DAY, "day", "days"))
        } else if left < DAY {
            "Due today.".to_string()
        } else {
            format!("Due in {}.", plural(left / DAY, "day", "days"))
        };
        out.push(Nudge { key: format!("due:{id}:{due}"), kind: "due".into(), track_id, action_id: Some(id), title: text, detail, urgency: 1_000 - left / DAY });
    }

    // Actions of yours that someone you listed as senior asked for.
    let senior = db.profile()?.senior;
    if !senior.is_empty() {
        for (id, track_id, text, owner, asker) in db.open_actions_asked()? {
            if !me.contains(&owner.trim().to_lowercase()) || !senior.iter().any(|s| same_person(s, &asker)) {
                continue;
            }
            out.push(Nudge { key: format!("senior:{id}"), kind: "senior".into(), track_id, action_id: Some(id), title: text, detail: format!("{} asked for this and it is still open.", asker.trim()), urgency: 500 });
        }
    }

    let mut kept = Vec::new();
    for n in out {
        if db.get_setting(&dismissed_key(&n.key))?.is_none() {
            kept.push(n);
        }
    }
    kept.sort_by(|a, b| b.urgency.cmp(&a.urgency).then(a.key.cmp(&b.key)));
    kept.truncate(MAX_NUDGES);
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    /// A thread with one meeting `days_ago` days before NOW, one open action, and the given priority.
    fn thread(db: &Db, name: &str, days_ago: i64, priority: &str) -> (i64, i64, i64) {
        let m = db.create_meeting(Some("Sync")).unwrap();
        db.set_meeting_created_at(m.id, NOW - days_ago * DAY);
        let t = db.create_track(name, true).unwrap();
        db.add_track_segment(Some(t), m.id, 0, 1000, "x", 1, "assigned").unwrap();
        db.set_track_priority(t, priority).unwrap();
        let a = db.add_track_action(Some(t), m.id, "Send the redline").unwrap();
        (t, m.id, a)
    }

    #[test]
    fn a_marked_thread_quiet_for_a_week_with_open_actions_is_offered_once_with_the_reason() {
        let db = Db::open_in_memory().unwrap();
        let (t, ..) = thread(&db, "Acme renewal", 9, "now");
        let n = nudges(&db, NOW).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].kind.as_str(), n[0].track_id), ("quiet", Some(t)));
        assert_eq!(n[0].detail, "No meeting for 9 days; 1 action still open.");
        dismiss(&db, &n[0].key).unwrap();
        assert!(nudges(&db, NOW).unwrap().is_empty(), "a dismissed nudge stays dismissed");
    }

    #[test]
    fn recent_unmarked_or_finished_threads_are_left_alone() {
        let db = Db::open_in_memory().unwrap();
        thread(&db, "Recent", 3, "now");
        thread(&db, "Unplaced", 20, "none");
        thread(&db, "Later", 20, "later");
        let (_, _, a) = thread(&db, "Done", 20, "next");
        db.set_action_done(a, true).unwrap();
        assert!(nudges(&db, NOW).unwrap().is_empty());
    }

    #[test]
    fn a_quiet_thread_is_offered_again_only_after_another_meeting_and_another_quiet_spell() {
        let db = Db::open_in_memory().unwrap();
        let (t, m, _) = thread(&db, "Acme", 9, "now");
        let first = nudges(&db, NOW).unwrap();
        dismiss(&db, &first[0].key).unwrap();
        let m2 = db.create_meeting(Some("Later sync")).unwrap();
        db.set_meeting_created_at(m2.id, NOW - 8 * DAY);
        db.add_track_segment(Some(t), m2.id, 0, 1000, "x", 1, "assigned").unwrap();
        let again = nudges(&db, NOW).unwrap();
        assert_eq!(again.len(), 1);
        assert_ne!(again[0].key, first[0].key);
        let _ = m;
    }

    #[test]
    fn my_actions_due_soon_or_overdue_are_offered_most_urgent_first_and_others_are_not() {
        let db = Db::open_in_memory().unwrap();
        db.set_profile(&crate::db::Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], role: String::new(), about: String::new(), senior: vec![] }).unwrap();
        let (t, m, a1) = thread(&db, "Acme", 1, "none");
        let a2 = db.add_track_action(Some(t), m, "Call legal").unwrap();
        let a3 = db.add_track_action(Some(t), m, "Book the room").unwrap();
        let a4 = db.add_track_action(Some(t), m, "Someone else's job").unwrap();
        let a5 = db.add_track_action(Some(t), m, "Far away").unwrap();
        db.set_action_details(a1, "Priya", "", Some(NOW + DAY / 2)).unwrap(); // today
        db.set_action_details(a2, "you", "", Some(NOW - 3 * DAY + 10)).unwrap(); // overdue
        db.set_action_details(a3, "priya nair", "", Some(NOW + 2 * DAY - 10)).unwrap(); // in 1 day
        db.set_action_details(a4, "Dan", "", Some(NOW - DAY)).unwrap(); // not mine
        db.set_action_details(a5, "Priya", "", Some(NOW + 9 * DAY)).unwrap(); // not soon
        let n = nudges(&db, NOW).unwrap();
        let details: Vec<_> = n.iter().map(|x| x.detail.as_str()).collect();
        assert_eq!(details, ["Overdue by 3 days.", "Due today.", "Due in 1 day."]);
        assert_eq!(n[0].title, "Call legal");
    }

    #[test]
    fn nudging_changes_nothing_and_at_most_five_are_offered() {
        let db = Db::open_in_memory().unwrap();
        for i in 0..7 {
            thread(&db, &format!("Thread {i}"), 10 + i, "now");
        }
        let before = db.tracks().unwrap();
        assert_eq!(nudges(&db, NOW).unwrap().len(), 5);
        assert_eq!(db.tracks().unwrap(), before);
    }

    #[test]
    fn an_action_a_senior_person_asked_you_for_is_offered_and_other_askers_are_not() {
        let db = Db::open_in_memory().unwrap();
        let (_, _, a) = thread(&db, "Acme renewal", 1, "later");
        db.set_profile(&crate::db::Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], senior: vec!["Dana Rao".into()], ..Default::default() }).unwrap();
        db.set_action_details(a, "Priya", "Dana", None).unwrap(); // "Dana" is the first word of "Dana Rao"
        let n = nudges(&db, NOW).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].kind.as_str(), n[0].action_id), ("senior", Some(a)));
        assert!(n[0].detail.contains("Dana asked"));
        // someone else asked: nothing
        db.set_action_details(a, "Priya", "Sam", None).unwrap();
        assert!(nudges(&db, NOW).unwrap().is_empty());
        // it was asked of somebody else: nothing
        db.set_action_details(a, "Sam", "Dana Rao", None).unwrap();
        assert!(nudges(&db, NOW).unwrap().is_empty());
        // nobody listed as senior: nothing
        db.set_action_details(a, "Priya", "Dana Rao", None).unwrap();
        assert_eq!(nudges(&db, NOW).unwrap().len(), 1, "it is offered again before the list is emptied");
        db.set_profile(&crate::db::Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], ..Default::default() }).unwrap();
        assert!(nudges(&db, NOW).unwrap().is_empty());
    }
}
