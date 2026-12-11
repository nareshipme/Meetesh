//! Who asked for an action, who owns it and when it is due, found in the words of the notes and the transcript, and
//! the fixed-shape status line of a track. All keyword rules, no model: they are cheap, explainable and measured in
//! `docs/bench/tracks`. When they are not sure they say nothing (empty owner, no date) rather than guess.
//!
//! Dates are worked out in UTC from the meeting's own date ("by Friday" means the first Friday on or after the
//! day of the meeting), so near midnight in other time zones a date can be a day off.

use crate::asr::Source;
use crate::TranscriptSegment;

const DAY: i64 = 86_400;
const WEEKDAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    days_from_civil(if m == 12 { y + 1 } else { y }, if m == 12 { 1 } else { m + 1 }, 1) - days_from_civil(y, m, 1)
}

/// 0 = Monday.
fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).map(String::from).collect()
}

fn ordinal(w: &str) -> Option<i64> {
    let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
    let rest = &w[digits.len()..];
    if digits.is_empty() || digits.len() > 2 || !(rest.is_empty() || matches!(rest, "st" | "nd" | "rd" | "th")) {
        return None;
    }
    digits.parse().ok().filter(|d| (1..=31).contains(d))
}

fn month_of(w: &str) -> Option<i64> {
    let w = w.trim_end_matches('.');
    MONTHS.iter().position(|m| *m == w || (w.len() == 3 && m.starts_with(w)) || (w == "sept" && *m == "september")).map(|i| i as i64 + 1)
}

fn weekday_of(w: &str) -> Option<i64> {
    match w {
        "monday" | "mon" => Some(0),
        "tuesday" | "tue" | "tues" => Some(1),
        "wednesday" | "wed" => Some(2),
        "thursday" | "thu" | "thur" | "thurs" => Some(3),
        "friday" | "fri" => Some(4),
        "saturday" | "sat" => Some(5),
        "sunday" | "sun" => Some(6),
        _ => None,
    }
}

/// The day (midnight UTC, as a Unix time) an action is due, from words like "by Friday", "before the 21st",
/// "on 21 December", "in 3 days", "end of the week", "tomorrow", or `2026-12-21`. `base` is the meeting's time.
pub fn parse_due(text: &str, base: i64) -> Option<i64> {
    let today = base.div_euclid(DAY);
    let (y, m, _) = civil_from_days(today);
    let w = words(text);
    let has = |s: &str| w.iter().any(|x| x == s);
    for tok in text.split_whitespace() {
        let t = tok.trim_matches(|c: char| !(c.is_ascii_digit() || c == '-'));
        let p: Vec<&str> = t.split('-').collect();
        if p.len() == 3 && p[0].len() == 4 {
            if let (Ok(yy), Ok(mm), Ok(dd)) = (p[0].parse::<i64>(), p[1].parse::<i64>(), p[2].parse::<i64>()) {
                if (1..=12).contains(&mm) && dd >= 1 && dd <= days_in_month(yy, mm) {
                    return Some(days_from_civil(yy, mm, dd) * DAY);
                }
            }
        }
    }
    // "21 December", "December 21st", "21st of December"
    for i in 0..w.len() {
        let (mo, d) = match (month_of(&w[i]), ordinal(&w[i])) {
            (Some(mo), _) => {
                let d = w.get(i + 1).and_then(|x| ordinal(x));
                (Some(mo), d)
            }
            (None, Some(d)) => {
                let mo = if w.get(i + 1).map(String::as_str) == Some("of") { w.get(i + 2) } else { w.get(i + 1) }.and_then(|x| month_of(x));
                (mo, Some(d))
            }
            _ => (None, None),
        };
        if let (Some(mo), Some(d)) = (mo, d) {
            if d <= days_in_month(y, mo) {
                let this = days_from_civil(y, mo, d);
                let day = if this >= today { this } else { days_from_civil(y + 1, mo, d) };
                return Some(day * DAY);
            }
        }
    }
    // relative: "in 3 days / 2 weeks"
    for i in 0..w.len().saturating_sub(2) {
        if w[i] == "in" {
            if let Ok(n) = w[i + 1].parse::<i64>() {
                match w[i + 2].trim_end_matches('s') {
                    "day" => return Some((today + n) * DAY),
                    "week" => return Some((today + 7 * n) * DAY),
                    _ => {}
                }
            }
        }
    }
    if has("today") || has("tonight") {
        return Some(today * DAY);
    }
    if has("tomorrow") {
        return Some((today + 1) * DAY);
    }
    let wd = weekday(today);
    // "end of (the) week / month"
    for i in 0..w.len().saturating_sub(2) {
        if w[i] == "end" && w[i + 1] == "of" {
            let rest: Vec<&str> = w[i + 2..].iter().map(String::as_str).filter(|x| *x != "the").collect();
            match rest.first().copied() {
                Some("week") => return Some((today + (4 - wd).rem_euclid(7)) * DAY),
                Some("month") => return Some((days_from_civil(y, m, days_in_month(y, m))) * DAY),
                Some("next") if rest.get(1) == Some(&"week") => return Some((today + (4 - wd).rem_euclid(7) + 7) * DAY),
                _ => {}
            }
        }
    }
    if has("next") && has("week") && !w.iter().any(|x| weekday_of(x).is_some()) {
        return Some((today + (7 - wd) + 4) * DAY); // Friday of next week
    }
    // a weekday, optionally "next": "by Friday", "next Tuesday"
    for i in 0..w.len() {
        if let Some(target) = weekday_of(&w[i]) {
            // "Friday" alone as a name of a day only counts after a cue, so "Friday's notes" is ignored
            let cue = i > 0 && matches!(w[i - 1].as_str(), "by" | "before" | "on" | "until" | "till" | "next" | "this" | "due" | "for" | "of");
            if !cue {
                continue;
            }
            let ahead = (target - wd).rem_euclid(7);
            let next = i > 0 && w[i - 1] == "next";
            let days = if next { (7 - wd) + target } else { ahead };
            return Some((today + days) * DAY);
        }
    }
    // a bare day of the month: "by the 21st"
    for i in 1..w.len() {
        if let Some(d) = ordinal(&w[i]) {
            let cue = matches!(w[i - 1].as_str(), "by" | "before" | "on" | "until" | "the") && (w[i - 1] != "the" || (i > 1 && matches!(w[i - 2].as_str(), "by" | "before" | "on" | "until")));
            if cue && w[i].chars().last().is_some_and(|c| c.is_alphabetic()) {
                let mut yy = y;
                let mut mm = m;
                let mut day = d.min(days_in_month(yy, mm));
                if days_from_civil(yy, mm, day) < today {
                    mm += 1;
                    if mm > 12 {
                        mm = 1;
                        yy += 1;
                    }
                    day = d.min(days_in_month(yy, mm));
                }
                return Some(days_from_civil(yy, mm, day) * DAY);
            }
        }
    }
    None
}

/// "Fri 21 Dec" for a due day.
pub fn show_day(at: i64) -> String {
    let day = at.div_euclid(DAY);
    let (_, m, d) = civil_from_days(day);
    let name = |s: &str| s[..1].to_uppercase() + &s[1..3];
    format!("{} {} {}", name(WEEKDAYS[weekday(day) as usize]), d, name(MONTHS[m as usize - 1]))
}

const NOT_NAMES: &[&str] = &["i", "me", "we", "you", "he", "she", "they", "it", "the", "a", "an", "this", "that", "team", "everyone", "someone", "nobody", "all", "legal", "finance", "marketing", "sales", "engineering", "owner", "action", "note", "todo", "task", "goal", "next", "update", "follow", "reminder"];

fn name_like(w: &str) -> bool {
    let mut cs = w.chars();
    cs.next().is_some_and(|c| c.is_uppercase()) && w.len() >= 2 && w.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-') && !NOT_NAMES.contains(&w.to_lowercase().as_str())
}

/// Who an action is for, when the words say so: "Priya to review the redline", "Dan will send ...",
/// "Send the brief (Dan)", "Owner: Priya", "@dan". "I will ..." means the person who recorded ("You").
pub fn owner_of(action: &str) -> String {
    let a = action.trim().trim_start_matches(|c: char| c == '-' || c == '*' || c == '[' || c == ']' || c == ' ').trim();
    let toks: Vec<&str> = a.split_whitespace().collect();
    if let Some(first) = toks.first() {
        let f = first.trim_end_matches(|c: char| c == ':' || c == ',');
        let second = toks.get(1).map(|s| s.to_lowercase());
        let verbish = matches!(second.as_deref(), Some("to") | Some("will") | Some("should") | Some("needs") | Some("must") | Some("can") | Some("is") | Some("agreed") | Some("owns") | Some("takes") | Some("to:"));
        if (first.ends_with(':') || verbish) && name_like(f) {
            return f.to_string();
        }
        if matches!(f.to_lowercase().as_str(), "i" | "i'll") && (f.eq_ignore_ascii_case("i'll") || matches!(second.as_deref(), Some("will") | Some("to") | Some("should") | Some("need") | Some("must") | Some("'ll") | Some("can") | Some("shall"))) {
            return "You".into();
        }
        // "I'm going to ...", "Let me ...", "Me to ...", "You to ...", "You will ..."
        let third = toks.get(2).map(|s| s.to_lowercase());
        let lf = f.to_lowercase();
        if (lf == "i'm" || lf == "im") && second.as_deref() == Some("going") && third.as_deref() == Some("to") {
            return "You".into();
        }
        if lf == "let" && second.as_deref() == Some("me") {
            return "You".into();
        }
        if matches!(lf.as_str(), "me" | "you") && matches!(second.as_deref(), Some("to") | Some("will") | Some("should") | Some("to:")) {
            return "You".into();
        }
    }
    let lower = a.to_lowercase();
    if let Some(i) = lower.find("owner:") {
        let n = a[i + 6..].split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphabetic());
        if name_like(n) {
            return n.to_string();
        }
    }
    if let Some(open) = a.rfind('(') {
        if let Some(close) = a[open..].find(')') {
            let n = a[open + 1..open + close].trim();
            if !n.contains(' ') && name_like(n) {
                return n.to_string();
            }
        }
    }
    for t in &toks {
        if let Some(n) = t.strip_prefix('@') {
            let n = n.trim_matches(|c: char| !c.is_alphabetic());
            if n.len() >= 2 {
                return n[..1].to_uppercase() + &n[1..];
            }
        }
    }
    String::new()
}

const ASK_CUES: &[&str] = &["can you", "could you", "would you", "please", "need you to", "i need", "we need", "i'd like", "i would like", "make sure", "i want", "have to", "needs to be", "by end of", "i expect", "expecting", "when can", "can we get"];

fn keywords(text: &str) -> Vec<String> {
    const STOP: &[&str] = &["the", "and", "for", "with", "that", "this", "from", "have", "will", "send", "need", "make", "sure", "about", "their", "there", "would", "could", "please", "should", "into", "after", "before", "week", "next", "them", "then", "what", "when"];
    let mut v: Vec<String> = words(text).into_iter().filter(|w| w.len() > 3 && !STOP.contains(&w.as_str())).collect();
    v.sort();
    v.dedup();
    v
}

/// Who asked for it: the speaker of the line that sounds like a request and shares the most words with the action
/// ("Priya, can you get me the redline before Friday?"). Empty when no line clearly asks. A request from the person
/// who recorded, with no name given, is "You".
pub fn asker_of(action: &str, owner: &str, transcript: &[TranscriptSegment]) -> String {
    let Some(s) = ask_line(action, transcript) else { return String::new() };
    match (&s.speaker_name, s.source) {
        (Some(n), _) if !n.trim().is_empty() && !n.eq_ignore_ascii_case(owner) => n.trim().to_string(),
        (None, Source::Mic) => "You".into(),
        _ => String::new(),
    }
}

/// The line of the transcript that sounds like a request and shares the most words with the action.
fn ask_line<'a>(action: &str, transcript: &'a [TranscriptSegment]) -> Option<&'a TranscriptSegment> {
    let kw = keywords(action);
    if kw.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &TranscriptSegment)> = None;
    for s in transcript {
        let lower = s.text.to_lowercase();
        if !ASK_CUES.iter().any(|c| lower.contains(c)) {
            continue;
        }
        let theirs = keywords(&s.text);
        let shared = kw.iter().filter(|k| theirs.contains(k)).count();
        let need = if kw.len() <= 2 { 1 } else { 2 };
        if shared >= need && best.map_or(true, |b| shared > b.0) {
            best = Some((shared, s));
        }
    }
    best.map(|b| b.1)
}

/// Direct requests to "you": "can you ...", "could you ...", "would you ...", "need you to ...".
const DIRECT_CUES: &[&str] = &["can you", "could you", "would you", "need you to", "want you to", "please can you"];

/// Who a request was put to, when the action has no owner of its own: "Priya, can you send the redline?" is for
/// Priya; the same words from the other side of the call with nobody named ("Can you send the redline?") are for the
/// person who recorded ("You"). Empty when no line clearly asks, the request was the recorder's own, or it was put
/// to everyone ("can we get ...") rather than to one person.
fn addressee_of(action: &str, transcript: &[TranscriptSegment]) -> String {
    let Some(s) = ask_line(action, transcript) else { return String::new() };
    let lower = s.text.to_lowercase();
    let Some(cue) = DIRECT_CUES.iter().filter_map(|c| lower.find(c).map(|i| (i, *c))).min() else { return String::new() };
    // A name right before the cue: "Priya, can you ..." / "Hey Priya can you ...".
    let before: Vec<&str> = s.text[..cue.0].split_whitespace().collect();
    if let Some(last) = before.last() {
        let n = last.trim_matches(|c: char| !c.is_alphabetic() && c != '\'' && c != '-');
        if name_like(n) {
            return n.to_string();
        }
    }
    // Nobody named: it is for the recorder if it came from someone else, and never if the recorder said it.
    let from_other = s.source == Source::System || s.speaker_name.as_deref().is_some_and(|n| !n.trim().is_empty());
    if from_other && before.iter().all(|w| !name_like(w.trim_matches(|c: char| !c.is_alphabetic()))) {
        return "You".into();
    }
    String::new()
}

/// Everything found about one action.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub owner: String,
    pub asker: String,
    pub due_at: Option<i64>,
}

/// Work out owner, asker and due date for one action item of a meeting held at `meeting_at`.
pub fn details(action: &str, meeting_at: i64, transcript: &[TranscriptSegment]) -> Details {
    let mut owner = owner_of(action);
    if owner.is_empty() {
        owner = addressee_of(action, transcript);
    }
    let asker = asker_of(action, &owner, transcript);
    let mut due_at = parse_due(action, meeting_at);
    if due_at.is_none() {
        // the request line often carries the date: "can you send it by Friday"
        let kw = keywords(action);
        due_at = transcript
            .iter()
            .filter(|s| ASK_CUES.iter().any(|c| s.text.to_lowercase().contains(c)) && kw.iter().filter(|k| keywords(&s.text).contains(k)).count() >= if kw.len() <= 2 { 1 } else { 2 })
            .find_map(|s| parse_due(&s.text, meeting_at));
    }
    Details { owner, asker, due_at }
}

/// One open or finished item as the status line needs it.
#[derive(Debug, Clone)]
pub struct Item {
    pub text: String,
    pub done: bool,
    pub owner: String,
    pub due_at: Option<i64>,
    pub closed_hint: bool,
}

const BLOCK_CUES: &[&str] = &["waiting on", "waiting for", "blocked", "blocker", "depends on", "pending", "held up", "stuck", "until we hear"];

/// A sentence of `text` that says something is blocked, with the cue kept so the reader sees why.
fn blocked_sentence(text: &str) -> Option<String> {
    for sent in text.split(|c| matches!(c, '.' | '!' | '?' | '\n')) {
        let l = sent.to_lowercase();
        if BLOCK_CUES.iter().any(|c| l.contains(c)) {
            let s = sent.trim();
            if !s.is_empty() {
                return Some(s.chars().take(140).collect());
            }
        }
    }
    None
}

/// The fixed-shape status of a track. Every line is grounded in an action item or an excerpt; a line with nothing
/// behind it says "-" rather than inventing something.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub done: Vec<String>,
    pub in_progress: Vec<String>,
    pub blocked_on: Vec<String>,
    pub next_step: String,
    pub changed: String,
}

impl Status {
    pub fn to_text(&self) -> String {
        let list = |v: &[String]| if v.is_empty() { "-".to_string() } else { v.join("; ") };
        format!(
            "Done: {}\nIn progress: {}\nBlocked on: {}\nNext step: {}\nChanged: {}",
            list(&self.done),
            list(&self.in_progress),
            list(&self.blocked_on),
            if self.next_step.is_empty() { "-" } else { &self.next_step },
            if self.changed.is_empty() { "-" } else { &self.changed },
        )
    }
}

fn label(i: &Item) -> String {
    let mut s = i.text.trim().trim_end_matches('.').to_string();
    if !i.owner.is_empty() {
        s += &format!(" ({})", i.owner);
    }
    if let Some(d) = i.due_at {
        s += &format!(" due {}", show_day(d));
    }
    s
}

/// Build the status of a track from its action items and its excerpts (newest first, with the meeting title).
/// `changed` is what the newest meeting added: new items and items it seems to close.
pub fn status(items: &[Item], excerpts: &[(String, String)], new_items: usize, newest_title: &str) -> Status {
    let open: Vec<&Item> = items.iter().filter(|i| !i.done).collect();
    let mut st = Status { done: items.iter().filter(|i| i.done).take(3).map(label).collect(), ..Default::default() };
    for i in &open {
        match blocked_sentence(&i.text) {
            Some(_) => st.blocked_on.push(label(i)),
            None => st.in_progress.push(label(i)),
        }
    }
    if st.blocked_on.is_empty() {
        if let Some((title, ex)) = excerpts.first() {
            if let Some(s) = blocked_sentence(ex) {
                st.blocked_on.push(format!("{} ({})", s, title));
            }
        }
    }
    st.in_progress.truncate(4);
    st.blocked_on.truncate(3);
    // the next step: the open item with the earliest date, else the first open one
    let next = open.iter().filter(|i| i.due_at.is_some()).min_by_key(|i| i.due_at).or_else(|| open.first());
    if let Some(n) = next {
        st.next_step = label(n);
    }
    let closing = open.iter().filter(|i| i.closed_hint).count();
    let mut ch = vec![];
    if !newest_title.is_empty() {
        ch.push(format!("discussed in {}", newest_title));
    }
    if new_items > 0 {
        ch.push(format!("{} new action item{}", new_items, if new_items == 1 { "" } else { "s" }));
    }
    if closing > 0 {
        ch.push(format!("{} may be done", closing));
    }
    st.changed = ch.join(", ");
    st
}
