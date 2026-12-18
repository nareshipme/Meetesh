//! How long a meeting's audio is kept.
//!
//! By default it is not kept: once the transcript of a meeting is complete the audio files are deleted and
//! only the text stays. The person can instead keep audio for a number of days, or for good.
//!
//! Only meetings created from the time this rule was introduced are touched (`audio.retention_from`): a
//! meeting that was recorded before has its audio kept as it was promised then.
//!
//! The decisions are plain functions of a meeting, so they are tested without the app.

use std::path::Path;

use crate::db::{status, Db, Meeting};
use crate::Result;

pub const POLICY_KEY: &str = "audio.retention";
/// Meetings with an id below this were recorded before the rule existed, and keep their audio.
pub const FROM_KEY: &str = "audio.retention_from";

const DAY: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Delete the audio as soon as the transcript is complete. The default.
    Delete,
    /// Keep it this many days after the meeting.
    Days(u32),
    /// Never delete it.
    Keep,
}

impl Policy {
    pub fn as_str(self) -> String {
        match self {
            Policy::Delete => "none".into(),
            Policy::Days(n) => format!("{n}d"),
            Policy::Keep => "forever".into(),
        }
    }

    /// Anything unknown is the default: the safe side is to keep nothing.
    pub fn parse(s: &str) -> Policy {
        match s {
            "forever" => Policy::Keep,
            _ => match s.strip_suffix('d').and_then(|n| n.parse::<u32>().ok()) {
                Some(n) if n > 0 => Policy::Days(n),
                _ => Policy::Delete,
            },
        }
    }
}

/// The policy in force.
pub fn policy(db: &Db) -> Policy {
    db.get_setting(POLICY_KEY).ok().flatten().map_or(Policy::Delete, |s| Policy::parse(&s))
}

pub fn set_policy(db: &Db, p: Policy) -> Result<()> {
    db.set_setting(POLICY_KEY, &p.as_str())
}

/// Call once at startup: meetings that exist now are older than the rule and keep their audio. A new
/// database has none, so the rule covers everything from the first meeting.
pub fn init(db: &Db) -> Result<()> {
    if db.get_setting(FROM_KEY)?.is_none() {
        let next = db.list_meetings()?.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        db.set_setting(FROM_KEY, &next.to_string())?;
    }
    Ok(())
}

fn from_id(db: &Db) -> i64 {
    // Not set (init not run): cover nothing rather than something old.
    db.get_setting(FROM_KEY).ok().flatten().and_then(|s| s.parse().ok()).unwrap_or(i64::MAX)
}

fn pin_key(id: i64) -> String {
    format!("audio.pinned.{id}")
}

/// Keep (or stop keeping) the audio of one meeting whatever the policy says, so that it can be transcribed
/// again or its speakers told apart again later. Has to be set before the audio is deleted: under the default
/// policy that is the moment the transcript is complete, so it is meant to be set while recording.
pub fn set_pinned(db: &Db, id: i64, pinned: bool) -> Result<()> {
    db.get_meeting(id)?;
    db.set_setting(&pin_key(id), if pinned { "1" } else { "0" })
}

pub fn is_pinned(db: &Db, id: i64) -> bool {
    db.get_setting(&pin_key(id)).ok().flatten().as_deref() == Some("1")
}

/// Has this meeting audio that the rule may delete? (Never one being recorded or recovered after a crash:
/// that audio may be all there is.)
fn deletable(m: &Meeting, from: i64) -> bool {
    m.id >= from && !m.audio_dir.is_empty() && m.status == status::STOPPED
}

/// Delete the audio of one meeting and remember that it is gone. The transcript, notes and the duration stay.
pub fn remove_audio(db: &Db, id: i64) -> Result<()> {
    let m = db.get_meeting(id)?;
    if m.audio_dir.is_empty() {
        return Ok(());
    }
    let dir = Path::new(&m.audio_dir);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    db.clear_audio_dir(id)
}

/// Does the meeting have any transcribed text? A recording that produced none (a blocked microphone, a model
/// that failed) keeps its audio: it is then the only record, and the person can transcribe it again.
fn has_text(db: &Db, id: i64) -> bool {
    db.get_transcript(id).map_or(false, |t| t.iter().any(|s| !s.text.trim().is_empty()))
}

/// A meeting's transcript has just been completed: under the default policy its audio goes now (unless nothing
/// was transcribed). Returns whether audio was deleted.
pub fn on_transcript_complete(db: &Db, id: i64) -> Result<bool> {
    let m = db.get_meeting(id)?;
    if policy(db) == Policy::Delete && deletable(&m, from_id(db)) && !is_pinned(db, id) && has_text(db, id) {
        remove_audio(db, id)?;
        return Ok(true);
    }
    Ok(false)
}

/// Delete audio that has outlived a "keep N days" policy. `busy` is a meeting that is being transcribed
/// right now (transcribed, or having its speakers told apart) and must not lose its audio. Returns the meetings cleared.
pub fn sweep(db: &Db, now: i64, busy: &[i64]) -> Result<Vec<i64>> {
    let Policy::Days(n) = policy(db) else { return Ok(vec![]) };
    let from = from_id(db);
    let mut cleared = vec![];
    for m in db.list_meetings()? {
        let old = now - m.created_at >= i64::from(n) * DAY;
        // a transcript exists: otherwise the audio is the only record of the meeting
        if old && deletable(&m, from) && !is_pinned(db, m.id) && !busy.contains(&m.id) && !m.transcript_model.is_empty() && has_text(db, m.id) {
            remove_audio(db, m.id)?;
            cleared.push(m.id);
        }
    }
    Ok(cleared)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("meetesh-ret-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    /// A stopped meeting with audio on disk and a finished transcript.
    fn meeting(db: &Db, root: &Path, transcribed: bool) -> Meeting {
        let m = db.start_recording_meeting(Some("Call"), root).unwrap();
        std::fs::write(Path::new(&m.audio_dir).join("seg-000001.wav"), b"x").unwrap();
        std::fs::create_dir_all(Path::new(&m.audio_dir).join("system")).unwrap();
        std::fs::write(Path::new(&m.audio_dir).join("system").join("seg-000001.wav"), b"x").unwrap();
        db.finish_recording(m.id, 60_000).unwrap();
        if transcribed {
            db.replace_transcript(m.id, "whisper-base.en", &[crate::TranscriptSegment::new(0, 1_000, "hello")]).unwrap();
        }
        db.get_meeting(m.id).unwrap()
    }

    #[test]
    fn policy_text_round_trips_and_unknown_means_delete() {
        for p in [Policy::Delete, Policy::Days(7), Policy::Days(30), Policy::Keep] {
            assert_eq!(Policy::parse(&p.as_str()), p);
        }
        for junk in ["", "0d", "-3d", "xd", "yes", "7"] {
            assert_eq!(Policy::parse(junk), Policy::Delete, "{junk}");
        }
    }

    #[test]
    fn a_recording_that_produced_no_text_keeps_its_audio() {
        let r = root("empty");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let m = meeting(&db, &r, true);
        db.replace_transcript(m.id, "whisper-base.en", &[crate::TranscriptSegment::new(0, 1_000, "   ")]).unwrap();
        assert!(!on_transcript_complete(&db, m.id).unwrap(), "only blank text: the audio is the only record");
        assert!(Path::new(&m.audio_dir).exists());
        db.replace_transcript(m.id, "whisper-base.en", &[]).unwrap();
        assert!(!on_transcript_complete(&db, m.id).unwrap());
        // the days policy does not delete it either, however old
        set_policy(&db, Policy::Days(7)).unwrap();
        assert!(sweep(&db, i64::MAX / 2, &[]).unwrap().is_empty());
        assert!(Path::new(&m.audio_dir).exists());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn the_default_is_to_keep_no_audio() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(policy(&db), Policy::Delete);
    }

    #[test]
    fn audio_goes_when_the_transcript_is_complete_and_the_text_stays() {
        let r = root("done");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let m = meeting(&db, &r, true);
        assert!(on_transcript_complete(&db, m.id).unwrap());
        assert!(!Path::new(&m.audio_dir).exists(), "mic and system tracks are both gone");
        let after = db.get_meeting(m.id).unwrap();
        assert!(after.audio_dir.is_empty());
        assert_eq!((after.duration_ms, after.transcript_model.as_str()), (60_000, "whisper-base.en"));
        // and again is harmless
        assert!(!on_transcript_complete(&db, m.id).unwrap());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn nothing_is_deleted_while_recording_or_after_a_crash() {
        let r = root("crash");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let live = db.start_recording_meeting(Some("Live"), &r).unwrap();
        assert!(!on_transcript_complete(&db, live.id).unwrap());
        assert!(Path::new(&live.audio_dir).exists());
        let mut w = crate::audio::wav::SegmentWriter::with_segment_seconds(&live.audio_dir, 5).unwrap();
        w.push(&vec![0.1; 16_000 * 2]).unwrap();
        std::mem::forget(w); // killed mid-recording: audio reached disk
        let recovered = db.recover_interrupted().unwrap();
        assert_eq!(recovered.len(), 1);
        assert!(!on_transcript_complete(&db, live.id).unwrap(), "a recovered recording may be all there is");
        assert!(Path::new(&live.audio_dir).exists());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn keep_forever_and_keep_for_days_do_not_delete_at_completion() {
        let r = root("keep");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let m = meeting(&db, &r, true);
        for p in [Policy::Keep, Policy::Days(7)] {
            set_policy(&db, p).unwrap();
            assert!(!on_transcript_complete(&db, m.id).unwrap());
        }
        assert!(Path::new(&m.audio_dir).exists());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn a_pinned_meeting_keeps_its_audio_whatever_the_policy_says() {
        let r = root("pin");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let m = meeting(&db, &r, true);
        assert!(!is_pinned(&db, m.id));
        set_pinned(&db, m.id, true).unwrap();
        assert!(is_pinned(&db, m.id));
        assert!(!on_transcript_complete(&db, m.id).unwrap(), "default policy, but pinned");
        assert!(Path::new(&m.audio_dir).exists());
        // a "keep N days" sweep leaves it too
        set_policy(&db, Policy::Days(7)).unwrap();
        assert!(sweep(&db, m.created_at + 30 * DAY, &[]).unwrap().is_empty());
        assert!(Path::new(&m.audio_dir).exists());
        // unpinned, the rule applies again
        set_policy(&db, Policy::Delete).unwrap();
        set_pinned(&db, m.id, false).unwrap();
        assert!(on_transcript_complete(&db, m.id).unwrap());
        assert!(!Path::new(&m.audio_dir).exists());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn pinning_only_one_meeting_leaves_the_others_to_the_rule() {
        let r = root("pin-one");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        let (a, b) = (meeting(&db, &r, true), meeting(&db, &r, true));
        set_pinned(&db, a.id, true).unwrap();
        assert!(!on_transcript_complete(&db, a.id).unwrap());
        assert!(on_transcript_complete(&db, b.id).unwrap());
        assert!(set_pinned(&db, 9_999, true).is_err(), "no such meeting");
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn meetings_from_before_the_rule_keep_their_audio() {
        let r = root("old");
        let db = Db::open_in_memory().unwrap();
        let old = meeting(&db, &r, true); // recorded by an older version
        init(&db).unwrap(); // first start with the rule
        assert!(!on_transcript_complete(&db, old.id).unwrap());
        assert!(Path::new(&old.audio_dir).exists());
        let new = meeting(&db, &r, true);
        assert!(on_transcript_complete(&db, new.id).unwrap());
        // init does not move the line later
        init(&db).unwrap();
        assert!(!db.get_setting(FROM_KEY).unwrap().unwrap().is_empty());
        assert_eq!(db.get_setting(FROM_KEY).unwrap().unwrap(), (old.id + 1).to_string());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn without_init_nothing_is_deleted() {
        let r = root("noinit");
        let db = Db::open_in_memory().unwrap();
        let m = meeting(&db, &r, true);
        assert!(!on_transcript_complete(&db, m.id).unwrap());
        std::fs::remove_dir_all(r).ok();
    }

    #[test]
    fn days_policy_deletes_only_old_transcribed_meetings_that_are_not_busy() {
        let r = root("days");
        let db = Db::open_in_memory().unwrap();
        init(&db).unwrap();
        set_policy(&db, Policy::Days(7)).unwrap();
        let a = meeting(&db, &r, true);
        let b = meeting(&db, &r, true);
        let c = meeting(&db, &r, false); // no transcript: its audio is the only record
        let created = db.get_meeting(a.id).unwrap().created_at;
        // six days later: nothing
        assert!(sweep(&db, created + 6 * DAY, &[]).unwrap().is_empty());
        // eight days later: a, but not b (being transcribed) nor c (no transcript)
        assert_eq!(sweep(&db, created + 8 * DAY, &[b.id]).unwrap(), vec![a.id]);
        assert!(!Path::new(&a.audio_dir).exists());
        assert!(Path::new(&b.audio_dir).exists() && Path::new(&c.audio_dir).exists());
        // not busy any more
        assert_eq!(sweep(&db, created + 8 * DAY, &[]).unwrap(), vec![b.id]);
        // other policies sweep nothing
        set_policy(&db, Policy::Keep).unwrap();
        assert!(sweep(&db, created + 400 * DAY, &[]).unwrap().is_empty());
        std::fs::remove_dir_all(r).ok();
    }
}
