//! A clearer title for a track of work, written by the notes model from what the track is about. The words the app picks
//! by counting ("Acme Contract Renewal") are short and say little; a title of a few more words says what the track is.

use crate::assist::prompt::{strip_thinking, truncate_chars};
use crate::assist::summary::{ask, SummaryRun};
use crate::assist::{Assistant, ChatMessage, ChatRole, ENGLISH_NOTE};
use crate::Result;

const MAX_TITLE_CHARS: usize = 60;
const MAX_WORDS: usize = 9;
const INPUT_CHARS: usize = 2_400;

const INSTRUCTIONS: &str = "You name threads of work that come back across meetings. From what is said about it, reply with a title \
of four to eight words that says what the work is and what is going on, like \"Acme contract renewal: liability cap and signing date\" or \
\"Spring launch: pricing page and 4 April date\". Use the names, products and dates that appear in the text. Reply with the title only: \
no quotes, no full stop, no markdown.";

/// What the model is shown about a track.
pub struct TrackInput<'a> {
    pub current_name: &'a str,
    pub description: &'a str,
    /// The running summary lines.
    pub summary: &'a str,
    /// Short excerpts from the meetings, newest first.
    pub excerpts: &'a [String],
    /// Open action items.
    pub actions: &'a [String],
}

pub fn title_messages(t: &TrackInput) -> Vec<ChatMessage> {
    let mut body = format!("Current short name: {}\n", t.current_name);
    if !t.description.trim().is_empty() {
        body.push_str(&format!("What it is about, in the person's words: {}\n", t.description.trim()));
    }
    if !t.summary.trim().is_empty() {
        body.push_str(&format!("\nWhere it stands:\n{}\n", t.summary.trim()));
    }
    if !t.actions.is_empty() {
        body.push_str("\nOpen actions:\n");
        for a in t.actions.iter().take(5) {
            body.push_str(&format!("- {a}\n"));
        }
    }
    if !t.excerpts.is_empty() {
        body.push_str("\nFrom the meetings:\n");
        for e in t.excerpts.iter().take(4) {
            body.push_str(&format!("- {}\n", truncate_chars(e.trim(), 400)));
        }
    }
    vec![ChatMessage::new(ChatRole::System, format!("{INSTRUCTIONS} {ENGLISH_NOTE}")), ChatMessage::new(ChatRole::User, format!("{}\n\nTitle:", truncate_chars(&body, INPUT_CHARS)))]
}

/// The reply made into a title, or `None` if it is unusable (empty, a sentence, too long).
pub fn clean_track_title(raw: &str) -> Option<String> {
    let text = strip_thinking(raw);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut t = first.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '*' | '#' | '_' | '\u{201C}' | '\u{201D}')).trim();
    for prefix in ["Title:", "title:", "TITLE:"] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '*' | '\u{201C}' | '\u{201D}') || c.is_whitespace());
        }
    }
    let t = t.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | '!' | '-')).trim();
    if t.is_empty() || t.split_whitespace().count() > MAX_WORDS || t.chars().count() > MAX_TITLE_CHARS {
        return None;
    }
    let first_word = t.split_whitespace().next()?;
    if first_word.chars().any(|c| c.is_uppercase()) {
        return Some(t.to_string());
    }
    let mut chars = t.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().collect::<String>() + chars.as_str())
}

/// Ask the model for a title. `Ok(None)` if it answered with something unusable. Runs under the same background rules as the notes.
pub fn generate_track_title(a: &dyn Assistant, t: &TrackInput, run: &SummaryRun) -> Result<Option<String>> {
    Ok(clean_track_title(&ask(a, run, &title_messages(t), 36)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::{Completion, GenOptions, GenStats};

    struct Say(&'static str);
    impl Assistant for Say {
        fn model_id(&self) -> &str {
            "fake"
        }
        fn complete(&self, _m: &[ChatMessage], _o: &GenOptions, _p: &mut dyn FnMut(&str) -> bool) -> Result<Completion> {
            Ok(Completion { text: self.0.to_string(), stats: GenStats::default() })
        }
    }

    fn input<'a>(ex: &'a [String], ac: &'a [String]) -> TrackInput<'a> {
        TrackInput { current_name: "Contract Renewal Vendor", description: "the Acme renewal", summary: "- liability cap agreed", excerpts: ex, actions: ac }
    }

    #[test]
    fn cleans_decorations_and_refuses_sentences() {
        assert_eq!(clean_track_title("Acme contract renewal: liability cap and signing date").as_deref(), Some("Acme contract renewal: liability cap and signing date"));
        assert_eq!(clean_track_title("  \"Spring launch: pricing page.\"  ").as_deref(), Some("Spring launch: pricing page"));
        assert_eq!(clean_track_title("**Title:** hiring a platform engineer").as_deref(), Some("Hiring a platform engineer"));
        assert_eq!(clean_track_title("<|channel>thought\nhmm<channel|>Q4 budget").as_deref(), Some("Q4 budget"));
        assert!(clean_track_title("").is_none());
        assert!(clean_track_title("This is a long sentence that explains in detail what the track is all about, really").is_none());
        assert!(clean_track_title(&"w".repeat(61)).is_none());
    }

    #[test]
    fn the_prompt_carries_what_the_track_is_about_and_is_bounded() {
        let ex = vec!["We got the redline back from Acme's counsel.".to_string(), "x ".repeat(5000)];
        let ac = vec!["Priya to review the cap".to_string()];
        let m = title_messages(&input(&ex, &ac));
        let user = &m[1].content;
        assert!(user.contains("the Acme renewal") && user.contains("liability cap agreed") && user.contains("Priya to review the cap") && user.contains("redline"));
        assert!(user.chars().count() < INPUT_CHARS + 20, "bounded: {}", user.chars().count());
        assert!(user.ends_with("Title:"));
    }

    #[test]
    fn a_usable_reply_becomes_the_title_and_an_unusable_one_is_none() {
        let run = SummaryRun::plain(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let ex = vec![];
        let ac = vec![];
        assert_eq!(generate_track_title(&Say("Acme renewal: cap and signing date"), &input(&ex, &ac), &run).unwrap().as_deref(), Some("Acme renewal: cap and signing date"));
        assert_eq!(generate_track_title(&Say("I think this track is probably about the Acme contract renewal process overall"), &input(&ex, &ac), &run).unwrap(), None);
    }
}
