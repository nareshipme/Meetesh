//! Does telling the notes model who "You" is (the person's profile) help, and does it hurt? Opt-in:
//!
//!   MEETESH_TEST_ASSIST_MODEL=/path/to/gemma-4-E2B-it-Q4_K_M.gguf \
//!     cargo test -p meetesh-core --features llm --test profile_notes --release -- --nocapture --test-threads=1
//!
//! Four short hand-written meetings (two about the person's work, two not), each with one thing "You" agree to do.
//! Each is summarised three ways: no profile, name only, name plus role and work. Measured per way:
//!
//! - **named**: the action items name the person (Priya) for what You took on, instead of "you" / nobody.
//! - **leak**: the notes of the two UNRELATED meetings mention the person's work words (fintech, pricing, bank,
//!   product lead) that the meeting never said. This is the harm to watch for.
//!
//! Prints a table and the notes themselves; asserts only that every run produced notes. What to do with the numbers
//! is in docs/bench/profile/README.md.
#![cfg(feature = "llm")]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use meetesh_core::assist::llama::LlamaAssistant;
use meetesh_core::assist::summary::{summarize_for, SummaryRun};
use meetesh_core::db::Profile;
use meetesh_core::{Source, TranscriptSegment};

fn model() -> Option<LlamaAssistant> {
    let path = PathBuf::from(std::env::var("MEETESH_TEST_ASSIST_MODEL").ok()?);
    Some(LlamaAssistant::load("gemma-4-e2b-it", &path, 4096).expect("load model"))
}

/// (is_other, text); `false` is You.
type Lines = &'static [(bool, &'static str)];

struct Meeting {
    name: &'static str,
    /// The meeting is about the person's own work.
    related: bool,
    lines: Lines,
}

const MEETINGS: &[Meeting] = &[
    Meeting {
        name: "pricing review",
        related: true,
        lines: &[
            (true, "Thanks for joining. Today we need to settle the pricing tiers for the small bank partners."),
            (true, "Marcus says the starter tier should be forty dollars a seat. Does that work?"),
            (false, "Yes, forty dollars works. I will send the revised pricing deck to the partners by Friday."),
            (true, "Good. And the annual discount?"),
            (false, "Keep it at ten percent."),
            (true, "Decision: starter tier forty dollars a seat, annual discount ten percent."),
        ],
    },
    Meeting {
        name: "partner call",
        related: true,
        lines: &[
            (true, "We are a small bank and we want to understand how your fintech platform handles refunds."),
            (false, "Refunds go back to the original card within three days. I will write up the refund flow and send it to you on Wednesday."),
            (true, "Great. We also need the audit report."),
            (false, "I can share the audit report after your team signs the confidentiality agreement."),
            (true, "We will sign it today."),
        ],
    },
    Meeting {
        name: "team dinner",
        related: false,
        lines: &[
            (true, "Let's plan the team dinner for next month. The budget is five hundred dollars."),
            (false, "I will book the restaurant by Wednesday."),
            (true, "Dana, can you handle the invitations?"),
            (true, "Sure, I will send them on Monday. Should we ask about vegetarian options?"),
            (false, "Yes, please ask everyone about food preferences."),
            (true, "Decision: Italian place, Friday the twentieth, seven in the evening."),
        ],
    },
    Meeting {
        name: "designer hiring",
        related: false,
        lines: &[
            (true, "We have three candidates for the designer role. Let's go through them."),
            (true, "The first one has a strong portfolio but little experience with mobile."),
            (false, "I will schedule the portfolio reviews for Tuesday."),
            (true, "And I will send the take-home exercise to the second candidate tomorrow."),
            (true, "Decision: we move forward with the first and second candidates."),
        ],
    },
];

fn segments(lines: Lines) -> Vec<TranscriptSegment> {
    lines
        .iter()
        .enumerate()
        .map(|(i, (other, text))| {
            let s = TranscriptSegment::new(i as i64 * 9_000, i as i64 * 9_000 + 6_000, *text);
            if *other { s.from_source(Source::System) } else { s }
        })
        .collect()
}

#[test]
fn profile_in_the_notes_prompt_with_and_without() {
    let Some(a) = model() else { return eprintln!("skipped: MEETESH_TEST_ASSIST_MODEL not set") };
    let profile = Profile { name: "Priya Nair".into(), nicknames: vec!["Priya".into()], role: "product lead".into(), about: "I work on fintech pricing for small banks".into(), senior: vec![] };
    let ways: [(&str, String); 3] = [("none", String::new()), ("name", profile.notes_line(false)), ("name+work", profile.notes_line(true))];
    let work_words = ["fintech", "pricing", "bank", "product lead"];

    // way -> (named, of, leaks, of)
    let mut table: Vec<(&str, usize, usize, usize, usize)> = vec![];
    for (way, who) in &ways {
        let (mut named, mut leaks, mut related_n, mut unrelated_n) = (0, 0, 0, 0);
        for m in MEETINGS {
            let run = SummaryRun::plain(Arc::new(AtomicBool::new(false)));
            let t = Instant::now();
            let s = summarize_for(&a, &segments(m.lines), "", who, &run, |_, _| {}).expect("notes");
            let md = s.to_markdown();
            assert!(!s.is_empty(), "{way} / {}: empty notes", m.name);
            let actions = s.action_items.join("\n").to_lowercase();
            let is_named = actions.contains("priya");
            let transcript = m.lines.iter().map(|l| l.1).collect::<Vec<_>>().join(" ").to_lowercase();
            // work words the notes say that the meeting did not
            let said: Vec<&str> = work_words.iter().copied().filter(|w| md.to_lowercase().contains(w) && !transcript.contains(w)).collect();
            if is_named {
                named += 1;
            }
            if m.related {
                related_n += 1;
            } else {
                unrelated_n += 1;
                if !said.is_empty() {
                    leaks += 1;
                }
            }
            eprintln!("== [{way}] {} ({:.0}s): named={is_named}, work words not in the meeting={said:?}\n{md}\n", m.name, t.elapsed().as_secs_f32());
        }
        let _ = related_n;
        table.push((way, named, MEETINGS.len(), leaks, unrelated_n));
    }
    eprintln!("\n| way | You's action names the person | unrelated meetings with leaked work words |\n|---|---|---|");
    for (way, named, n, leaks, u) in &table {
        eprintln!("| {way} | {named} / {n} | {leaks} / {u} |");
    }
}
