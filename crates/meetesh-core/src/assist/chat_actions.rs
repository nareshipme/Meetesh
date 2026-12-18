//! Chat requests that change something: "star this meeting", "set the category of Acme sync to Customer",
//! "add action 'Send the invoice' to thread Acme".
//!
//! Nothing here uses the language model, so a request is never guessed at: the words are matched against a few fixed
//! forms. A request becomes a [`Proposal`] that says exactly what will change; nothing is written until the person
//! confirms, and applying a change returns the change that undoes it.

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::error::{Error, Result};

/// One change the person can confirm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatAction {
    Star { meeting_id: i64, starred: bool },
    /// An empty category clears it.
    SetCategory { meeting_id: i64, category: String },
    AddThreadAction { track_id: i64, meeting_id: i64, text: String },
    /// Only produced as the undo of `AddThreadAction`.
    RemoveThreadAction { action_id: i64 },
    /// Give a thread a new name; the undo is the same change back to the old name.
    RenameThread { track_id: i64, name: String },
}

/// What will change, in words, before anything is written.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Proposal {
    pub action: ChatAction,
    /// One line: "Star “Acme sync”".
    pub summary: String,
    /// What it is now, and anything worth knowing.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Parsed {
    /// Not a request to change anything: ask the model as usual.
    Question,
    Proposal { proposal: Proposal },
    /// It looks like a request to change something but could not be understood or matched; say why.
    Unclear { message: String },
}

const THIS: &[&str] = &["this meeting", "this one", "this", "it", "the meeting", "the current meeting", "the last meeting", "last meeting", "the latest meeting", "latest meeting"];
const HELP: &str = "I can add an action to a thread like this: “add action ‘Send the invoice’ to thread Acme” or “add action to Acme: Send the invoice”. I can also star a meeting, set its category or rename a thread (“rename thread Acme to Acme renewal”).";

fn unclear(m: impl Into<String>) -> Parsed {
    Parsed::Unclear { message: m.into() }
}

fn trim_text(s: &str) -> &str {
    s.trim().trim_end_matches(['.', '!', '?']).trim().trim_matches(|c| c == '"' || c == '“' || c == '”' || c == '\'' || c == '‘' || c == '’').trim()
}

/// `text` without `prefix` (compared without case), when it starts with it.
fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let n = prefix.chars().count();
    let head: String = text.chars().take(n).collect();
    if head.to_lowercase() == prefix.to_lowercase() {
        let byte = text.char_indices().nth(n).map(|(i, _)| i).unwrap_or(text.len());
        Some(&text[byte..])
    } else {
        None
    }
}

/// The meeting a phrase names: "this meeting" (the open or recording one, else the latest) or part of a title.
fn find_meeting(db: &Db, phrase: &str, context: Option<i64>) -> std::result::Result<i64, String> {
    let p = trim_text(phrase).to_lowercase();
    if p.is_empty() {
        return Err("Say which meeting.".into());
    }
    let all = db.list_meetings().map_err(|e| e.to_string())?;
    if THIS.contains(&p.as_str()) {
        if let Some(c) = context.filter(|c| all.iter().any(|m| m.id == *c)) {
            return Ok(c);
        }
        return all.first().map(|m| m.id).ok_or_else(|| "There are no meetings yet.".to_string());
    }
    let p = p.strip_prefix("the ").unwrap_or(&p).trim_end_matches(" meeting").trim().to_string();
    if let Some(m) = all.iter().find(|m| m.title.to_lowercase() == p) {
        return Ok(m.id);
    }
    let hits: Vec<_> = all.iter().filter(|m| m.title.to_lowercase().contains(&p)).collect();
    match hits.len() {
        0 => Err(format!("I found no meeting titled like “{}”.", trim_text(phrase))),
        1 => Ok(hits[0].id),
        n => Err(format!(
            "{n} meetings match “{}”: {}. Use more of the title.",
            trim_text(phrase),
            hits.iter().take(3).map(|m| format!("“{}”", m.title)).collect::<Vec<_>>().join(", ")
        )),
    }
}

fn find_thread(db: &Db, phrase: &str) -> std::result::Result<i64, String> {
    let mut p = trim_text(phrase).to_lowercase();
    if let Some(r) = p.strip_prefix("the ") {
        p = r.to_string();
    }
    if let Some(r) = p.strip_prefix("thread ") {
        p = r.trim().to_string();
    }
    let p = p.trim_end_matches(" thread").trim().to_string();
    if p.is_empty() {
        return Err("Say which thread.".into());
    }
    let tracks = db.tracks().map_err(|e| e.to_string())?;
    if let Some(t) = tracks.iter().find(|t| t.name.to_lowercase() == p) {
        return Ok(t.id);
    }
    let hits: Vec<_> = tracks.iter().filter(|t| t.name.to_lowercase().contains(&p)).collect();
    match hits.len() {
        0 => Err(format!("I found no thread named like “{}”.", trim_text(phrase))),
        1 => Ok(hits[0].id),
        n => Err(format!("{n} threads match “{}”: {}. Use more of the name.", trim_text(phrase), hits.iter().take(3).map(|t| format!("“{}”", t.name)).collect::<Vec<_>>().join(", "))),
    }
}

/// Split "<a><sep><b>" at the LAST occurrence of `sep` (ASCII separator, compared without case).
fn rsplit_word<'a>(s: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let lower = s.to_lowercase();
    if lower.len() != s.len() {
        return None; // case mapping changed the length: do not guess byte positions
    }
    let i = lower.rfind(sep)?;
    Some((&s[..i], &s[i + sep.len()..]))
}

/// Read a typed request. `context` is the meeting being recorded or looked at, which "this meeting" means.
pub fn propose(db: &Db, text: &str, context: Option<i64>) -> Result<Parsed> {
    let t = text.trim();

    // star / unstar
    for (prefix, starred) in [("unstar ", false), ("un-star ", false), ("star ", true)] {
        if let Some(rest) = after(t, prefix) {
            return Ok(match find_meeting(db, rest, context) {
                Ok(id) => star_proposal(db, id, starred)?,
                Err(m) => unclear(m),
            });
        }
    }
    if let Some(rest) = after(t, "remove the star from ").or_else(|| after(t, "remove star from ")) {
        return Ok(match find_meeting(db, rest, context) {
            Ok(id) => star_proposal(db, id, false)?,
            Err(m) => unclear(m),
        });
    }

    // category
    if let Some(rest) = after(t, "set the category of ").or_else(|| after(t, "set category of ")).or_else(|| after(t, "set the category for ")).or_else(|| after(t, "set category for ")) {
        return match rsplit_word(rest, " to ") {
            Some((who, cat)) => category_proposal(db, who, cat, context),
            None => Ok(unclear("Say the category too: “set the category of Acme sync to Customer”.")),
        };
    }
    if let Some(rest) = after(t, "set the category to ").or_else(|| after(t, "set category to ")) {
        return category_proposal(db, "this meeting", rest, context);
    }
    for prefix in ["categorize ", "categorise "] {
        if let Some(rest) = after(t, prefix) {
            return match rsplit_word(rest, " as ") {
                Some((who, cat)) => category_proposal(db, who, cat, context),
                None => Ok(unclear("Say the category too: “categorize Acme sync as Customer”.")),
            };
        }
    }

    // rename a thread
    if let Some(rest) = after(t, "rename the thread ").or_else(|| after(t, "rename thread ")) {
        return rename_thread_proposal(db, rest);
    }

    // add an action to a thread
    let rest = ["add an action item ", "add an action ", "add action item ", "add action ", "add a task ", "add task ", "add a to-do ", "add a todo "].iter().find_map(|p| after(t, p));
    if let Some(rest) = rest {
        return add_action_proposal(db, rest);
    }
    Ok(Parsed::Question)
}

/// "Acme to Acme renewal" (what follows "rename thread ").
fn rename_thread_proposal(db: &Db, rest: &str) -> Result<Parsed> {
    let Some((old, new)) = rsplit_word(rest, " to ") else {
        return Ok(unclear("Say the new name too: “rename thread Acme to Acme renewal”."));
    };
    let new = trim_text(new).to_string();
    if new.is_empty() {
        return Ok(unclear("What should the thread be called?"));
    }
    if new.chars().count() > 80 {
        return Ok(unclear("A thread name is short (80 characters at most)."));
    }
    let track_id = match find_thread(db, old) {
        Ok(id) => id,
        Err(m) => return Ok(unclear(m)),
    };
    let was = db.tracks()?.into_iter().find(|t| t.id == track_id).map(|t| t.name).unwrap_or_default();
    if was == new {
        return Ok(unclear(format!("The thread is already called “{was}”.")));
    }
    Ok(Parsed::Proposal {
        proposal: Proposal {
            action: ChatAction::RenameThread { track_id, name: new.clone() },
            summary: format!("Rename the thread “{was}” to “{new}”"),
            detail: "Only the name changes; its meetings and actions stay. A name you give is not changed again by the app.".into(),
        },
    })
}

fn star_proposal(db: &Db, id: i64, starred: bool) -> Result<Parsed> {
    let m = db.get_meeting(id)?;
    let summary = if starred { format!("Star “{}”", m.title) } else { format!("Remove the star from “{}”", m.title) };
    let detail = if m.starred == starred {
        format!("It is already {}; nothing would change.", if starred { "starred" } else { "not starred" })
    } else {
        format!("Now: {}.", if m.starred { "starred" } else { "not starred" })
    };
    Ok(Parsed::Proposal { proposal: Proposal { action: ChatAction::Star { meeting_id: id, starred }, summary, detail } })
}

fn category_proposal(db: &Db, who: &str, category: &str, context: Option<i64>) -> Result<Parsed> {
    let id = match find_meeting(db, who, context) {
        Ok(id) => id,
        Err(m) => return Ok(unclear(m)),
    };
    let mut cat = trim_text(category).to_string();
    if ["none", "nothing", "no category", "clear", "empty"].contains(&cat.to_lowercase().as_str()) {
        cat.clear();
    }
    if cat.chars().count() > 40 {
        return Ok(unclear("A category is a short name (40 characters at most)."));
    }
    let m = db.get_meeting(id)?;
    let was = if m.category.is_empty() { "no category".to_string() } else { format!("“{}”", m.category) };
    let (summary, now) = if cat.is_empty() {
        (format!("Clear the category of “{}”", m.title), "no category".to_string())
    } else {
        (format!("Set the category of “{}” to “{cat}”", m.title), format!("“{cat}”"))
    };
    Ok(Parsed::Proposal { proposal: Proposal { action: ChatAction::SetCategory { meeting_id: id, category: cat }, summary, detail: format!("Now: {was}. After: {now}.") } })
}

/// "'Send the invoice' to thread Acme" or "to Acme: Send the invoice" (what follows "add action ").
fn add_action_proposal(db: &Db, rest: &str) -> Result<Parsed> {
    let rest = rest.trim();
    let (thread, text) = if let Some(r) = ["to ", "for ", "on ", "in "].iter().find_map(|p| after(rest, p)) {
        match r.split_once(':') {
            Some((th, tx)) => (th.to_string(), tx.to_string()),
            None => return Ok(unclear("Put a colon between the thread and the action: “add action to Acme: Send the invoice”.")),
        }
    } else {
        // The text may be quoted; otherwise the word "thread" must mark where the thread's name starts.
        let quoted = rest.starts_with(['"', '“', '\'', '‘']);
        let seps: &[&str] = if quoted {
            &[" to the thread ", " to thread ", " in thread ", " on thread ", " for thread ", " to the ", " to ", " for ", " on ", " in "]
        } else {
            &[" to the thread ", " to thread ", " in thread ", " on thread ", " for thread "]
        };
        match seps.iter().find_map(|s| rsplit_word(rest, s)) {
            Some((tx, th)) => (th.to_string(), tx.to_string()),
            None => return Ok(unclear(HELP)),
        }
    };
    let text = trim_text(&text).to_string();
    if text.is_empty() {
        return Ok(unclear("What should the action say?"));
    }
    if text.chars().count() > 300 {
        return Ok(unclear("An action is a short sentence (300 characters at most)."));
    }
    let track_id = match find_thread(db, &thread) {
        Ok(id) => id,
        Err(m) => return Ok(unclear(m)),
    };
    let Some(meeting_id) = db.track_latest_meeting(track_id)? else {
        return Ok(unclear("That thread has no meetings yet, so I do not know which meeting to file the action under."));
    };
    let name = db.tracks()?.into_iter().find(|t| t.id == track_id).map(|t| t.name).unwrap_or_default();
    let m = db.get_meeting(meeting_id)?;
    Ok(Parsed::Proposal {
        proposal: Proposal {
            action: ChatAction::AddThreadAction { track_id, meeting_id, text: text.clone() },
            summary: format!("Add the action “{text}” to the thread “{name}”"),
            detail: format!("It is filed under “{}”, the thread's latest meeting. Nobody is named as owner.", m.title),
        },
    })
}

/// Make the change. Returns the change that undoes it (`None` when there is nothing to undo).
pub fn apply(db: &Db, action: &ChatAction) -> Result<Option<ChatAction>> {
    match action {
        ChatAction::Star { meeting_id, starred } => {
            let was = db.get_meeting(*meeting_id)?.starred;
            db.set_starred(*meeting_id, *starred)?;
            Ok(Some(ChatAction::Star { meeting_id: *meeting_id, starred: was }))
        }
        ChatAction::SetCategory { meeting_id, category } => {
            let was = db.get_meeting(*meeting_id)?.category;
            db.set_category(*meeting_id, category)?;
            Ok(Some(ChatAction::SetCategory { meeting_id: *meeting_id, category: was }))
        }
        ChatAction::AddThreadAction { track_id, meeting_id, text } => {
            db.get_meeting(*meeting_id)?;
            if !db.tracks()?.iter().any(|t| t.id == *track_id) {
                return Err(Error::Other("That thread no longer exists.".into()));
            }
            let id = db.add_track_action(Some(*track_id), *meeting_id, text)?;
            Ok(Some(ChatAction::RemoveThreadAction { action_id: id }))
        }
        ChatAction::RenameThread { track_id, name } => {
            let Some(was) = db.tracks()?.into_iter().find(|t| t.id == *track_id).map(|t| t.name) else {
                return Err(Error::Other("That thread no longer exists.".into()));
            };
            db.rename_track(*track_id, name)?;
            Ok(Some(ChatAction::RenameThread { track_id: *track_id, name: was }))
        }
        ChatAction::RemoveThreadAction { action_id } => {
            db.purge_action(*action_id)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Db, i64, i64, i64) {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("Acme sync")).unwrap();
        let b = db.create_meeting(Some("Weekly planning")).unwrap();
        let t = db.create_track("Acme renewal", true).unwrap();
        db.add_track_segment(Some(t), a.id, 0, 1000, "we renew in March", 4, "assigned").unwrap();
        (db, a.id, b.id, t)
    }

    fn proposal(p: Parsed) -> Proposal {
        match p {
            Parsed::Proposal { proposal } => proposal,
            other => panic!("expected a proposal, got {other:?}"),
        }
    }

    #[test]
    fn ordinary_questions_are_left_to_the_model() {
        let (db, ..) = setup();
        for q in ["What did we decide about pricing?", "Who is starring in the demo?", "How many tasks are open?", "Tell me about the Acme thread"] {
            assert_eq!(propose(&db, q, None).unwrap(), Parsed::Question, "{q}");
        }
    }

    #[test]
    fn star_this_meeting_means_the_open_one_else_the_latest() {
        let (db, a, b, _) = setup();
        let p = proposal(propose(&db, "Star this meeting", Some(a)).unwrap());
        assert_eq!(p.action, ChatAction::Star { meeting_id: a, starred: true });
        assert!(p.summary.contains("Acme sync"));
        let p = proposal(propose(&db, "star this meeting.", None).unwrap());
        assert_eq!(p.action, ChatAction::Star { meeting_id: b, starred: true });
    }

    #[test]
    fn a_proposal_changes_nothing_until_applied_and_the_change_can_be_undone() {
        let (db, a, _, _) = setup();
        let p = proposal(propose(&db, "star acme sync", None).unwrap());
        assert!(!db.get_meeting(a).unwrap().starred, "proposing must not write");
        let undo = apply(&db, &p.action).unwrap().unwrap();
        assert!(db.get_meeting(a).unwrap().starred);
        apply(&db, &undo).unwrap();
        assert!(!db.get_meeting(a).unwrap().starred);
    }

    #[test]
    fn unstar_and_remove_the_star() {
        let (db, a, ..) = setup();
        db.set_starred(a, true).unwrap();
        for q in ["unstar Acme sync", "remove the star from the Acme sync meeting"] {
            let p = proposal(propose(&db, q, None).unwrap());
            assert_eq!(p.action, ChatAction::Star { meeting_id: a, starred: false }, "{q}");
            assert!(p.detail.contains("Now: starred"));
        }
    }

    #[test]
    fn a_title_that_matches_two_meetings_is_not_guessed() {
        let (db, ..) = setup();
        db.create_meeting(Some("Acme budget")).unwrap();
        match propose(&db, "star acme", None).unwrap() {
            Parsed::Unclear { message } => assert!(message.contains("2 meetings match")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(propose(&db, "star nothing like it", None).unwrap(), Parsed::Unclear { .. }));
    }

    #[test]
    fn set_a_category_in_each_form_and_undo_it() {
        let (db, a, _, _) = setup();
        db.set_category(a, "Stand-up").unwrap();
        for q in ["set the category of Acme sync to Customer", "Set category for acme sync to Customer.", "categorize Acme sync as Customer", "set the category of this meeting to Customer"] {
            let p = proposal(propose(&db, q, Some(a)).unwrap());
            assert_eq!(p.action, ChatAction::SetCategory { meeting_id: a, category: "Customer".into() }, "{q}");
            assert!(p.detail.contains("“Stand-up”"));
        }
        let p = proposal(propose(&db, "set the category of Acme sync to Customer", None).unwrap());
        let undo = apply(&db, &p.action).unwrap().unwrap();
        assert_eq!(db.get_meeting(a).unwrap().category, "Customer");
        apply(&db, &undo).unwrap();
        assert_eq!(db.get_meeting(a).unwrap().category, "Stand-up");
        let p = proposal(propose(&db, "set the category of acme sync to none", None).unwrap());
        assert_eq!(p.action, ChatAction::SetCategory { meeting_id: a, category: String::new() });
        assert!(p.summary.starts_with("Clear"));
    }

    #[test]
    fn add_an_action_to_a_thread_in_each_form_and_undo_it() {
        let (db, a, _, t) = setup();
        for q in ["add action 'Send the invoice' to thread Acme", "Add an action to Acme renewal: Send the invoice", "add action “Send the invoice” to the Acme thread", "add action Send the invoice to thread acme renewal."] {
            let p = proposal(propose(&db, q, None).unwrap());
            assert_eq!(p.action, ChatAction::AddThreadAction { track_id: t, meeting_id: a, text: "Send the invoice".into() }, "{q}");
            assert!(p.detail.contains("Acme sync"));
        }
        assert!(db.track_actions_open(t).unwrap().is_empty(), "proposing must not write");
        let p = proposal(propose(&db, "add action 'Send the invoice' to thread Acme", None).unwrap());
        let undo = apply(&db, &p.action).unwrap().unwrap();
        assert_eq!(db.track_actions_open(t).unwrap().len(), 1);
        assert_eq!(apply(&db, &undo).unwrap(), None);
        assert!(db.track_actions_open(t).unwrap().is_empty());
    }

    #[test]
    fn an_action_request_that_cannot_be_read_says_what_is_accepted() {
        let (db, ..) = setup();
        match propose(&db, "add action send the invoice to Acme", None).unwrap() {
            Parsed::Unclear { message } => assert!(message.contains("add action")),
            other => panic!("{other:?}"),
        }
        assert!(matches!(propose(&db, "add action 'x' to thread Nonexistent", None).unwrap(), Parsed::Unclear { .. }));
    }

    #[test]
    fn an_empty_thread_cannot_take_an_action_because_there_is_no_meeting_to_file_it_under() {
        let (db, ..) = setup();
        db.create_track("Empty", true).unwrap();
        match propose(&db, "add action 'x' to thread Empty", None).unwrap() {
            Parsed::Unclear { message } => assert!(message.contains("no meetings")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn applying_to_something_that_is_gone_is_an_error_not_a_silent_skip() {
        let (db, ..) = setup();
        assert!(apply(&db, &ChatAction::Star { meeting_id: 999, starred: true }).is_err());
        assert!(apply(&db, &ChatAction::AddThreadAction { track_id: 999, meeting_id: 1, text: "x".into() }).is_err());
    }

    #[test]
    fn non_english_text_and_odd_case_do_not_panic() {
        let (db, ..) = setup();
        for q in ["STAR ΑΛΦΑ", "set the category of İstanbul to Ünï", "add action 中文 to thread 中文", "star ", "add action İİİ to thread İİİ"] {
            let _ = propose(&db, q, None).unwrap();
        }
    }

    #[test]
    fn renaming_a_thread_is_proposed_applied_and_undone() {
        let (db, _, _, t) = setup();
        let p = proposal(propose(&db, "rename thread acme to Acme renewal 2027", None).unwrap());
        assert_eq!(p.action, ChatAction::RenameThread { track_id: t, name: "Acme renewal 2027".into() });
        assert!(db.tracks().unwrap().iter().any(|x| x.name == "Acme renewal"), "proposing must not write");
        let undo = apply(&db, &p.action).unwrap().unwrap();
        assert!(db.tracks().unwrap().iter().any(|x| x.name == "Acme renewal 2027"));
        apply(&db, &undo).unwrap();
        assert!(db.tracks().unwrap().iter().any(|x| x.name == "Acme renewal"));
        assert!(matches!(propose(&db, "rename thread acme", None).unwrap(), Parsed::Unclear { .. }));
        assert!(matches!(propose(&db, "rename thread nothing like it to X", None).unwrap(), Parsed::Unclear { .. }));
        assert!(matches!(propose(&db, "rename thread acme renewal to Acme renewal", None).unwrap(), Parsed::Unclear { .. }));
        assert!(apply(&db, &ChatAction::RenameThread { track_id: 999, name: "x".into() }).is_err());
    }
}
