use super::*;
use crate::people::{normalize, SpeakerPrint};
use crate::{Source, TranscriptSegment};

fn voice(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0; EMBED_DIM];
    v[axis] = 1.0;
    v
}
/// The same voice on another day: close, not identical.
fn similar(axis: usize) -> Vec<f32> {
    let mut v = voice(axis);
    v[axis + 100] = 0.2;
    normalize(&mut v);
    v
}
fn print(speaker: u8, e: Vec<f32>) -> SpeakerPrint {
    SpeakerPrint { speaker, embedding: e, seconds: 12.0 }
}

/// A meeting with a line from speaker 0 and one from speaker 1, and a fingerprint for each.
fn meeting(db: &Db, a: Vec<f32>, b: Vec<f32>) -> i64 {
    let m = db.create_meeting(Some("Call")).unwrap();
    let segs = [TranscriptSegment::new(0, 1_000, "a").from_source(Source::System), TranscriptSegment::new(1_000, 2_000, "b").from_source(Source::System)];
    db.replace_transcript(m.id, "m", &segs).unwrap();
    db.set_speakers(m.id, &[Some(0), Some(1)]).unwrap();
    db.store_meeting_voices(m.id, &[print(0, a), print(1, b)]).unwrap();
    m.id
}

#[test]
fn remembering_a_voice_makes_a_person_and_names_the_speaker() {
    let db = Db::open_in_memory().unwrap();
    let m = meeting(&db, voice(0), voice(1));
    let p = db.remember_voice(m, 0, "  Priya  ").unwrap();
    assert_eq!((p.name.as_str(), p.samples), ("Priya", 1));
    assert_eq!(db.get_transcript(m).unwrap()[0].speaker_name.as_deref(), Some("Priya"));
    assert_eq!(db.people().unwrap(), vec![p]);
}

#[test]
fn the_same_name_adds_a_fingerprint_instead_of_a_second_person() {
    let db = Db::open_in_memory().unwrap();
    let (m1, m2) = (meeting(&db, voice(0), voice(1)), meeting(&db, similar(0), voice(2)));
    db.remember_voice(m1, 0, "Priya").unwrap();
    let again = db.remember_voice(m2, 0, "priya").unwrap();
    assert_eq!(again.samples, 2);
    assert_eq!(db.people().unwrap().len(), 1);
}

#[test]
fn a_new_meeting_suggests_a_remembered_person_but_not_for_a_stranger() {
    let db = Db::open_in_memory().unwrap();
    let m1 = meeting(&db, voice(0), voice(1));
    db.remember_voice(m1, 0, "Priya").unwrap();
    let m2 = meeting(&db, voice(7), similar(0)); // speaker 1 here is Priya's voice, speaker 0 a stranger
    let s = db.speaker_suggestions(m2, 0.6, 0.1).unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!((s[0].speaker, s[0].name.as_str()), (1, "Priya"));
    assert!(s[0].score > 0.9);
}

#[test]
fn nothing_is_suggested_for_a_speaker_who_is_already_named_or_when_nobody_is_remembered() {
    let db = Db::open_in_memory().unwrap();
    let m1 = meeting(&db, voice(0), voice(1));
    assert!(db.speaker_suggestions(m1, 0.6, 0.1).unwrap().is_empty(), "nobody remembered yet");
    db.remember_voice(m1, 0, "Priya").unwrap();
    let m2 = meeting(&db, similar(0), voice(5));
    db.set_speaker_name(m2, 0, "Someone else").unwrap();
    assert!(db.speaker_suggestions(m2, 0.6, 0.1).unwrap().is_empty(), "the person already chose a name for that speaker");
}

#[test]
fn a_refused_suggestion_is_not_offered_again_for_that_speaker() {
    let db = Db::open_in_memory().unwrap();
    let m1 = meeting(&db, voice(0), voice(1));
    let priya = db.remember_voice(m1, 0, "Priya").unwrap();
    let m2 = meeting(&db, similar(0), voice(5));
    assert_eq!(db.speaker_suggestions(m2, 0.6, 0.1).unwrap().len(), 1);
    db.dismiss_voice_suggestion(m2, 0, priya.id).unwrap();
    assert!(db.speaker_suggestions(m2, 0.6, 0.1).unwrap().is_empty());
}

#[test]
fn confirming_a_suggestion_names_the_speaker_and_teaches_the_voice() {
    let db = Db::open_in_memory().unwrap();
    let m1 = meeting(&db, voice(0), voice(1));
    let priya = db.remember_voice(m1, 0, "Priya").unwrap();
    let m2 = meeting(&db, similar(0), voice(5));
    let after = db.confirm_voice(m2, 0, priya.id).unwrap();
    assert_eq!(after.samples, 2);
    assert_eq!(db.get_transcript(m2).unwrap()[0].speaker_name.as_deref(), Some("Priya"));
    assert!(db.confirm_voice(m2, 0, 9_999).is_err(), "a person who is gone cannot be confirmed");
}

#[test]
fn only_the_newest_fingerprints_of_a_person_are_kept() {
    let db = Db::open_in_memory().unwrap();
    for i in 0..(MAX_SAMPLES_PER_PERSON + 5) {
        let m = meeting(&db, similar(i % 50), voice(60));
        db.remember_voice(m, 0, "Priya").unwrap();
    }
    assert_eq!(db.people().unwrap()[0].samples as usize, MAX_SAMPLES_PER_PERSON);
}

#[test]
fn a_nameless_or_fingerprintless_request_is_refused() {
    let db = Db::open_in_memory().unwrap();
    let m = meeting(&db, voice(0), voice(1));
    assert!(db.remember_voice(m, 0, "   ").is_err());
    assert!(db.remember_voice(m, 5, "Priya").is_err(), "speaker 5 has no fingerprint");
    assert!(db.remember_voice(m, 0, &"x".repeat(100)).is_err());
    assert!(db.people().unwrap().is_empty(), "nothing was kept by the failures");
}

#[test]
fn deleting_a_person_forgets_their_voice_but_not_the_names_already_in_meetings() {
    let db = Db::open_in_memory().unwrap();
    let m1 = meeting(&db, voice(0), voice(1));
    let priya = db.remember_voice(m1, 0, "Priya").unwrap();
    let m2 = meeting(&db, similar(0), voice(5));
    db.dismiss_voice_suggestion(m2, 1, priya.id).unwrap();
    db.delete_person(priya.id).unwrap();
    assert!(db.people().unwrap().is_empty() && db.profiles().unwrap().is_empty());
    assert!(db.speaker_suggestions(m2, 0.6, 0.1).unwrap().is_empty());
    assert_eq!(db.get_transcript(m1).unwrap()[0].speaker_name.as_deref(), Some("Priya"), "the transcript keeps what it says");
    let left: i64 = db.conn.query_row("SELECT (SELECT COUNT(*) FROM voice_samples) + (SELECT COUNT(*) FROM voice_dismissals)", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
}

#[test]
fn forgetting_all_voices_empties_every_table_of_them() {
    let db = Db::open_in_memory().unwrap();
    let m = meeting(&db, voice(0), voice(1));
    db.remember_voice(m, 0, "Priya").unwrap();
    db.forget_all_voices().unwrap();
    for table in ["people", "voice_samples", "meeting_voices", "voice_dismissals"] {
        let n: i64 = db.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "{table}");
    }
    assert!(db.meeting_voice_speakers(m).unwrap().is_empty());
}

#[test]
fn a_meeting_takes_its_fingerprints_with_it_and_working_the_speakers_out_again_drops_them() {
    let db = Db::open_in_memory().unwrap();
    let m = meeting(&db, voice(0), voice(1));
    assert_eq!(db.meeting_voice_speakers(m).unwrap(), [0, 1]);
    db.set_speakers(m, &[Some(1), Some(0)]).unwrap(); // numbered differently this time
    assert!(db.meeting_voice_speakers(m).unwrap().is_empty(), "the old numbering's fingerprints are stale");
    let m2 = meeting(&db, voice(0), voice(1));
    db.delete_meeting(m2).unwrap();
    let n: i64 = db.conn.query_row("SELECT COUNT(*) FROM meeting_voices WHERE meeting_id = ?1", params![m2], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

#[test]
fn people_can_be_renamed_and_a_fingerprint_of_the_wrong_size_is_ignored() {
    let db = Db::open_in_memory().unwrap();
    let m = meeting(&db, voice(0), voice(1));
    let p = db.remember_voice(m, 0, "Priya").unwrap();
    db.rename_person(p.id, "Priya Nair").unwrap();
    assert_eq!(db.people().unwrap()[0].name, "Priya Nair");
    assert!(db.rename_person(p.id, " ").is_err() && db.rename_person(9_999, "X").is_err());
    // a fingerprint from another model (other size) is never half-used
    db.conn.execute("INSERT INTO voice_samples (person_id, embedding, seconds, created_at) VALUES (?1, ?2, 1.0, 0)", params![p.id, vec![0u8; 12]]).unwrap();
    assert_eq!(db.profiles().unwrap()[0].samples.len(), 1);
}
