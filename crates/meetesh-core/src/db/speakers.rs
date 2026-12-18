//! Who spoke: the speakers of one meeting, every name given across meetings, and renaming one name everywhere.

use rusqlite::params;
use serde::Serialize;

use super::{clean_name, Db};
use crate::Result;

/// The key under which the name of "Others" is stored when the other side of a call was recorded but its
/// speakers were not told apart (so there is one "Others", not "Speaker 1, 2...").
pub const OTHERS_KEY: u8 = 200;

/// One speaker of one meeting.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MeetingSpeaker {
    /// What to pass to `set_speaker_name`: 0.. for "Speaker N", `OTHERS_KEY` for "Others"; `None` for "You" (not nameable).
    pub key: Option<u8>,
    /// What is shown: the name, or "Speaker 2" / "Others" / "You".
    pub label: String,
    /// The name the person gave, if any.
    pub name: Option<String>,
    pub lines: i64,
    /// Time of their lines, in milliseconds (a measure of how much they spoke).
    pub talk_ms: i64,
}

/// A meeting a name was used in.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SpeakerMeeting {
    pub id: i64,
    pub title: String,
    pub created_at: i64,
}

/// A name given to speakers, with the meetings it is used in.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NamedSpeaker {
    pub name: String,
    pub meetings: Vec<SpeakerMeeting>,
}

impl Db {
    /// After "Speaker N" of a meeting got a first name: say the name, not "Speaker N", in that meeting's action items
    /// (text, who it is for, who asked) and in the excerpts of its stretches on thread pages. Only rows of this one
    /// meeting are touched: a thread's summary and status line mix several meetings, where "Speaker 2" may be someone
    /// else, so they are left alone and are rewritten the next time the thread is updated.
    pub(crate) fn rename_speaker_in_threads(&self, meeting_id: i64, speaker: u8, name: &str) -> Result<()> {
        let rows: Vec<(i64, String, String, String, String)> = self
            .conn
            .prepare("SELECT id, text, orig_text, owner, asker FROM track_actions WHERE meeting_id = ?1")?
            .query_map(params![meeting_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (id, text, orig, owner, asker) in rows {
            let (t, o, ow, a) = (
                replace_speaker_label(&text, speaker, name),
                replace_speaker_label(&orig, speaker, name),
                replace_speaker_label(&owner, speaker, name),
                replace_speaker_label(&asker, speaker, name),
            );
            if (&t, &o, &ow, &a) != (&text, &orig, &owner, &asker) {
                self.conn.execute("UPDATE track_actions SET text = ?2, orig_text = ?3, owner = ?4, asker = ?5 WHERE id = ?1", params![id, t, o, ow, a])?;
            }
        }
        let segs: Vec<(i64, String)> = self
            .conn
            .prepare("SELECT id, excerpt FROM track_segments WHERE meeting_id = ?1")?
            .query_map(params![meeting_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (id, excerpt) in segs {
            let e = replace_speaker_label(&excerpt, speaker, name);
            if e != excerpt {
                self.conn.execute("UPDATE track_segments SET excerpt = ?2 WHERE id = ?1", params![id, e])?;
            }
        }
        Ok(())
    }
}

/// Replace the word "Speaker N" (not "Speaker N0") by `name`.
pub(crate) fn replace_speaker_label(text: &str, speaker: u8, name: &str) -> String {
    let label = format!("Speaker {}", u32::from(speaker) + 1);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(&label) {
        let after = &rest[i + label.len()..];
        out.push_str(&rest[..i]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(&label);
        } else {
            out.push_str(name);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

impl Db {
    /// The speakers of a meeting with what they said, the most talkative first. "You" is listed when the
    /// microphone side has lines and the meeting is labelled (it has other speakers or "Others").
    pub fn meeting_speakers(&self, id: i64) -> Result<Vec<MeetingSpeaker>> {
        self.get_meeting(id)?;
        let mut stmt = self.conn.prepare(
            "SELECT s.speaker, s.source, COUNT(*), COALESCE(SUM(MAX(s.end_ms - s.start_ms, 0)), 0)
               FROM transcript_segments s WHERE s.meeting_id = ?1 GROUP BY s.speaker, s.source",
        )?;
        let rows: Vec<(Option<i64>, String, i64, i64)> =
            stmt.query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
        let name_of = |key: u8| -> Result<Option<String>> {
            Ok(self.conn.query_row("SELECT name FROM speaker_names WHERE meeting_id = ?1 AND speaker = ?2", params![id, key], |r| r.get(0)).ok())
        };
        let mut out: Vec<MeetingSpeaker> = Vec::new();
        let mut you = (0i64, 0i64);
        for (speaker, source, lines, ms) in rows {
            match (speaker.and_then(|n| u8::try_from(n).ok()), source.as_str()) {
                (Some(n), _) => {
                    let name = name_of(n)?;
                    let label = name.clone().unwrap_or_else(|| format!("Speaker {}", n + 1));
                    match out.iter_mut().find(|s| s.key == Some(n)) {
                        Some(s) => {
                            s.lines += lines;
                            s.talk_ms += ms;
                        }
                        None => out.push(MeetingSpeaker { key: Some(n), label, name, lines, talk_ms: ms }),
                    }
                }
                (None, "system") => {
                    let name = name_of(OTHERS_KEY)?;
                    let label = name.clone().unwrap_or_else(|| "Others".into());
                    out.push(MeetingSpeaker { key: Some(OTHERS_KEY), label, name, lines, talk_ms: ms });
                }
                (None, _) => {
                    you.0 += lines;
                    you.1 += ms;
                }
            }
        }
        if you.0 > 0 && !out.is_empty() {
            out.push(MeetingSpeaker { key: None, label: "You".into(), name: None, lines: you.0, talk_ms: you.1 });
        }
        out.sort_by(|a, b| b.talk_ms.cmp(&a.talk_ms).then(a.label.cmp(&b.label)));
        Ok(out)
    }

    /// Every name given to a speaker in any meeting (same name in several meetings counts once, case ignored),
    /// with the meetings it is used in, newest first. Unnamed "Speaker N" labels are not listed.
    pub fn named_speakers(&self) -> Result<Vec<NamedSpeaker>> {
        let mut stmt = self.conn.prepare(
            "SELECT n.name, m.id, m.title, m.created_at FROM speaker_names n JOIN meetings m ON m.id = n.meeting_id
              ORDER BY m.created_at DESC, m.id DESC",
        )?;
        let rows: Vec<(String, SpeakerMeeting)> = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, SpeakerMeeting { id: r.get(1)?, title: r.get(2)?, created_at: r.get(3)? })))?
            .collect::<std::result::Result<_, _>>()?;
        let mut out: Vec<NamedSpeaker> = Vec::new();
        for (name, m) in rows {
            match out.iter_mut().find(|s| s.name.to_lowercase() == name.to_lowercase()) {
                Some(s) => {
                    if !s.meetings.iter().any(|x| x.id == m.id) {
                        s.meetings.push(m);
                    }
                }
                None => out.push(NamedSpeaker { name, meetings: vec![m] }),
            }
        }
        out.sort_by(|a, b| b.meetings.len().cmp(&a.meetings.len()).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(out)
    }

    /// Change one name in every meeting that uses it ("Priya" becomes "Priya Nair"). An empty new name removes
    /// the name (the speakers go back to "Speaker N"). The notes are not touched. Returns how many meetings changed.
    pub fn rename_speaker_everywhere(&self, old: &str, new: &str) -> Result<usize> {
        let new = clean_name(new)?;
        let old = old.trim();
        let n = if new.is_empty() {
            self.conn.execute("DELETE FROM speaker_names WHERE lower(name) = lower(?1)", params![old])?
        } else {
            self.conn.execute("UPDATE speaker_names SET name = ?2 WHERE lower(name) = lower(?1)", params![old, new])?
        };
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asr::{Source, TranscriptSegment};

    fn seg(start: i64, end: i64, text: &str, source: Source, speaker: Option<u8>) -> TranscriptSegment {
        let mut s = TranscriptSegment::new(start, end, text.to_string()).from_source(source);
        s.speaker = speaker;
        s
    }

    #[test]
    fn speaker_labels_in_text_are_replaced_whole() {
        assert_eq!(replace_speaker_label("Speaker 2 agreed. Speaker 20 did not. Speaker 2, ok", 1, "Priya"), "Priya agreed. Speaker 20 did not. Priya, ok");
        assert_eq!(replace_speaker_label("nothing", 0, "Dan"), "nothing");
    }

    #[test]
    fn a_meeting_lists_its_speakers_and_one_other_side_can_be_named() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        db.replace_transcript(
            m.id,
            "m",
            &[seg(0, 4_000, "hello", Source::Mic, None), seg(4_000, 14_000, "hi there", Source::System, None), seg(14_000, 16_000, "ok", Source::Mic, None)],
        )
        .unwrap();
        let l = db.meeting_speakers(m.id).unwrap();
        assert_eq!(l.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), ["Others", "You"]);
        assert_eq!(l[0].key, Some(OTHERS_KEY));
        assert_eq!((l[1].lines, l[1].talk_ms, l[1].key), (2, 6_000, None));

        db.set_speaker_name(m.id, OTHERS_KEY, "Xiu").unwrap();
        let t = db.get_transcript(m.id).unwrap();
        assert_eq!(t[1].speaker_name.as_deref(), Some("Xiu"));
        assert_eq!(t[0].speaker_name, None, "You is not named");
        assert_eq!(db.meeting_speakers(m.id).unwrap()[0].label, "Xiu");
    }

    #[test]
    fn all_names_are_listed_with_their_meetings_and_renamed_everywhere() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("One")).unwrap();
        let b = db.create_meeting(Some("Two")).unwrap();
        for id in [a.id, b.id] {
            db.replace_transcript(id, "m", &[seg(0, 1_000, "x", Source::Mic, Some(0)), seg(1_000, 2_000, "y", Source::Mic, Some(1))]).unwrap();
        }
        db.set_speaker_name(a.id, 1, "Priya").unwrap();
        db.set_speaker_name(b.id, 0, "priya").unwrap();
        db.set_speaker_name(b.id, 1, "Dan").unwrap();
        let all = db.named_speakers().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].meetings.len(), 2, "{all:?}");
        assert_eq!(db.rename_speaker_everywhere("PRIYA", "Priya Nair").unwrap(), 2);
        assert_eq!(db.named_speakers().unwrap()[0].name, "Priya Nair");
        assert_eq!(db.rename_speaker_everywhere("Dan", "").unwrap(), 1);
        assert_eq!(db.named_speakers().unwrap().len(), 1);
    }

    #[test]
    fn naming_a_speaker_rewrites_speaker_n_in_the_notes_once() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        db.replace_transcript(m.id, "m", &[seg(0, 1_000, "x", Source::Mic, Some(0)), seg(1_000, 2_000, "y", Source::Mic, Some(1))]).unwrap();
        db.set_summary(m.id, "Speaker 2 will send the redline. Speaker 20 is unrelated.", "model").unwrap();
        db.set_speaker_name(m.id, 1, "Priya").unwrap();
        assert_eq!(db.get_meeting(m.id).unwrap().summary, "Priya will send the redline. Speaker 20 is unrelated.");
        assert!(db.notes_with_old_speaker_names(m.id).unwrap().is_empty());
        // going back to no name leaves the notes alone
        db.set_speaker_name(m.id, 1, "").unwrap();
        assert_eq!(db.get_meeting(m.id).unwrap().summary, "Priya will send the redline. Speaker 20 is unrelated.");
    }

    #[test]
    fn transcribing_again_keeps_the_name_of_others_but_not_numbered_speakers() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        let lines = [seg(0, 1_000, "x", Source::Mic, None), seg(1_000, 2_000, "y", Source::System, None)];
        db.replace_transcript(m.id, "m", &lines).unwrap();
        db.set_speaker_name(m.id, OTHERS_KEY, "Priya").unwrap();
        db.set_speaker_name(m.id, 0, "Dan").unwrap();
        db.replace_transcript(m.id, "m2", &lines).unwrap();
        let names: Vec<String> = db.get_transcript(m.id).unwrap().iter().filter_map(|s| s.speaker_name.clone()).collect();
        assert_eq!(names, vec!["Priya"]);
        // no other side any more: nothing to keep
        db.replace_transcript(m.id, "m3", &[seg(0, 1_000, "x", Source::Mic, None)]).unwrap();
        db.replace_transcript(m.id, "m4", &lines).unwrap();
        assert!(db.get_transcript(m.id).unwrap().iter().all(|s| s.speaker_name.is_none()));
    }
}
