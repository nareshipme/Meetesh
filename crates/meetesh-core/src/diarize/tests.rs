use super::*;

fn raw(speaker: usize, s: f64, e: f64) -> RawTurn {
    RawTurn { speaker, start: (s * 16_000.0) as u64, end: (e * 16_000.0) as u64 }
}
fn turn(speaker: u8, s: i64, e: i64) -> Turn {
    Turn { speaker, start_ms: s, end_ms: e }
}
fn line(s: i64, e: i64, source: Source) -> TranscriptSegment {
    TranscriptSegment::new(s, e, "x").from_source(source)
}

#[test]
fn speakers_are_numbered_by_first_speech_whatever_slot_the_model_used() {
    // the model's slot 3 speaks first, then slot 0
    let t = tidy(&[raw(0, 10.0, 15.0), raw(3, 0.0, 5.0), raw(3, 20.0, 25.0)]);
    assert_eq!(t.iter().map(|t| t.speaker).collect::<Vec<_>>(), [0, 1, 0]);
    assert_eq!((t[0].start_ms, t[0].end_ms), (0, 5_000));
}

#[test]
fn a_speakers_neighbouring_turns_are_joined_but_not_across_a_real_pause() {
    let t = tidy(&[raw(0, 0.0, 3.0), raw(0, 3.2, 6.0), raw(0, 9.0, 12.0)]);
    assert_eq!(t, [turn(0, 0, 6_000), turn(0, 9_000, 12_000)]);
}

#[test]
fn a_blip_of_a_speaker_is_dropped_and_does_not_take_a_number() {
    let t = tidy(&[raw(0, 0.0, 10.0), raw(1, 4.0, 4.6), raw(2, 12.0, 20.0)]);
    assert_eq!(t.iter().map(|t| t.speaker).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(t[1].start_ms, 12_000, "the second real speaker is number 1, not 2");
}

#[test]
fn empty_and_backwards_turns_are_ignored() {
    assert!(tidy(&[raw(0, 5.0, 5.0), RawTurn { speaker: 0, start: 100, end: 50 }]).is_empty());
}

#[test]
fn a_line_belongs_to_the_speaker_with_most_speech_in_it() {
    let turns = [turn(0, 0, 3_000), turn(1, 3_000, 10_000)];
    assert_eq!(speaker_for(1_000, 9_000, &turns), Some(1), "6 s of speaker 1 against 2 s of speaker 0");
    assert_eq!(speaker_for(0, 2_000, &turns), Some(0));
}

#[test]
fn a_line_in_a_gap_takes_a_turn_that_is_close_and_none_if_all_are_far() {
    let turns = [turn(0, 0, 3_000), turn(1, 10_000, 12_000)];
    assert_eq!(speaker_for(3_200, 3_900, &turns), Some(0));
    assert_eq!(speaker_for(9_200, 9_800, &turns), Some(1));
    assert_eq!(speaker_for(5_000, 6_000, &turns), None);
    assert_eq!(speaker_for(0, 1_000, &[]), None);
}

#[test]
fn a_tie_goes_to_the_lower_numbered_speaker() {
    let turns = [turn(1, 0, 1_000), turn(0, 1_000, 2_000)];
    assert_eq!(speaker_for(0, 2_000, &turns), Some(0));
}

#[test]
fn only_the_chosen_track_is_labelled_and_you_stays_you() {
    let segs = [line(0, 2_000, Source::Mic), line(2_000, 4_000, Source::System), line(5_000, 7_000, Source::System)];
    let turns = [turn(0, 2_000, 4_000), turn(1, 5_000, 7_000)];
    assert_eq!(label_lines(&segs, track_to_label(true), &turns), [None, Some(0), Some(1)]);
}

#[test]
fn a_track_with_a_single_speaker_gets_no_labels() {
    let segs = [line(0, 2_000, Source::System), line(3_000, 5_000, Source::System)];
    assert_eq!(label_lines(&segs, Source::System, &[turn(0, 0, 6_000)]), [None, None]);
}

#[test]
fn with_a_microphone_alone_the_microphone_is_labelled() {
    assert_eq!(track_to_label(false), Source::Mic);
    let segs = [line(0, 2_000, Source::Mic), line(3_000, 5_000, Source::Mic)];
    assert_eq!(label_lines(&segs, track_to_label(false), &[turn(0, 0, 2_500), turn(1, 3_000, 5_000)]), [Some(0), Some(1)]);
}

#[test]
fn names_shown_for_lines() {
    let mut s = line(0, 1, Source::System);
    assert_eq!(who(&s, true).as_deref(), Some("Others"));
    assert_eq!(who(&s, false), None);
    s.speaker = Some(1);
    assert_eq!(who(&s, true).as_deref(), Some("Speaker 2"));
    assert_eq!(who(&s, false).as_deref(), Some("Speaker 2"));
    assert_eq!(who(&line(0, 1, Source::Mic), true).as_deref(), Some("You"));
    // a name the person gave wins, and a blank one does not
    s.speaker_name = Some("Priya".into());
    assert_eq!(who(&s, true).as_deref(), Some("Priya"));
    s.speaker_name = Some("  ".into());
    assert_eq!(who(&s, true).as_deref(), Some("Speaker 2"));
}

/// A fake model: speaker 0 for the first 10 s piece, speaker 1 for the next one, and so on.
struct Alternating {
    fed: u64,
}
impl PieceDiarizer for Alternating {
    fn feed(&mut self, samples: &[f32]) -> Result<Vec<RawTurn>> {
        let start = self.fed;
        self.fed += samples.len() as u64;
        let speaker = ((start / 160_000) % 2) as usize;
        Ok(vec![RawTurn { speaker, start, end: self.fed }])
    }
    fn flush(&mut self) -> Result<Vec<RawTurn>> {
        Ok(vec![])
    }
}

#[test]
fn a_recorded_track_is_read_in_pieces_and_progress_ends_at_one() {
    use crate::audio::wav::SegmentWriter;
    let dir = std::env::temp_dir().join(format!("meetesh-diar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = SegmentWriter::with_segment_seconds(&dir, 15).unwrap();
    w.push(&vec![0.1; 16_000 * 40]).unwrap();
    w.finish().unwrap();
    let mut progress = vec![];
    let turns = diarize_track(&mut Alternating { fed: 0 }, &dir, &AtomicBool::new(false), |p| progress.push(p)).unwrap();
    assert_eq!(turns.iter().map(|t| t.speaker).collect::<Vec<_>>(), [0, 1, 0, 1]);
    assert_eq!(turns[0].start_ms, 0);
    assert_eq!(*progress.last().unwrap(), 1.0);
    assert!(progress.windows(2).all(|p| p[0] <= p[1]));
    // cancelled
    let r = diarize_track(&mut Alternating { fed: 0 }, &dir, &AtomicBool::new(true), |_| {});
    assert!(matches!(r, Err(Error::Cancelled)));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn two_voices_on_the_microphone_are_told_apart_even_with_the_other_side_recorded() {
    let segs = [
        line(0, 4_000, Source::System),
        line(5_000, 9_000, Source::Mic),
        line(10_000, 14_000, Source::Mic),
        line(15_000, 19_000, Source::System),
    ];
    let sys = vec![turn(0, 0, 4_000), turn(1, 15_000, 19_000)];
    let mic = vec![turn(0, 5_000, 9_000), turn(1, 10_000, 14_000)];
    let l = label_tracks(&segs, &[(Source::System, sys), (Source::Mic, mic)]);
    // the other side is Speaker 1 and 2 (0, 1); the two on the mic are 3 and 4 (2, 3): nobody shares a number
    assert_eq!(l.labels, [Some(0), Some(2), Some(3), Some(1)]);
    assert_eq!(l.turns[0].iter().map(|t| t.speaker).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(l.turns[1].iter().map(|t| t.speaker).collect::<Vec<_>>(), [2, 3]);
}

#[test]
fn a_microphone_with_one_voice_stays_you() {
    let segs = [line(0, 4_000, Source::System), line(5_000, 9_000, Source::Mic), line(10_000, 14_000, Source::System)];
    let sys = vec![turn(0, 0, 4_000), turn(1, 10_000, 14_000)];
    let mic = vec![turn(0, 5_000, 9_000)];
    let l = label_tracks(&segs, &[(Source::System, sys), (Source::Mic, mic)]);
    assert_eq!(l.labels, [Some(0), None, Some(1)]);
    assert!(l.turns[1].is_empty(), "an unlabelled track gives no turns to fingerprint");
}

#[test]
fn only_the_microphone_has_two_voices_so_it_takes_the_first_numbers() {
    let segs = [line(0, 4_000, Source::System), line(5_000, 9_000, Source::Mic), line(10_000, 14_000, Source::Mic)];
    let sys = vec![turn(0, 0, 4_000)];
    let mic = vec![turn(0, 5_000, 9_000), turn(1, 10_000, 14_000)];
    let l = label_tracks(&segs, &[(Source::System, sys), (Source::Mic, mic)]);
    assert_eq!(l.labels, [None, Some(0), Some(1)]);
}

#[test]
fn a_recording_with_only_the_microphone_works_as_before() {
    let segs = [line(0, 4_000, Source::Mic), line(5_000, 9_000, Source::Mic)];
    let mic = vec![turn(0, 0, 4_000), turn(1, 5_000, 9_000)];
    let l = label_tracks(&segs, &[(Source::Mic, mic.clone())]);
    assert_eq!(l.labels, label_lines(&segs, Source::Mic, &mic));
    assert_eq!(tracks_to_label(false), [Source::Mic]);
    assert_eq!(tracks_to_label(true), [Source::System, Source::Mic]);
}
