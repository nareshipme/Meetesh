//! English translation of transcript lines (Hindi, Telugu, Chinese, French, or a mix) by the on-device
//! model, on request. The original transcript is never changed: translations are kept beside it.
//!
//! Lines go to the model in small numbered batches ("1. ..."), and the numbered reply is matched back
//! to the lines, so a missing or garbled line only leaves that line untranslated.

use crate::assist::prompt::strip_thinking;
use crate::assist::summary::{ask, SummaryRun};
use crate::assist::{Assistant, ChatMessage, ChatRole};
use crate::Result;

/// Lines per request and the most characters per request (a small model translates short batches better).
const MAX_LINES: usize = 8;
const MAX_CHARS: usize = 1_200;

const INSTRUCTIONS: &str = "You translate lines of a meeting transcript into English. The speakers may use Hindi, Telugu, English, \
or a mix within one line (Hindi or Telugu words written in their own script, or English words inside them). Translate every line \
into natural English that keeps the meaning, names of people, products and places, numbers and dates. A line that is already in \
English is copied unchanged. Do not add anything, do not explain, and do not merge or skip lines. Reply with exactly one line \
per input line, numbered the same way (\"1. ...\").";

/// Whether a line is already English: only ASCII letters, digits and punctuation. (Hindi or Telugu written in Latin
/// letters is not caught by this and is sent to the model, which copies English lines unchanged.)
pub fn looks_english(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.is_ascii()
}

/// The model's request for these lines (numbered from 1).
pub fn messages(lines: &[&str]) -> Vec<ChatMessage> {
    let numbered: Vec<String> = lines.iter().enumerate().map(|(i, l)| format!("{}. {}", i + 1, l.trim().replace('\n', " "))).collect();
    vec![ChatMessage::new(ChatRole::System, INSTRUCTIONS), ChatMessage::new(ChatRole::User, format!("Transcript lines:\n{}\n\nEnglish:", numbered.join("\n")))]
}

/// Match the numbered reply to `count` lines: `result[i]` is the translation of line i+1, or `None` when the reply
/// has no usable line for it.
pub fn parse_reply(raw: &str, count: usize) -> Vec<Option<String>> {
    let text = strip_thinking(raw);
    let mut out: Vec<Option<String>> = vec![None; count];
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
        let numbered = digits > 0 && digits <= 3 && line[digits..].starts_with(['.', ')', ':']);
        if numbered {
            let n: usize = line[..digits].parse().unwrap_or(0);
            let rest = line[digits + 1..].trim();
            if n >= 1 && n <= count && out[n - 1].is_none() {
                current = Some(n - 1);
                out[n - 1] = Some(rest.to_string()).filter(|r| !r.is_empty());
            }
            continue; // a numbered line that cannot be used (out of range, repeated) is dropped, not glued on
        }
        // A continuation of the previous line (the model wrapped it).
        if let Some(i) = current {
            let prev = out[i].take().unwrap_or_default();
            out[i] = Some(if prev.is_empty() { line.to_string() } else { format!("{prev} {line}") });
        }
    }
    out
}

/// Split lines (id, text) into batches for the model.
pub fn batches(lines: &[(i64, String)]) -> Vec<Vec<(i64, String)>> {
    let mut out: Vec<Vec<(i64, String)>> = Vec::new();
    let (mut cur, mut chars) = (Vec::new(), 0usize);
    for (id, text) in lines {
        let n = text.chars().count();
        if !cur.is_empty() && (cur.len() >= MAX_LINES || chars + n > MAX_CHARS) {
            out.push(std::mem::take(&mut cur));
            chars = 0;
        }
        cur.push((*id, text.clone()));
        chars += n;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Translate one batch: `(line id, translation)` for each line the model answered.
pub fn translate_batch(a: &dyn Assistant, run: &SummaryRun, batch: &[(i64, String)]) -> Result<Vec<(i64, String)>> {
    let texts: Vec<&str> = batch.iter().map(|(_, t)| t.as_str()).collect();
    let max_tokens = (batch.iter().map(|(_, t)| t.chars().count()).sum::<usize>() / 2).clamp(64, 700);
    let reply = ask(a, run, &messages(&texts), max_tokens)?;
    Ok(parse_reply(&reply, batch.len()).into_iter().zip(batch).filter_map(|(t, (id, _))| t.map(|t| (*id, t))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assist::{Completion, GenOptions, GenStats};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    struct Say(&'static str);
    impl Assistant for Say {
        fn model_id(&self) -> &str {
            "fake"
        }
        fn complete(&self, _m: &[ChatMessage], _o: &GenOptions, _p: &mut dyn FnMut(&str) -> bool) -> Result<Completion> {
            Ok(Completion { text: self.0.to_string(), stats: GenStats::default() })
        }
    }

    #[test]
    fn english_lines_are_recognised_but_other_scripts_are_not() {
        assert!(looks_english("Let's ship it on Friday."));
        assert!(!looks_english("शुक्रवार को लॉन्च करेंगे"));
        assert!(!looks_english("మనం శుక్రవారం launch చేద్దాం"));
        assert!(!looks_english("  "));
    }

    #[test]
    fn the_request_numbers_the_lines() {
        let m = messages(&["नमस्ते", "ठीक है\nसमझ गया"]);
        assert!(m[1].content.contains("1. नमस्ते\n2. ठीक है समझ गया"), "{}", m[1].content);
        assert!(m[0].content.contains("English"));
    }

    #[test]
    fn the_numbered_reply_is_matched_back() {
        let r = parse_reply("1. Hello everyone\n2) We launch on Friday\n3: Okay", 3);
        assert_eq!(r, vec![Some("Hello everyone".into()), Some("We launch on Friday".into()), Some("Okay".into())]);
    }

    #[test]
    fn a_missing_line_stays_untranslated_and_a_wrapped_line_joins() {
        let r = parse_reply("<|channel>thought\nhmm<channel|>1. Hello everyone\nand welcome\n3. Okay", 3);
        assert_eq!(r, vec![Some("Hello everyone and welcome".into()), None, Some("Okay".into())]);
        // Numbers out of range, repeated numbers and empty text are not used.
        let r = parse_reply("1. one\n1. again\n7. far\n2.", 2);
        assert_eq!(r[0].as_deref(), Some("one"), "a repeated number is ignored");
        assert_eq!(r[1], None);
    }

    #[test]
    fn batches_are_small() {
        let lines: Vec<(i64, String)> = (0..20).map(|i| (i, "x".repeat(50))).collect();
        let b = batches(&lines);
        assert!(b.iter().all(|x| x.len() <= MAX_LINES));
        assert_eq!(b.iter().map(Vec::len).sum::<usize>(), 20);
        let long = vec![(1, "y".repeat(900)), (2, "z".repeat(900))];
        assert_eq!(batches(&long).len(), 2, "two long lines do not share a request");
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn translate_batch_returns_ids_with_translations() {
        let run = SummaryRun::plain(Arc::new(AtomicBool::new(false)));
        let got = translate_batch(&Say("1. Hello\n2. Friday"), &run, &[(10, "नमस्ते".into()), (11, "शुक्रवार".into())]).unwrap();
        assert_eq!(got, vec![(10, "Hello".to_string()), (11, "Friday".to_string())]);
    }
}
