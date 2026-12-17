//! Chat with Meetesh: ask a question in your own words and get an answer written from your meetings.
//!
//! The words that matter in the question are looked up in the search index (every earlier meeting, and
//! the one being recorded now), the best places are shown to the model as numbered excerpts, and the
//! model is told to answer only from them, to cite them like [2], and to say so when they do not
//! contain the answer. This is keyword search, not meaning: a question that uses other words than the
//! meeting did can find nothing, and then the answer says so.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::assist::memory::STOPWORDS;
use crate::assist::prompt::{strip_thinking, truncate_chars};
use crate::assist::summary::SummaryRun;
use crate::assist::{Assistant, ChatMessage, ChatRole, ENGLISH_NOTE};
use crate::db::{HIT_END, HIT_START};
use crate::{Db, Error, Result};

/// How many places are shown to the model.
pub const MAX_SOURCES: usize = 6;
/// How many earlier messages of the conversation are shown to the model.
pub const HISTORY_TURNS: usize = 6;
const EXCERPT_CHARS: usize = 420;
const LIVE_TAIL_CHARS: usize = 1_500;
const ANSWER_TOKENS: usize = 400;

/// Words in questions that say nothing about the subject.
const QUESTION_WORDS: &[&str] = &[
    "what", "whats", "who", "whom", "when", "where", "why", "how", "which", "did", "does", "has", "had", "are", "is", "the", "and",
    "for", "was", "were", "can", "you", "tell", "show", "find", "give", "summarize", "summarise", "summary", "remind", "discussed",
    "talked", "said", "say", "mention", "mentioned", "decide", "decided", "about", "meeting", "meetings", "last", "week", "yesterday",
    "ago", "all", "any", "our", "his", "her", "them", "from", "with", "that", "this", "have", "been", "got", "get", "let", "know",
    "anything", "everything", "again", "far", "any", "please", "me", "my", "we", "i", "to", "of", "in", "on", "it", "a", "an",
];

/// A place the answer was based on, shown as a chip under it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatSource {
    /// `None` for the meeting being recorded right now (not yet saved as a finished meeting).
    pub meeting_id: Option<i64>,
    pub title: String,
    /// "Mon 16 Nov", or "now" for the live meeting.
    pub day: String,
    pub excerpt: String,
    /// When in the meeting it was said, if it is a transcript line.
    pub start_ms: Option<i64>,
    /// True when the model's answer cites this place as [n].
    #[serde(default)]
    pub cited: bool,
}

/// What is being recorded right now, so a question can be about "this meeting".
pub struct LiveContext<'a> {
    pub meeting_id: i64,
    pub title: &'a str,
    /// The most recent transcript, as plain text lines.
    pub tail: &'a str,
}

/// The words of a question that are worth looking up: not question words or common words, in order, no repeats.
pub fn question_terms(question: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    question
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\''))
        .filter(|w| w.chars().count() >= 3 || w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_lowercase)
        .filter(|w| !QUESTION_WORDS.contains(&w.as_str()) && !STOPWORDS.contains(&w.as_str()))
        .filter(|w| seen.insert(w.clone()))
        .collect()
}

fn plain(snippet: &str) -> String {
    snippet.chars().filter(|&c| c != HIT_START && c != HIT_END).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The places to answer from: the live meeting's latest lines first (when there is one and the question
/// is about it or finds nothing else), then the best matches in all meetings.
pub fn gather_sources(db: &Db, question: &str, live: Option<&LiveContext>) -> Result<Vec<ChatSource>> {
    let terms = question_terms(question);
    let q = question.to_lowercase();
    let about_now = live.is_some() && ["this meeting", "right now", "just now", "so far", "just said", "currently", "live"].iter().any(|p| q.contains(p));
    let mut out: Vec<ChatSource> = Vec::new();
    if let Some(l) = live {
        let tail = l.tail.trim();
        if !tail.is_empty() && about_now {
            let mut from = tail.len().saturating_sub(LIVE_TAIL_CHARS);
            while !tail.is_char_boundary(from) {
                from += 1;
            }
            let tail = &tail[from..];
            out.push(ChatSource { meeting_id: None, title: l.title.to_string(), day: "now".into(), excerpt: tail.to_string(), start_ms: None, cited: false });
        }
    }
    for r in db.search_terms(&terms, MAX_SOURCES)? {
        let live_id = live.map(|l| l.meeting_id);
        let day = db.day_label(r.created_at)?;
        for m in r.matches.iter().take(2) {
            if out.len() >= MAX_SOURCES {
                break;
            }
            let is_live = live_id == Some(r.meeting_id);
            out.push(ChatSource {
                meeting_id: Some(r.meeting_id),
                title: r.title.clone(),
                day: if is_live { "now".into() } else { day.clone() },
                excerpt: truncate_chars(&plain(&m.snippet), EXCERPT_CHARS).to_string(),
                start_ms: m.start_ms,
                cited: false,
            });
        }
    }
    Ok(out)
}

const INSTRUCTIONS: &str = "You are Meetesh, the person's private meeting assistant. Answer their question using ONLY the numbered \
excerpts from their meetings below. Cite the excerpts you used like [1] or [2][3]. Be brief and concrete: a few sentences, \
names and dates when the excerpts have them. If the excerpts do not contain the answer, say you could not find it in their \
meetings and suggest what to search for; never guess or use outside knowledge about their meetings.";

/// What the answer should look like. Chosen by the person next to the question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatFormat {
    #[default]
    Answer,
    Bullets,
    Table,
    Email,
    Status,
    Summary,
}

impl ChatFormat {
    /// "answer", "bullets", "table", "email", "status", "summary"; anything else is a plain answer.
    pub fn parse(s: &str) -> Self {
        match s {
            "bullets" => Self::Bullets,
            "table" => Self::Table,
            "email" => Self::Email,
            "status" => Self::Status,
            "summary" => Self::Summary,
            _ => Self::Answer,
        }
    }

    /// The extra instruction for the model (empty for a plain answer).
    fn instruction(self) -> &'static str {
        match self {
            Self::Answer => "",
            Self::Bullets => "Write the answer as a short bulleted list, one \"- \" line per point.",
            Self::Table => "Write the answer as a Markdown table (a header row, a |---| row, then one row per item) with columns that fit the question, for example Who, What, When. Nothing outside the table except one line of introduction.",
            Self::Email => "Write the answer as a short email the person can send: a \"Subject:\" line, a greeting, a few short paragraphs or bullets, a sign-off. Use only facts from the excerpts; leave out anything you do not know rather than inventing it.",
            Self::Status => "Write the answer as a status report with these headings, each followed by \"- \" lines (write \"- nothing\" when there is nothing): \"## Done\", \"## In progress\", \"## Blocked\", \"## Next\".",
            Self::Summary => "Write the answer as a summary: one sentence of overview, then \"## Decisions\" and \"## Action items\" with \"- \" lines (leave out a heading that has nothing).",
        }
    }
}

/// The conversation so far (`history`: (role, text) oldest first, `user` / `assistant`) plus the question and its sources.
pub fn chat_messages(question: &str, history: &[(String, String)], sources: &[ChatSource]) -> Vec<ChatMessage> {
    chat_messages_as(question, history, sources, ChatFormat::Answer)
}

/// The same, with the answer written in the chosen `format`.
pub fn chat_messages_as(question: &str, history: &[(String, String)], sources: &[ChatSource], format: ChatFormat) -> Vec<ChatMessage> {
    chat_messages_for(question, history, sources, format, "")
}

/// The same, telling the model who is asking (`who`, one line from the profile; empty for nothing), so "what did I agree to?" can be read.
pub fn chat_messages_for(question: &str, history: &[(String, String)], sources: &[ChatSource], format: ChatFormat, who: &str) -> Vec<ChatMessage> {
    let mut system = match format.instruction() {
        "" => format!("{INSTRUCTIONS} {ENGLISH_NOTE}"),
        extra => format!("{INSTRUCTIONS} {ENGLISH_NOTE} {extra}"),
    };
    if !who.trim().is_empty() {
        system.push(' ');
        system.push_str(who.trim());
    }
    let mut msgs = vec![ChatMessage::new(ChatRole::System, system)];
    for (role, text) in history.iter().rev().take(HISTORY_TURNS).rev() {
        let role = if role == "assistant" { ChatRole::Assistant } else { ChatRole::User };
        msgs.push(ChatMessage::new(role, truncate_chars(text, 700)));
    }
    let mut user = String::new();
    if sources.is_empty() {
        user.push_str("Excerpts: (none found)\n");
    } else {
        user.push_str("Excerpts from the person's meetings:\n");
        for (i, s) in sources.iter().enumerate() {
            let at = match s.start_ms {
                Some(ms) => format!(", at {}:{:02}", ms / 60_000, ms / 1000 % 60),
                None => String::new(),
            };
            user.push_str(&format!("[{}] {} ({}{}): {}\n", i + 1, s.title, s.day, at, s.excerpt));
        }
    }
    user.push_str(&format!("\nQuestion: {}", question.trim()));
    msgs.push(ChatMessage::new(ChatRole::User, user));
    msgs
}

/// Mark the sources the answer cites as [n]; if it cites none, none are marked (the person still sees all of them).
pub fn mark_cited(answer: &str, sources: &mut [ChatSource]) {
    let mut i = 0;
    let b = answer.as_bytes();
    while i < b.len() {
        if b[i] == b'[' {
            let rest = &answer[i + 1..];
            if let Some(end) = rest.find(']') {
                if let Ok(n) = rest[..end].trim().parse::<usize>() {
                    if n >= 1 && n <= sources.len() {
                        sources[n - 1].cited = true;
                    }
                }
            }
        }
        i += 1;
    }
}

/// Ask the model. `on_piece` gets the text as it grows (return `false` to stop); `on_restart` is called when
/// the request had to start over because a more important job wanted the processor, so the window can clear what it showed.
pub fn answer(
    a: &dyn Assistant,
    run: &SummaryRun,
    messages: &[ChatMessage],
    on_piece: &mut dyn FnMut(&str) -> bool,
    on_restart: &mut dyn FnMut(),
) -> Result<String> {
    loop {
        if let Some(g) = &run.gate {
            if !g.wait_for_turn(run.cpu_bound, &run.cancel, |r| {
                if let Some(f) = &run.on_pause {
                    f(r)
                }
            }) {
                return Err(Error::Cancelled);
            }
        }
        let c = a.complete(messages, &run.opts(ANSWER_TOKENS), on_piece)?;
        if c.stats.preempted {
            on_restart();
            continue;
        }
        if c.stats.cancelled {
            return Err(Error::Cancelled);
        }
        return Ok(strip_thinking(&c.text).trim().to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::TranscriptSegment;
    use crate::assist::{Completion, GenOptions, GenStats};

    fn seg(ms: i64, text: &str) -> TranscriptSegment {
        TranscriptSegment::new(ms, ms + 1000, text)
    }

    #[test]
    fn a_question_is_reduced_to_the_words_that_name_the_subject() {
        assert_eq!(question_terms("What did we decide about the Acme contract last week?"), vec!["acme", "contract"]);
        assert_eq!(question_terms("When is the Q3 launch date?"), vec!["q3", "launch", "date"]);
        assert!(question_terms("what was said?").is_empty());
    }

    #[test]
    fn sources_come_from_every_meeting_and_the_one_being_recorded() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("Acme call")).unwrap();
        let b = db.create_meeting(Some("Launch sync")).unwrap();
        db.replace_transcript(a.id, "m", &[seg(65_000, "Acme wants the liability cap at two million.")]).unwrap();
        db.replace_transcript(b.id, "m", &[seg(0, "The launch is on the fourth of April.")]).unwrap();

        let s = gather_sources(&db, "What did Acme say about the liability cap?", None).unwrap();
        assert_eq!(s.len(), 1, "{s:?}");
        assert_eq!(s[0].title, "Acme call");
        assert_eq!(s[0].meeting_id, Some(a.id));
        assert_eq!(s[0].start_ms, Some(65_000));
        assert!(s[0].excerpt.contains("liability cap") && !s[0].excerpt.contains(HIT_START), "{}", s[0].excerpt);

        // a name the speech model wrote differently ("Shu" for "Xiu") must not hide the rest of the question
        let c = db.create_meeting(Some("Observability sync")).unwrap();
        db.replace_transcript(c.id, "m", &[seg(5_000, "Shu asked whether the New Relic dashboard shows the error rate.")]).unwrap();
        let s = gather_sources(&db, "Can you tell me what Xiu asked about New Relic dashboard?", None).unwrap();
        assert!(s.iter().any(|x| x.meeting_id == Some(c.id) && x.excerpt.contains("New Relic")), "{s:?}");

        // no match -> nothing, and the prompt says so
        assert!(gather_sources(&db, "Tell me about the zeppelin budget", None).unwrap().is_empty());
        let m = chat_messages("zeppelin?", &[], &[]);
        assert!(m.last().unwrap().content.contains("(none found)"));

        // a question about the live meeting includes its latest lines even before it is saved
        let live = LiveContext { meeting_id: 999, title: "Standup", tail: "Maria: the deploy slipped to Thursday." };
        let s = gather_sources(&db, "What was just said in this meeting?", Some(&live)).unwrap();
        assert_eq!(s[0].meeting_id, None);
        assert_eq!(s[0].day, "now");
        assert!(s[0].excerpt.contains("deploy slipped"));
    }

    #[test]
    fn the_chosen_format_is_part_of_the_instructions_and_a_plain_answer_is_unchanged() {
        let plain = chat_messages("cap?", &[], &[]);
        assert_eq!(plain[0].content, chat_messages_as("cap?", &[], &[], ChatFormat::Answer)[0].content);
        let table = chat_messages_as("who owes what?", &[], &[], ChatFormat::parse("table"));
        assert!(table[0].content.starts_with(&plain[0].content) && table[0].content.contains("Markdown table"));
        assert!(chat_messages_as("x", &[], &[], ChatFormat::parse("email"))[0].content.contains("Subject:"));
        assert_eq!(ChatFormat::parse("nonsense"), ChatFormat::Answer);
    }

    #[test]
    fn the_profile_line_tells_the_model_who_is_asking() {
        let m = chat_messages_for("what did I agree to?", &[], &[], ChatFormat::Answer, "The person asking is Priya Nair, founder.");
        assert!(m[0].content.ends_with("The person asking is Priya Nair, founder."), "{}", m[0].content);
        assert_eq!(chat_messages_for("x", &[], &[], ChatFormat::Answer, "  ")[0].content, chat_messages("x", &[], &[])[0].content);
    }

    #[test]
    fn the_prompt_numbers_the_sources_and_the_citations_are_read_back() {
        let mut s = vec![
            ChatSource { meeting_id: Some(1), title: "Acme call".into(), day: "Mon 14 Dec".into(), excerpt: "cap at two million".into(), start_ms: Some(65_000), cited: false },
            ChatSource { meeting_id: Some(2), title: "Launch sync".into(), day: "Tue 15 Dec".into(), excerpt: "fourth of April".into(), start_ms: None, cited: false },
        ];
        let hist = vec![("user".to_string(), "hi".to_string()), ("assistant".to_string(), "hello".to_string())];
        let m = chat_messages("cap?", &hist, &s);
        assert_eq!(m.len(), 4);
        let last = &m[3].content;
        assert!(last.contains("[1] Acme call (Mon 14 Dec, at 1:05): cap at two million"), "{last}");
        assert!(last.contains("[2] Launch sync (Tue 15 Dec): fourth of April") && last.ends_with("Question: cap?"));
        mark_cited("Acme wants two million [1]. Also [7] and [x].", &mut s);
        assert!(s[0].cited && !s[1].cited);
    }

    struct Say(&'static str);
    impl Assistant for Say {
        fn model_id(&self) -> &str {
            "fake"
        }
        fn complete(&self, _m: &[ChatMessage], _o: &GenOptions, on: &mut dyn FnMut(&str) -> bool) -> Result<Completion> {
            on(self.0);
            Ok(Completion { text: self.0.to_string(), stats: GenStats::default() })
        }
    }

    #[test]
    fn the_answer_streams_and_the_conversation_is_saved_with_its_sources() {
        let db = Db::open_in_memory().unwrap();
        let run = SummaryRun::plain(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let mut seen = String::new();
        let text = answer(&Say("<|channel>thought\nhm<channel|>Two million [1]."), &run, &chat_messages("cap?", &[], &[]), &mut |p| { seen.push_str(p); true }, &mut || {}).unwrap();
        assert_eq!(text, "Two million [1].");
        assert!(!seen.is_empty());

        let src = vec![ChatSource { meeting_id: Some(1), title: "Acme call".into(), day: "Mon 14 Dec".into(), excerpt: "x".into(), start_ms: None, cited: true }];
        db.add_chat_message("user", "cap?", &[]).unwrap();
        let id = db.add_chat_message("assistant", &text, &src).unwrap();
        let h = db.chat_history(10).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[1].sources, src, "chips survive a restart");
        db.delete_chat_message(id).unwrap();
        assert_eq!(db.chat_history(10).unwrap().len(), 1);
        db.clear_chat().unwrap();
        assert!(db.chat_history(10).unwrap().is_empty());
    }
}
