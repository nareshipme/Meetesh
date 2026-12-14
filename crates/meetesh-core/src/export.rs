//! Markdown export of a meeting: title, when, goals, notes and the transcript. Pure, so the format
//! is tested without a database or files.

use crate::db::{assist_kind, AssistEntry};
use crate::{Meeting, Source, TranscriptSegment};

/// `m:ss`, or `h:mm:ss` from one hour on.
pub fn clock(ms: i64) -> String {
    let s = (ms.max(0) / 1000) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The meeting as a Markdown document. `when` is the start time already formatted in local time.
pub fn markdown(meeting: &Meeting, segments: &[TranscriptSegment], when: &str) -> String {
    markdown_with_assist(meeting, segments, &[], when)
}

/// Like `markdown`, plus what live assist said during the meeting (hints and the "now discussing" list), when any was kept.
pub fn markdown_with_assist(meeting: &Meeting, segments: &[TranscriptSegment], assist: &[AssistEntry], when: &str) -> String {
    let mut out = format!("# {}\n\n", meeting.title.trim());

    let mut facts = vec![when.to_string()];
    if meeting.duration_ms > 0 {
        facts.push(clock(meeting.duration_ms));
    }
    if meeting.has_system_audio {
        facts.push("microphone and the other participants".to_string());
    }
    if meeting.starred {
        facts.push("starred".to_string());
    }
    if !meeting.category.is_empty() {
        facts.push(format!("category: {}", meeting.category));
    }
    if !meeting.labels.is_empty() {
        facts.push(format!("labels: {}", meeting.labels.join(", ")));
    }
    out.push_str(&format!("*{}*\n\n", facts.join(" · ")));

    let agenda = meeting.agenda.trim();
    if !agenda.is_empty() {
        out.push_str(&format!("## Goals\n{agenda}\n\n"));
    }
    let notes = meeting.summary.trim();
    if !notes.is_empty() {
        out.push_str(notes);
        out.push_str("\n\n");
    }

    let lines: Vec<&TranscriptSegment> = segments.iter().filter(|s| !s.text.trim().is_empty()).collect();
    if !lines.is_empty() {
        out.push_str("## Transcript\n\n");
        let two_sided = meeting.has_system_audio || lines.iter().any(|s| s.source == Source::System);
        for s in lines {
            let who = crate::diarize::who(s, two_sided).map(|w| format!(" {w}:")).unwrap_or_default();
            out.push_str(&format!("**[{}]{}** {}\n\n", clock(s.start_ms), who, s.text.trim()));
        }
    }
    if !assist.is_empty() {
        out.push_str("## Live assist\n\n");
        for e in assist {
            // How far into the meeting, from the clock times (the entries are saved with the time of day).
            let at = clock((e.created_at - meeting.created_at).max(0) * 1000);
            if e.kind == assist_kind::HINT {
                let why = match e.trigger.as_str() {
                    "question" => " (after a question)",
                    "pause" => " (during a pause)",
                    _ => "",
                };
                out.push_str(&format!("**[{at}] Hint{why}:** {}\n", e.text.trim()));
                if !e.items.is_empty() {
                    out.push_str(&format!("*Drew on notes from: {}*\n", e.items.join(", ")));
                }
            } else {
                out.push_str(&format!("**[{at}] Now discussing:** {}\n", e.text.trim()));
                for p in &e.items {
                    out.push_str(&format!("- {p}\n"));
                }
            }
            out.push('\n');
        }
    }
    out.trim_end().to_string() + "\n"
}

/// A file name for the export: `<id>-<title words>.md`, safe on every OS.
pub fn file_name(meeting: &Meeting) -> String {
    let mut slug = String::new();
    for c in meeting.title.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        format!("meeting-{}.md", meeting.id)
    } else {
        format!("{}-{}.md", meeting.id, slug)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;

    fn meeting(f: impl FnOnce(&mut Meeting)) -> Meeting {
        let db = Db::open_in_memory().unwrap();
        let mut m = db.create_meeting(Some("Weekly sync")).unwrap();
        f(&mut m);
        m
    }

    #[test]
    fn speakers_are_named_in_the_transcript_and_you_stays_you() {
        let m = meeting(|m| m.has_system_audio = true);
        let mut a = TranscriptSegment::new(1_000, 2_000, "Can you ship Friday?").from_source(Source::System);
        a.speaker = Some(0);
        let mut b = TranscriptSegment::new(3_000, 4_000, "I think so.").from_source(Source::System);
        b.speaker = Some(1);
        let me = TranscriptSegment::new(5_000, 6_000, "Great.");
        let out = markdown(&m, &[a, b, me], "Mon 1 Dec");
        assert!(out.contains("**[0:01] Speaker 1:** Can you ship Friday?"), "{out}");
        assert!(out.contains("**[0:03] Speaker 2:** I think so."));
        assert!(out.contains("**[0:05] You:** Great."));
        assert!(!out.contains("Others:"));
    }

    #[test]
    fn a_room_recorded_on_one_microphone_names_speakers_but_never_says_you() {
        let m = meeting(|_| {});
        let mut a = TranscriptSegment::new(1_000, 2_000, "Hello");
        a.speaker = Some(0);
        let unknown = TranscriptSegment::new(3_000, 4_000, "Mumbling");
        let out = markdown(&m, &[a, unknown], "Mon 1 Dec");
        assert!(out.contains("**[0:01] Speaker 1:** Hello"));
        assert!(out.contains("**[0:03]** Mumbling"), "{out}");
    }

    #[test]
    fn clock_switches_to_hours() {
        assert_eq!((clock(0), clock(65_000), clock(3_599_000), clock(3_600_000), clock(3_725_000)), ("0:00".into(), "1:05".into(), "59:59".into(), "1:00:00".into(), "1:02:05".into()));
        assert_eq!(clock(-5), "0:00");
    }

    #[test]
    fn a_full_meeting_reads_well() {
        let m = meeting(|m| {
            m.duration_ms = 125_000;
            m.agenda = "Decide the launch date".into();
            m.summary = "## Summary\nShip Friday.\n\n## Decisions\n- Ship Friday".into();
            m.has_system_audio = true;
        });
        let segs = [
            TranscriptSegment::new(2_000, 4_000, "Can you ship Friday?").from_source(Source::System),
            TranscriptSegment::new(5_000, 6_000, "  Yes.  "),
            TranscriptSegment::new(7_000, 8_000, "   "),
        ];
        let md = markdown(&m, &segs, "2026-11-22 09:30");
        assert_eq!(
            md,
            "# Weekly sync\n\n*2026-11-22 09:30 · 2:05 · microphone and the other participants*\n\n\
             ## Goals\nDecide the launch date\n\n\
             ## Summary\nShip Friday.\n\n## Decisions\n- Ship Friday\n\n\
             ## Transcript\n\n**[0:02] Others:** Can you ship Friday?\n\n**[0:05] You:** Yes.\n"
        );
    }

    #[test]
    fn what_live_assist_said_is_kept_at_the_end_when_there_is_any() {
        let m = meeting(|m| m.created_at = 1_000);
        let assist = [
            AssistEntry { id: 1, meeting_id: m.id, kind: "points".into(), trigger: "".into(), text: "Pricing".into(), items: vec!["Budget is open".into()], created_at: 1_065 },
            AssistEntry { id: 2, meeting_id: m.id, kind: "hint".into(), trigger: "question".into(), text: "Ask about year two.".into(), items: vec!["Kickoff · Mon 16 Nov".into()], created_at: 1_130 },
        ];
        let segs = [TranscriptSegment::new(1_000, 2_000, "Hello")];
        let md = markdown_with_assist(&m, &segs, &assist, "now");
        assert!(md.ends_with(
            "## Live assist\n\n**[1:05] Now discussing:** Pricing\n- Budget is open\n\n**[2:10] Hint (after a question):** Ask about year two.\n*Drew on notes from: Kickoff · Mon 16 Nov*\n"
        ), "{md}");
        assert!(md.contains("## Transcript"), "the transcript is still there, before it");
        // Without any, the export is exactly what it was.
        assert_eq!(markdown_with_assist(&m, &segs, &[], "now"), markdown(&m, &segs, "now"));
        assert!(!markdown(&m, &segs, "now").contains("Live assist"));
    }

    #[test]
    fn a_bare_meeting_has_only_what_it_has() {
        let md = markdown(&meeting(|_| {}), &[], "2026-11-22 09:30");
        assert_eq!(md, "# Weekly sync\n\n*2026-11-22 09:30*\n");
        // Microphone only: no labels.
        let md = markdown(&meeting(|_| {}), &[TranscriptSegment::new(1_000, 2_000, "Hello")], "now");
        assert!(md.ends_with("## Transcript\n\n**[0:01]** Hello\n"), "{md}");
    }

    #[test]
    fn star_category_and_labels_show_in_the_header_only_when_set() {
        let plain = markdown_with_assist(&meeting(|_| {}), &[], &[], "Mon 14 Dec");
        assert!(!plain.contains("starred") && !plain.contains("category") && !plain.contains("labels"));
        let m = meeting(|m| {
            m.starred = true;
            m.category = "Stand-up".into();
            m.labels = vec!["Acme".into(), "q4".into()];
        });
        let md = markdown_with_assist(&m, &[], &[], "Mon 14 Dec");
        assert!(md.contains("starred · category: Stand-up · labels: Acme, q4"), "{md}");
    }

    #[test]
    fn file_names_are_safe_and_stable() {
        let m = |t: &str, id: i64| Meeting { title: t.into(), id, ..meeting(|_| {}) };
        assert_eq!(file_name(&m("Weekly sync", 7)), "7-weekly-sync.md");
        assert_eq!(file_name(&m("  Q3 / budget: review?!  ", 12)), "12-q3-budget-review.md");
        assert_eq!(file_name(&m("日本語の会議", 3)), "meeting-3.md", "nothing ASCII left: fall back to the id");
        assert!(file_name(&m(&"a".repeat(200), 1)).len() < 50);
        assert!(!file_name(&m("../../etc/passwd", 1)).contains(".."));
    }
}
