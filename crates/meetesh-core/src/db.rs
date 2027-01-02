//! SQLite storage with a tiny migration system.
//!
//! Schema version is tracked in `PRAGMA user_version`. Add new migrations to the
//! end of `MIGRATIONS`; never edit an existing entry.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::asr::{Source, TranscriptSegment};
use crate::error::{Error, Result};

/// SQL for the placeholder title of a meeting created at the unix time `$ts` (an SQL expression):
/// "Meeting on Sun 22 Nov, 3:45 PM" in local time (the year only when it is not this year), with
/// `$pre` before it and `$post` after it. A macro, because `concat!` needs literals and this text
/// is used both in a migration (column `created_at`) and when creating a meeting (parameter `?1`).
macro_rules! human_title_sql {
    ($pre:literal, $ts:literal, $post:literal) => {
        concat!(
            $pre,
            "'Meeting on ' || substr('SunMonTueWedThuFriSat', CAST(strftime('%w', ", $ts, ",'unixepoch','localtime') AS INTEGER) * 3 + 1, 3) || ' ' || ",
            "CAST(strftime('%d', ", $ts, ",'unixepoch','localtime') AS INTEGER) || ' ' || ",
            "substr('JanFebMarAprMayJunJulAugSepOctNovDec', (CAST(strftime('%m', ", $ts, ",'unixepoch','localtime') AS INTEGER) - 1) * 3 + 1, 3) || ",
            "CASE WHEN strftime('%Y', ", $ts, ",'unixepoch','localtime') = strftime('%Y', 'now', 'localtime') THEN '' ELSE ' ' || strftime('%Y', ", $ts, ",'unixepoch','localtime') END || ', ' || ",
            "((CAST(strftime('%H', ", $ts, ",'unixepoch','localtime') AS INTEGER) + 11) % 12 + 1) || ':' || strftime('%M', ", $ts, ",'unixepoch','localtime') || ' ' || ",
            "CASE WHEN CAST(strftime('%H', ", $ts, ",'unixepoch','localtime') AS INTEGER) >= 12 THEN 'PM' ELSE 'AM' END",
            $post
        )
    };
}

pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: meetings
    "CREATE TABLE meetings (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        title      TEXT    NOT NULL,
        created_at INTEGER NOT NULL,
        transcript TEXT    NOT NULL DEFAULT '',
        summary    TEXT    NOT NULL DEFAULT ''
    );",
    // 2: recording state and audio location (Slice 1)
    "ALTER TABLE meetings ADD COLUMN status      TEXT    NOT NULL DEFAULT 'stopped';
     ALTER TABLE meetings ADD COLUMN duration_ms INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE meetings ADD COLUMN audio_dir   TEXT    NOT NULL DEFAULT '';",
    // 3: timestamped transcript segments; remember which model produced them (Slice 2)
    "ALTER TABLE meetings DROP COLUMN transcript;
     ALTER TABLE meetings ADD COLUMN transcript_model TEXT NOT NULL DEFAULT '';
     CREATE TABLE transcript_segments (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        start_ms   INTEGER NOT NULL,
        end_ms     INTEGER NOT NULL,
        text       TEXT    NOT NULL
     );
     CREATE INDEX idx_segments_meeting ON transcript_segments(meeting_id, start_ms);",
    // 4: auto-generated titles were "Meeting <unix seconds>"; make them readable, in local time
    "UPDATE meetings
        SET title = 'Meeting ' || strftime('%Y-%m-%d %H:%M', created_at, 'unixepoch', 'localtime')
      WHERE length(title) = 18
        AND title GLOB 'Meeting [0-9]*'
        AND CAST(substr(title, 9) AS INTEGER) = created_at;",
    // 5: optional goals/agenda the user types before a meeting, used as context for live hints
    "ALTER TABLE meetings ADD COLUMN agenda TEXT NOT NULL DEFAULT '';",
    // 6: a second audio track (the other participants, from system audio) and which track a segment came from
    "ALTER TABLE meetings ADD COLUMN has_system_audio INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE transcript_segments ADD COLUMN source TEXT NOT NULL DEFAULT 'mic';",
    // 7: which model wrote the summary (the summary text itself has been a column since migration 1)
    "ALTER TABLE meetings ADD COLUMN summary_model TEXT NOT NULL DEFAULT '';",
    // 8: who chose the title: 'default' (the date placeholder), 'model' (written by the assistant)
    //    or 'user'. Only the first two may be replaced automatically.
    "ALTER TABLE meetings ADD COLUMN title_source TEXT NOT NULL DEFAULT 'default';
     UPDATE meetings SET title_source = 'user'
      WHERE NOT (title GLOB 'Meeting [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9]');",
    // 9: small app settings that must survive restarts (key/value)
    "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    // 10: full-text search over titles, notes and transcript lines (SQLite FTS5, external content so
    //     the text is stored once; triggers keep the indexes in step, including cascaded deletes)
    "CREATE VIRTUAL TABLE fts_meetings USING fts5(title, summary, content='meetings', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
     CREATE TRIGGER fts_meetings_ai AFTER INSERT ON meetings BEGIN
        INSERT INTO fts_meetings(rowid, title, summary) VALUES (new.id, new.title, new.summary);
     END;
     CREATE TRIGGER fts_meetings_ad AFTER DELETE ON meetings BEGIN
        INSERT INTO fts_meetings(fts_meetings, rowid, title, summary) VALUES ('delete', old.id, old.title, old.summary);
     END;
     CREATE TRIGGER fts_meetings_au AFTER UPDATE OF title, summary ON meetings BEGIN
        INSERT INTO fts_meetings(fts_meetings, rowid, title, summary) VALUES ('delete', old.id, old.title, old.summary);
        INSERT INTO fts_meetings(rowid, title, summary) VALUES (new.id, new.title, new.summary);
     END;
     CREATE VIRTUAL TABLE fts_segments USING fts5(text, content='transcript_segments', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
     CREATE TRIGGER fts_segments_ai AFTER INSERT ON transcript_segments BEGIN
        INSERT INTO fts_segments(rowid, text) VALUES (new.id, new.text);
     END;
     CREATE TRIGGER fts_segments_ad AFTER DELETE ON transcript_segments BEGIN
        INSERT INTO fts_segments(fts_segments, rowid, text) VALUES ('delete', old.id, old.text);
     END;
     INSERT INTO fts_meetings(fts_meetings) VALUES ('rebuild');
     INSERT INTO fts_segments(fts_segments) VALUES ('rebuild');",
    // 11: a readable placeholder title, "Meeting on Sun 22 Nov, 3:45 PM", instead of "Meeting 2026-11-22 15:45".
    //     Only titles nobody has changed ('default') and that still have the old date format are rewritten.
    human_title_sql!(
        "UPDATE meetings SET title = ",
        "created_at",
        " WHERE title_source = 'default' AND title GLOB 'Meeting [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9] [0-9][0-9]:[0-9][0-9]';"
    ),
    // 12: who spoke (0-based speaker number, from speaker labels); null = not known.
    "ALTER TABLE transcript_segments ADD COLUMN speaker INTEGER;",
    // 13: names the person gave to speakers of one meeting ("Speaker 2" is Priya). Only for that meeting.
    "CREATE TABLE speaker_names (
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        speaker    INTEGER NOT NULL,
        name       TEXT    NOT NULL,
        PRIMARY KEY (meeting_id, speaker)
     );",
    // 14: remembered voices (People), only filled when the person turns that on. `people` and `voice_samples` are the
    //     people they chose to remember and the fingerprints of their voices; `meeting_voices` is the fingerprint of
    //     each speaker of a meeting (kept because the audio is deleted once the transcript is ready);
    //     `voice_dismissals` are suggestions the person said no to. Deleting a person or a meeting removes theirs.
    "CREATE TABLE people (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        name       TEXT    NOT NULL,
        created_at INTEGER NOT NULL
     );
     CREATE TABLE voice_samples (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        person_id  INTEGER NOT NULL REFERENCES people(id) ON DELETE CASCADE,
        embedding  BLOB    NOT NULL,
        seconds    REAL    NOT NULL,
        meeting_id INTEGER,
        created_at INTEGER NOT NULL
     );
     CREATE TABLE meeting_voices (
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        speaker    INTEGER NOT NULL,
        embedding  BLOB    NOT NULL,
        seconds    REAL    NOT NULL,
        PRIMARY KEY (meeting_id, speaker)
     );
     CREATE TABLE voice_dismissals (
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        speaker    INTEGER NOT NULL,
        person_id  INTEGER NOT NULL REFERENCES people(id) ON DELETE CASCADE,
        PRIMARY KEY (meeting_id, speaker, person_id)
     );",
    // 15: tracks of work, found automatically across meetings (see `crate::tracks`). `track_segments` are topic
    //     stretches of a meeting (in a track, or a candidate that may become one); `track_actions` are action items.
    "CREATE TABLE tracks (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        name        TEXT    NOT NULL,
        name_source TEXT    NOT NULL DEFAULT 'auto',
        summary     TEXT    NOT NULL DEFAULT '',
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
     );
     CREATE TABLE track_segments (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        track_id      INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
        meeting_id    INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        start_ms      INTEGER NOT NULL,
        end_ms        INTEGER NOT NULL,
        excerpt       TEXT    NOT NULL,
        words         INTEGER NOT NULL,
        state         TEXT    NOT NULL,
        rejected_from INTEGER
     );
     CREATE INDEX track_segments_meeting ON track_segments(meeting_id);
     CREATE INDEX track_segments_track ON track_segments(track_id);
     CREATE TABLE track_actions (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        track_id    INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
        meeting_id  INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        text        TEXT    NOT NULL,
        done        INTEGER NOT NULL DEFAULT 0,
        closed_hint TEXT    NOT NULL DEFAULT '',
        created_at  INTEGER NOT NULL
     );
     CREATE INDEX track_actions_track ON track_actions(track_id);",
    // 16: status on demand. Who asked for an action, who owns it and when it is due (found from the words, see
    //     `tracks::commitments`); each track's priority (`none`, `now`, `next`, `later`: set by the person, only ever
    //     suggested by the app) and its fixed-shape status line.
    "ALTER TABLE track_actions ADD COLUMN owner  TEXT NOT NULL DEFAULT '';
     ALTER TABLE track_actions ADD COLUMN asker  TEXT NOT NULL DEFAULT '';
     ALTER TABLE track_actions ADD COLUMN due_at INTEGER;
     ALTER TABLE tracks ADD COLUMN priority TEXT NOT NULL DEFAULT 'none';
     ALTER TABLE tracks ADD COLUMN status   TEXT NOT NULL DEFAULT '';",
    // 17: what live assist said during a meeting (hints, and changes in the "now discussing" list), kept so it can be
    //     read again afterwards.
    "CREATE TABLE assist_log (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        kind       TEXT    NOT NULL,
        trigger    TEXT    NOT NULL DEFAULT '',
        text       TEXT    NOT NULL,
        items      TEXT    NOT NULL DEFAULT '[]',
        created_at INTEGER NOT NULL
     );
     CREATE INDEX assist_log_meeting ON assist_log(meeting_id);",
    // 18: action items the person changed by hand. `hold` 1 = text edited (survives filing the meeting again), 2 = removed
    //     (hidden everywhere, and not made again); `orig_text` is what the notes said, so the same item is not added twice.
    "ALTER TABLE track_actions ADD COLUMN hold INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE track_actions ADD COLUMN orig_text TEXT NOT NULL DEFAULT '';",
    // 19: stars, one category and any number of labels on a meeting, all set by the person.
    "ALTER TABLE meetings ADD COLUMN starred  INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE meetings ADD COLUMN category TEXT    NOT NULL DEFAULT '';
     CREATE TABLE meeting_labels (
        meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
        label      TEXT    NOT NULL,
        PRIMARY KEY (meeting_id, label)
     );
     CREATE INDEX meeting_labels_label ON meeting_labels(label);",
    // 20: a track the person makes by hand has a description of what it is about (used to find relevant meetings).
    "ALTER TABLE tracks ADD COLUMN description TEXT NOT NULL DEFAULT '';",
    // 21: a stretch the person put in a track themselves (from "Find related meetings") is `pinned`: filing the meeting
    //     again leaves it where it is.
    "ALTER TABLE track_segments ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;",
    // 22: the conversation with Meetesh ("Chat"): one saved thread, each answer keeps the places it was based on (json).
    "CREATE TABLE chat_messages (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        role       TEXT    NOT NULL CHECK (role IN ('user', 'assistant')),
        text       TEXT    NOT NULL,
        sources    TEXT    NOT NULL DEFAULT '[]',
        created_at INTEGER NOT NULL
     );",
    // 23: the order of threads inside a Now / Next / Later column (set by dragging on Home; lower comes first).
    "ALTER TABLE tracks ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;",
    // 24: phones paired with the laptop (phone companion); only a hash of each device key is kept.
    "CREATE TABLE paired_devices (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        name       TEXT    NOT NULL,
        key_hash   TEXT    NOT NULL UNIQUE,
        created_at INTEGER NOT NULL,
        last_seen  INTEGER NOT NULL DEFAULT 0,
        revoked    INTEGER NOT NULL DEFAULT 0
     );",
    // 25: an English translation of each transcript line (written on request; empty = not translated)
    "ALTER TABLE transcript_segments ADD COLUMN translation TEXT NOT NULL DEFAULT '';",
    // 26: which audio frames of a phone's listening session the laptop holds (phone companion, phase 3)
    "CREATE TABLE phone_frames (
        device_id INTEGER NOT NULL REFERENCES paired_devices(id) ON DELETE CASCADE,
        session   TEXT    NOT NULL,
        ranges    TEXT    NOT NULL,
        PRIMARY KEY (device_id, session)
     );",
    // 27: late frames saved on the laptop that no meeting has been made from yet
    "CREATE TABLE phone_late (
        device_id INTEGER NOT NULL REFERENCES paired_devices(id) ON DELETE CASCADE,
        session   TEXT    NOT NULL,
        ranges    TEXT    NOT NULL,
        PRIMARY KEY (device_id, session)
     );",
    // 28: which phone frames a meeting recorded with the phone as its microphone covers (phase 3b of the phone design)
    "CREATE TABLE meeting_phone_source (
        meeting_id    INTEGER PRIMARY KEY REFERENCES meetings(id) ON DELETE CASCADE,
        device_id     INTEGER NOT NULL,
        session       TEXT    NOT NULL,
        first_seq     INTEGER NOT NULL,
        clock_base_ms INTEGER NOT NULL,
        last_seq      INTEGER
     );",
];

/// Values of `Meeting::title_source`.
pub mod title_source {
    pub const DEFAULT: &str = "default";
    pub const MODEL: &str = "model";
    pub const USER: &str = "user";
}

/// `recording`: audio is being captured. `stopped`: finished normally.
/// `recovered`: the app died mid-recording; audio on disk was kept.
pub mod status {
    pub const RECORDING: &str = "recording";
    pub const STOPPED: &str = "stopped";
    pub const RECOVERED: &str = "recovered";
}

/// Longest name given to a speaker (or a remembered person).
pub const MAX_SPEAKER_NAME_CHARS: usize = 60;

/// A name as it is kept: whitespace collapsed, no control characters, not too long. Empty stays empty.
pub(crate) fn clean_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().any(char::is_control) {
        return Err(Error::Other("A name cannot contain control characters".into()));
    }
    if name.chars().count() > MAX_SPEAKER_NAME_CHARS {
        return Err(Error::Other(format!("A name can be at most {MAX_SPEAKER_NAME_CHARS} characters")));
    }
    Ok(name)
}

const COLS: &str = "id, title, created_at, summary, status, duration_ms, audio_dir, transcript_model, agenda, has_system_audio, summary_model, title_source, starred, category, (SELECT group_concat(label, char(31)) FROM meeting_labels WHERE meeting_id = meetings.id)";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Meeting {
    pub id: i64,
    pub title: String,
    pub created_at: i64,
    pub summary: String,
    pub status: String,
    pub duration_ms: i64,
    pub audio_dir: String,
    /// Manifest id of the model that produced the transcript ("" if none yet).
    pub transcript_model: String,
    /// Goals or agenda typed by the user; context for live hints.
    pub agenda: String,
    /// True when the other participants' audio (system audio) was recorded as a second track,
    /// in `audio_dir/system`.
    pub has_system_audio: bool,
    /// Manifest id of the model that wrote `summary` ("" if none yet).
    pub summary_model: String,
    /// Who chose the title: "default" (date placeholder), "model" or "user". See `title_source`.
    pub title_source: String,
    /// Starred by the person.
    pub starred: bool,
    /// One category chosen by the person ("" = none): Stand-up, 1:1, ... or their own.
    pub category: String,
    /// Labels chosen by the person, alphabetical.
    pub labels: Vec<String>,
}

mod meta;
pub use chat::ChatEntry;
pub use meta::STARTER_CATEGORIES;
mod people;
pub use people::{PersonInfo, Suggestion, MAX_SAMPLES_PER_PERSON};
mod search;
mod tracks;
mod assist_log;
mod chat;
mod devices;
pub use devices::{plan_late_stretch, Device, PhoneSource};
mod speakers;
pub use speakers::{MeetingSpeaker, NamedSpeaker, SpeakerMeeting, OTHERS_KEY};
mod facets;
pub use facets::{suggest_category, CategorySuggestion, MeetingFacets};
mod profile;
pub use profile::Profile;
pub use assist_log::{AssistEntry, kind as assist_kind};
pub use tracks::{seg_state, Track, TrackAction, TrackDetail, TrackSegment};
pub use search::{Match, MatchKind, SearchResult, HIT_END, HIT_START};

pub struct Db {
    conn: Connection,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn version_of(conn: &Connection) -> Result<u32> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

impl Db {
    /// Open (or create) a database file and bring it to the latest schema. A file already used by a newer
    /// version is refused before anything is written to it: this build does not know what its tables mean.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        let (found, known) = (version_of(&conn)? as usize, MIGRATIONS.len());
        if found > known {
            return Err(Error::NewerDatabase { found, known });
        }
        // WAL: crash-safe, readers don't block the writer (NFR-09).
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    /// Open an existing database for reading only: nothing is created, changed or migrated, so another program
    /// (the MCP server) can look while the app writes. Fails if the file is missing or from a newer/older schema
    /// than this build knows.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        let db = Db { conn };
        let v = db.schema_version()? as usize;
        if v != MIGRATIONS.len() {
            return Err(Error::Other(format!("Meetesh's database is at version {v}, this build expects {}. Open the Meetesh app once (or update it).", MIGRATIONS.len())));
        }
        Ok(db)
    }

    /// Run a long read on a connection of its own, so nothing else that needs the database waits for it (the app shares
    /// one connection behind a lock). `f` sees the database as it was when it began, whatever is changed meanwhile, and
    /// cannot write.
    pub fn read_apart<T>(path: impl AsRef<Path>, f: impl FnOnce(&Db) -> Result<T>) -> Result<T> {
        let db = Self::open_read_only(path)?;
        let _snapshot = db.conn.unchecked_transaction()?; // only reads: dropping it ends it
        f(&db)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Db { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn schema_version(&self) -> Result<u32> {
        version_of(&self.conn)
    }

    fn migrate(&self) -> Result<()> {
        let current = self.schema_version()? as usize;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as u32)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Create a meeting. An empty title becomes "Meeting YYYY-MM-DD HH:MM" in local time.
    pub fn create_meeting(&self, title: Option<&str>) -> Result<Meeting> {
        let ts = now();
        let given = title.is_some_and(|t| !t.trim().is_empty());
        let title = match title.map(str::trim) {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => self.conn.query_row(
                human_title_sql!("SELECT ", "?1", ""),
                params![ts],
                |r| r.get::<_, String>(0),
            )?,
        };
        let source = if given { title_source::USER } else { title_source::DEFAULT };
        self.conn.execute(
            "INSERT INTO meetings (title, created_at, title_source) VALUES (?1, ?2, ?3)",
            params![title, ts, source],
        )?;
        self.get_meeting(self.conn.last_insert_rowid())
    }

    pub fn get_meeting(&self, id: i64) -> Result<Meeting> {
        self.conn
            .query_row(
                &format!("SELECT {COLS} FROM meetings WHERE id = ?1"),
                params![id],
                row_to_meeting,
            )
            .optional()?
            .ok_or(Error::NotFound(id))
    }

    /// Newest first.
    pub fn list_meetings(&self) -> Result<Vec<Meeting>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {COLS} FROM meetings ORDER BY id DESC"))?;
        let rows = stmt.query_map([], row_to_meeting)?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn rename_meeting(&self, id: i64, title: &str) -> Result<Meeting> {
        let n = self
            .conn
            .execute("UPDATE meetings SET title = ?1, title_source = ?2 WHERE id = ?3", params![title, title_source::USER, id])?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    /// Set a title written by the assistant. A title the user chose is never replaced: returns
    /// `Ok(None)` and changes nothing in that case (decided in one statement, so a rename that
    /// happens at the same moment wins).
    pub fn set_model_title(&self, id: i64, title: &str) -> Result<Option<Meeting>> {
        let title = title.trim();
        if title.is_empty() {
            return Ok(None);
        }
        let n = self.conn.execute(
            "UPDATE meetings SET title = ?1, title_source = ?2 WHERE id = ?3 AND title_source != ?4",
            params![title, title_source::MODEL, id, title_source::USER],
        )?;
        if n == 0 {
            self.get_meeting(id)?; // NotFound if there is no such meeting
            return Ok(None);
        }
        Ok(Some(self.get_meeting(id)?))
    }

    /// Replace the whole transcript (used after transcribing a finished recording).
    pub fn replace_transcript(&self, id: i64, model_id: &str, segments: &[TranscriptSegment]) -> Result<()> {
        self.get_meeting(id)?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM transcript_segments WHERE meeting_id = ?1", params![id])?;
        // The numbered speakers are drawn again by the next "Tell the speakers apart", so their names go. The name of
        // "Others" does not depend on numbering: it stays when the new transcript still has lines from the other side.
        let keeps_others = segments.iter().any(|s| s.source == Source::System && s.speaker.is_none());
        tx.execute(
            "DELETE FROM speaker_names WHERE meeting_id = ?1 AND NOT (?2 AND speaker = ?3)",
            params![id, keeps_others, speakers::OTHERS_KEY],
        )?;
        tx.execute("DELETE FROM meeting_voices WHERE meeting_id = ?1", params![id])?;
        tx.execute("DELETE FROM voice_dismissals WHERE meeting_id = ?1", params![id])?;
        for s in segments {
            tx.execute(
                "INSERT INTO transcript_segments (meeting_id, start_ms, end_ms, text, source, speaker) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, s.start_ms, s.end_ms, s.text, s.source.as_str(), s.speaker],
            )?;
        }
        tx.execute("UPDATE meetings SET transcript_model = ?1 WHERE id = ?2", params![model_id, id])?;
        tx.commit()?;
        Ok(())
    }

    /// Append one segment (live transcription).
    pub fn append_transcript_segment(&self, id: i64, model_id: &str, s: &TranscriptSegment) -> Result<()> {
        self.append_transcript_segments(id, model_id, std::slice::from_ref(s))
    }

    /// Append several segments: all of them or, on an error, none.
    pub fn append_transcript_segments(&self, id: i64, model_id: &str, segments: &[TranscriptSegment]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for s in segments {
            tx.execute(
                "INSERT INTO transcript_segments (meeting_id, start_ms, end_ms, text, source, speaker) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, s.start_ms, s.end_ms, s.text, s.source.as_str(), s.speaker],
            )?;
        }
        tx.execute("UPDATE meetings SET transcript_model = ?1 WHERE id = ?2", params![model_id, id])?;
        tx.commit()?;
        Ok(())
    }

    /// Add lines found later (sound that reached the laptop late) to a transcript, leaving out repeats of lines it
    /// already has. They fall into place by time when the transcript is read. Returns how many were added.
    pub fn add_late_lines(&self, id: i64, segments: Vec<TranscriptSegment>) -> Result<usize> {
        let fresh = crate::asr::run::lines_not_yet_in(&self.get_transcript(id)?, segments);
        let tx = self.conn.unchecked_transaction()?;
        for s in &fresh {
            tx.execute(
                "INSERT INTO transcript_segments (meeting_id, start_ms, end_ms, text, source, speaker) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, s.start_ms, s.end_ms, s.text, s.source.as_str(), s.speaker],
            )?;
        }
        tx.commit()?;
        Ok(fresh.len())
    }

    pub fn get_transcript(&self, id: i64) -> Result<Vec<TranscriptSegment>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.start_ms, s.end_ms, s.text, s.source, s.speaker, n.name, s.translation
               FROM transcript_segments s
               LEFT JOIN speaker_names n ON n.meeting_id = s.meeting_id
                AND n.speaker = COALESCE(s.speaker, CASE WHEN s.source = 'system' THEN 200 END)
              WHERE s.meeting_id = ?1 ORDER BY s.start_ms, s.id",
        )?;
        let rows = stmt.query_map(params![id], |r| {
            let mut s = TranscriptSegment::new(r.get(0)?, r.get(1)?, r.get::<_, String>(2)?).from_source(Source::parse(&r.get::<_, String>(3)?));
            s.speaker = r.get::<_, Option<i64>>(4)?.and_then(|n| u8::try_from(n).ok());
            s.speaker_name = r.get(5)?;
            s.translation = Some(r.get::<_, String>(6)?).filter(|t| !t.is_empty());
            Ok(s)
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Lines of a meeting's transcript (row id and text, in order) that have no English translation yet.
    pub fn untranslated_lines(&self, meeting_id: i64) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare("SELECT id, text FROM transcript_segments WHERE meeting_id = ?1 AND translation = '' ORDER BY start_ms, id")?;
        let rows = stmt.query_map(params![meeting_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    /// Keep the English translation of one transcript line (`translation` empty clears it).
    pub fn set_line_translation(&self, line_id: i64, translation: &str) -> Result<()> {
        self.conn.execute("UPDATE transcript_segments SET translation = ?1 WHERE id = ?2", params![translation.trim(), line_id])?;
        Ok(())
    }

    /// Remove every translation of a meeting (to translate it again).
    pub fn clear_translations(&self, meeting_id: i64) -> Result<()> {
        self.conn.execute("UPDATE transcript_segments SET translation = '' WHERE meeting_id = ?1", params![meeting_id])?;
        Ok(())
    }

    /// Speakers that now have a name but that the notes still call by the old "Speaker N" label (the notes were
    /// written before the name was given). Returns those labels ("Speaker 2"), in order. Empty when the notes use
    /// the names, there are no notes, or nothing was named. The notes are never changed by this.
    pub fn notes_with_old_speaker_names(&self, id: i64) -> Result<Vec<String>> {
        let summary = self.get_meeting(id)?.summary;
        if summary.is_empty() {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare("SELECT speaker FROM speaker_names WHERE meeting_id = ?1 ORDER BY speaker")?;
        let speakers: Vec<i64> = stmt.query_map(params![id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        let mut out = Vec::new();
        for n in speakers {
            let label = format!("Speaker {}", n + 1);
            // "Speaker 2" counts, "Speaker 20" does not.
            let found = summary.match_indices(&label).any(|(i, _)| !summary[i + label.len()..].starts_with(|c: char| c.is_ascii_digit()));
            if found {
                out.push(label);
            }
        }
        Ok(out)
    }

    /// Store who spoke each line of the transcript, in the order `get_transcript` returns them. Refuses if the
    /// transcript is not the one the labels were worked out for (a re-transcription replaced it meanwhile).
    pub fn set_speakers(&self, id: i64, labels: &[Option<u8>]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let ids: Vec<i64> = {
            let mut stmt = tx.prepare("SELECT id FROM transcript_segments WHERE meeting_id = ?1 ORDER BY start_ms, id")?;
            let rows = stmt.query_map(params![id], |r| r.get(0))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        if ids.len() != labels.len() {
            return Err(Error::Other("The transcript changed while speakers were being worked out; run it again".into()));
        }
        for (row, label) in ids.iter().zip(labels) {
            tx.execute("UPDATE transcript_segments SET speaker = ?1 WHERE id = ?2", params![label, row])?;
        }
        // Working the speakers out again may number them differently, so old names would land on the wrong people.
        tx.execute("DELETE FROM speaker_names WHERE meeting_id = ?1", params![id])?;
        // the fingerprints and dismissed suggestions are about the old numbering too
        tx.execute("DELETE FROM meeting_voices WHERE meeting_id = ?1", params![id])?;
        tx.execute("DELETE FROM voice_dismissals WHERE meeting_id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Name a speaker of this meeting ("Speaker 2" becomes "Priya"). An empty name goes back to "Speaker 2".
    /// Names belong to one meeting; nothing is remembered about the voice.
    pub fn set_speaker_name(&self, id: i64, speaker: u8, name: &str) -> Result<()> {
        self.get_meeting(id)?;
        if usize::from(speaker) >= crate::diarize::MAX_SPEAKERS && speaker != OTHERS_KEY {
            return Err(Error::Other("There is no such speaker".into()));
        }
        let name = clean_name(name)?;
        // A first name for "Speaker N": the notes written before it say "Speaker N", so they follow.
        if !name.is_empty() && speaker != OTHERS_KEY {
            let had: bool = self.conn.query_row("SELECT 1 FROM speaker_names WHERE meeting_id = ?1 AND speaker = ?2", params![id, speaker], |_| Ok(true)).unwrap_or(false);
            if !had {
                let notes = self.get_meeting(id)?.summary;
                let fixed = speakers::replace_speaker_label(&notes, speaker, &name);
                if fixed != notes {
                    self.conn.execute("UPDATE meetings SET summary = ?1 WHERE id = ?2", params![fixed, id])?;
                }
                // The thread pages keep this meeting's action items and excerpts, which say "Speaker N" too.
                self.rename_speaker_in_threads(id, speaker, &name)?;
            }
        }
        if name.is_empty() {
            self.conn.execute("DELETE FROM speaker_names WHERE meeting_id = ?1 AND speaker = ?2", params![id, speaker])?;
        } else {
            self.conn.execute(
                "INSERT INTO speaker_names (meeting_id, speaker, name) VALUES (?1, ?2, ?3)
                 ON CONFLICT(meeting_id, speaker) DO UPDATE SET name = excluded.name",
                params![id, speaker, name],
            )?;
        }
        Ok(())
    }

    /// Record that the other participants' audio was captured as a second track (on the same
    /// clock as the microphone).
    pub fn set_system_audio(&self, id: i64) -> Result<Meeting> {
        let n = self.conn.execute("UPDATE meetings SET has_system_audio = 1 WHERE id = ?1", params![id])?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    /// Save the meeting notes (Markdown) and which model wrote them. An empty `summary` clears them.
    pub fn set_summary(&self, id: i64, summary: &str, model_id: &str) -> Result<Meeting> {
        let n = self.conn.execute(
            "UPDATE meetings SET summary = ?1, summary_model = ?2 WHERE id = ?3",
            params![summary, if summary.is_empty() { "" } else { model_id }, id],
        )?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    /// A unix timestamp as "YYYY-MM-DD HH:MM" in the computer's local time.
    pub fn local_time(&self, ts: i64) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT strftime('%Y-%m-%d %H:%M', ?1, 'unixepoch', 'localtime')",
            params![ts],
            |r| r.get(0),
        )?)
    }

    /// The day of a unix timestamp for people: "Mon 16 Nov" (with the year when it is not this year).
    pub fn day_label(&self, ts: i64) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT substr('SunMonTueWedThuFriSat', CAST(strftime('%w', ?1, 'unixepoch', 'localtime') AS INTEGER) * 3 + 1, 3) || ' ' ||
                    CAST(strftime('%d', ?1, 'unixepoch', 'localtime') AS INTEGER) || ' ' ||
                    substr('JanFebMarAprMayJunJulAugSepOctNovDec', (CAST(strftime('%m', ?1, 'unixepoch', 'localtime') AS INTEGER) - 1) * 3 + 1, 3) ||
                    CASE WHEN strftime('%Y', ?1, 'unixepoch', 'localtime') = strftime('%Y', 'now', 'localtime') THEN ''
                         ELSE ' ' || strftime('%Y', ?1, 'unixepoch', 'localtime') END",
            params![ts],
            |r| r.get(0),
        )?)
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn set_agenda(&self, id: i64, agenda: &str) -> Result<Meeting> {
        let n = self.conn.execute("UPDATE meetings SET agenda = ?1 WHERE id = ?2", params![agenda, id])?;
        if n == 0 {
            return Err(Error::NotFound(id));
        }
        self.get_meeting(id)
    }

    /// The audio of this meeting has been deleted: forget where it was. Everything else stays.
    pub fn clear_audio_dir(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE meetings SET audio_dir = '' WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Deletes the meeting and its audio files (NFR-02).
    pub fn delete_meeting(&self, id: i64) -> Result<()> {
        let m = self.get_meeting(id)?;
        self.conn.execute("DELETE FROM meetings WHERE id = ?1", params![id])?;
        if !m.audio_dir.is_empty() {
            let _ = std::fs::remove_dir_all(&m.audio_dir);
        }
        Ok(())
    }

    /// Delete several meetings (all or none in the database; the audio folders are removed once the rows are gone).
    pub fn delete_meetings(&self, ids: &[i64]) -> Result<()> {
        let mut dirs = vec![];
        for id in ids {
            dirs.push(self.get_meeting(*id)?.audio_dir); // an unknown id stops everything before anything is deleted
        }
        let tx = self.conn.unchecked_transaction()?;
        for id in ids {
            self.conn.execute("DELETE FROM meetings WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        for d in dirs.into_iter().filter(|d| !d.is_empty()) {
            let _ = std::fs::remove_dir_all(d);
        }
        Ok(())
    }

    /// Create a new meeting already in `recording` state.
    pub fn start_recording_meeting(&self, title: Option<&str>, recordings_root: &Path) -> Result<Meeting> {
        let m = self.create_meeting(title)?;
        self.begin_recording(m.id, recordings_root)
    }

    /// Put an existing meeting into `recording` state with audio directory `<root>/<id>`.
    /// One recording per meeting for now: refuses if audio already exists (it would be overwritten).
    pub fn begin_recording(&self, id: i64, recordings_root: &Path) -> Result<Meeting> {
        let m = self.get_meeting(id)?;
        if m.status == status::RECORDING {
            return Err(Error::Other("This meeting is already being recorded".into()));
        }
        let dir = recordings_root.join(id.to_string());
        if !crate::audio::wav::list_segments(&dir)?.is_empty() {
            return Err(Error::Other("This meeting already has a recording. Start a new meeting instead.".into()));
        }
        std::fs::create_dir_all(&dir)?;
        self.conn.execute(
            "UPDATE meetings SET status = ?1, audio_dir = ?2 WHERE id = ?3",
            params![status::RECORDING, dir.to_string_lossy(), id],
        )?;
        self.get_meeting(id)
    }

    /// Carry on recording a finished meeting (the person pressed Stop by mistake). Its transcript and audio
    /// stay; new audio is added after the existing segments. Returns the meeting with its old duration, which
    /// is where the new part starts. If the audio was already deleted the meeting continues with new audio only.
    /// A meeting for an audio file brought in from elsewhere: it is "recording" (so a crash leaves it recoverable, not
    /// half finished) until `finish_recording`. Decode the file between the two calls, never while holding the
    /// database lock for long (see `crate::audio::import`).
    pub fn start_import(&self, title: &str, recordings_root: &Path) -> Result<Meeting> {
        let m = self.create_meeting(Some(title))?;
        self.begin_recording(m.id, recordings_root)
    }

    pub fn resume_recording(&self, id: i64, recordings_root: &Path) -> Result<Meeting> {
        let m = self.get_meeting(id)?;
        if m.status != status::STOPPED && m.status != status::RECOVERED {
            return Err(Error::Other("Only a finished meeting can be continued".into()));
        }
        let dir = if m.audio_dir.is_empty() { recordings_root.join(id.to_string()) } else { PathBuf::from(&m.audio_dir) };
        std::fs::create_dir_all(&dir)?;
        self.conn.execute(
            "UPDATE meetings SET status = ?1, audio_dir = ?2 WHERE id = ?3",
            params![status::RECORDING, dir.to_string_lossy(), id],
        )?;
        self.get_meeting(id)
    }

    /// Abort a recording that failed to start: remove the meeting and anything written.
    pub fn abort_recording(&self, id: i64) -> Result<()> {
        self.delete_meeting(id)
    }

    /// Mark a recording finished and store its duration.
    pub fn finish_recording(&self, id: i64, duration_ms: i64) -> Result<Meeting> {
        self.conn.execute(
            "UPDATE meetings SET status = ?1, duration_ms = ?2 WHERE id = ?3",
            params![status::STOPPED, duration_ms, id],
        )?;
        self.get_meeting(id)
    }

    /// Call on launch: any meeting still `recording` was interrupted. Keep its audio, compute the
    /// duration from what reached disk, and mark it `recovered`.
    pub fn recover_interrupted(&self) -> Result<Vec<Meeting>> {
        let stuck: Vec<Meeting> = self
            .list_meetings()?
            .into_iter()
            .filter(|m| m.status == status::RECORDING)
            .collect();
        let mut out = vec![];
        for m in stuck {
            let ms = crate::audio::wav::duration_ms(Path::new(&m.audio_dir)).unwrap_or(0) as i64;
            if ms == 0 {
                // Nothing reached disk: an empty shell, not a meeting worth keeping.
                self.delete_meeting(m.id)?;
                continue;
            }
            self.conn.execute(
                "UPDATE meetings SET status = ?1, duration_ms = ?2 WHERE id = ?3",
                params![status::RECOVERED, ms, m.id],
            )?;
            out.push(self.get_meeting(m.id)?);
        }
        Ok(out)
    }
}

fn row_to_meeting(r: &rusqlite::Row<'_>) -> rusqlite::Result<Meeting> {
    Ok(Meeting {
        id: r.get(0)?,
        title: r.get(1)?,
        created_at: r.get(2)?,
        summary: r.get(3)?,
        status: r.get(4)?,
        duration_ms: r.get(5)?,
        audio_dir: r.get(6)?,
        transcript_model: r.get(7)?,
        agenda: r.get(8)?,
        has_system_audio: r.get::<_, i64>(9)? != 0,
        summary_model: r.get(10)?,
        title_source: r.get(11)?,
        starred: r.get::<_, i64>(12)? != 0,
        category: r.get(13)?,
        labels: {
            let mut l: Vec<String> = r.get::<_, Option<String>>(14)?.map(|j| j.split('\u{1f}').map(String::from).collect()).unwrap_or_default();
            l.sort_by_key(|x| x.to_lowercase());
            l
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_are_kept_beside_the_original_and_cleared_on_request() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("t")).unwrap();
        db.replace_transcript(m.id, "x", &[TranscriptSegment::new(0, 1000, "नमस्ते"), TranscriptSegment::new(1000, 2000, "Okay")]).unwrap();
        let lines = db.untranslated_lines(m.id).unwrap();
        assert_eq!(lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["नमस्ते", "Okay"]);
        db.set_line_translation(lines[0].0, "  Hello ").unwrap();
        let t = db.get_transcript(m.id).unwrap();
        assert_eq!((t[0].text.as_str(), t[0].translation.as_deref()), ("नमस्ते", Some("Hello")), "the original stays");
        assert_eq!(t[1].translation, None);
        assert_eq!(db.untranslated_lines(m.id).unwrap().len(), 1);
        db.clear_translations(m.id).unwrap();
        assert!(db.get_transcript(m.id).unwrap().iter().all(|s| s.translation.is_none()));
        // Transcribing again replaces the lines, so old translations never stick to new text.
        db.set_line_translation(db.untranslated_lines(m.id).unwrap()[0].0, "Hello").unwrap();
        db.replace_transcript(m.id, "y", &[TranscriptSegment::new(0, 1000, "नमस्कार")]).unwrap();
        assert_eq!(db.get_transcript(m.id).unwrap()[0].translation, None);
    }

    #[test]
    fn notes_that_say_speaker_n_for_a_named_speaker_are_noticed() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        assert!(db.notes_with_old_speaker_names(m.id).unwrap().is_empty(), "no notes yet");
        // Naming a speaker rewrites the label in the notes that exist (see db::speakers), so nothing is left to notice.
        db.set_summary(m.id, "## Summary\nSpeaker 2 will send the draft. Speaker 20 agreed.", "x").unwrap();
        db.set_speaker_name(m.id, 1, "Priya").unwrap();
        assert!(db.notes_with_old_speaker_names(m.id).unwrap().is_empty());
        assert!(db.get_meeting(m.id).unwrap().summary.contains("Priya will send"));
        // Notes written later by the model may still use the old label: that is noticed, never changed by the check.
        db.set_summary(m.id, "## Summary\nSpeaker 2 will send the draft. Speaker 20 agreed.", "x").unwrap();
        db.set_speaker_name(m.id, 2, "Dan").unwrap();
        assert_eq!(db.notes_with_old_speaker_names(m.id).unwrap(), ["Speaker 2"], "Speaker 3 is not in the notes; Speaker 20 is not Speaker 2");
        db.set_summary(m.id, "## Summary\nPriya will send the draft.", "x").unwrap();
        assert!(db.notes_with_old_speaker_names(m.id).unwrap().is_empty());
    }

    #[test]
    fn naming_a_speaker_also_fixes_that_meetings_thread_actions_and_excerpts() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        let other = db.create_meeting(Some("Other call")).unwrap();
        let t = db.create_track("Renewal", true).unwrap();
        let a = db.add_track_action(Some(t), m.id, "Speaker 2 to send the invoice").unwrap();
        db.set_action_details(a, "Speaker 2", "Speaker 1", None).unwrap();
        let b = db.add_track_action(Some(t), other.id, "Speaker 2 to call the vendor").unwrap();
        db.add_track_segment(Some(t), m.id, 0, 1_000, "Speaker 2: I will send it. Speaker 20 agreed.", 9, "assigned").unwrap();
        db.set_speaker_name(m.id, 1, "Priya").unwrap();
        let acts = db.track_actions_open(t).unwrap();
        let mine = acts.iter().find(|x| x.id == a).unwrap();
        assert_eq!((mine.text.as_str(), mine.owner.as_str(), mine.asker.as_str()), ("Priya to send the invoice", "Priya", "Speaker 1"));
        assert_eq!(acts.iter().find(|x| x.id == b).unwrap().text, "Speaker 2 to call the vendor", "another meeting's Speaker 2 is someone else");
        let seg = db.track_segments_of_meeting(m.id).unwrap();
        assert_eq!(seg[0].excerpt, "Priya: I will send it. Speaker 20 agreed.");
    }

    #[test]
    fn speakers_are_stored_per_line_and_a_new_transcript_starts_without_them() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        let segs = [
            TranscriptSegment::new(0, 1_000, "a").from_source(Source::System),
            TranscriptSegment::new(1_000, 2_000, "b").from_source(Source::System),
            TranscriptSegment::new(2_000, 3_000, "c"),
        ];
        db.replace_transcript(m.id, "whisper-base.en", &segs).unwrap();
        assert!(db.get_transcript(m.id).unwrap().iter().all(|s| s.speaker.is_none()));
        db.set_speakers(m.id, &[Some(0), Some(1), None]).unwrap();
        let got: Vec<_> = db.get_transcript(m.id).unwrap().iter().map(|s| s.speaker).collect();
        assert_eq!(got, [Some(0), Some(1), None]);
        // labels worked out for a different transcript are refused, not applied to the wrong lines
        assert!(db.set_speakers(m.id, &[Some(0)]).is_err());
        assert_eq!(db.get_transcript(m.id).unwrap()[0].speaker, Some(0));
        // transcribing again replaces the lines, so the labels go with them
        db.replace_transcript(m.id, "whisper-base.en", &segs[..2]).unwrap();
        assert!(db.get_transcript(m.id).unwrap().iter().all(|s| s.speaker.is_none()));
    }

    fn two_speakers(db: &Db) -> i64 {
        let m = db.create_meeting(Some("Call")).unwrap();
        let segs = [
            TranscriptSegment::new(0, 1_000, "a").from_source(Source::System),
            TranscriptSegment::new(1_000, 2_000, "b").from_source(Source::System),
            TranscriptSegment::new(2_000, 3_000, "c").from_source(Source::System),
        ];
        db.replace_transcript(m.id, "m", &segs).unwrap();
        db.set_speakers(m.id, &[Some(0), Some(1), Some(0)]).unwrap();
        m.id
    }

    #[test]
    fn a_named_speaker_has_the_name_on_all_their_lines_only_in_that_meeting() {
        let db = Db::open_in_memory().unwrap();
        let id = two_speakers(&db);
        let other = two_speakers(&db);
        db.set_speaker_name(id, 0, "  Priya   Nair ").unwrap();
        let names: Vec<_> = db.get_transcript(id).unwrap().iter().map(|s| s.speaker_name.clone()).collect();
        assert_eq!(names, [Some("Priya Nair".into()), None, Some("Priya Nair".into())]);
        assert!(db.get_transcript(other).unwrap().iter().all(|s| s.speaker_name.is_none()), "another meeting is not named");
        // renaming, then clearing with an empty name
        db.set_speaker_name(id, 0, "Priya").unwrap();
        assert_eq!(db.get_transcript(id).unwrap()[0].speaker_name.as_deref(), Some("Priya"));
        db.set_speaker_name(id, 0, "   ").unwrap();
        assert!(db.get_transcript(id).unwrap().iter().all(|s| s.speaker_name.is_none()));
    }

    #[test]
    fn names_must_be_short_plain_text_for_a_real_speaker_of_a_real_meeting() {
        let db = Db::open_in_memory().unwrap();
        let id = two_speakers(&db);
        assert!(db.set_speaker_name(id, 0, &"x".repeat(MAX_SPEAKER_NAME_CHARS + 1)).is_err());
        assert!(db.set_speaker_name(id, 0, &"x".repeat(MAX_SPEAKER_NAME_CHARS)).is_ok());
        assert!(db.set_speaker_name(id, 0, "bad\u{7}name").is_err());
        assert!(db.set_speaker_name(id, 8, "Nobody").is_err());
        assert!(db.set_speaker_name(9_999, 0, "Nobody").is_err());
    }

    #[test]
    fn names_go_when_the_speakers_are_worked_out_again_or_the_transcript_is_replaced_or_the_meeting_is_deleted() {
        let db = Db::open_in_memory().unwrap();
        let id = two_speakers(&db);
        db.set_speaker_name(id, 1, "Sam").unwrap();
        db.set_speakers(id, &[Some(1), Some(0), Some(1)]).unwrap(); // numbered differently this time
        assert!(db.get_transcript(id).unwrap().iter().all(|s| s.speaker_name.is_none()));
        db.set_speaker_name(id, 1, "Sam").unwrap();
        let again = db.get_transcript(id).unwrap();
        db.replace_transcript(id, "m", &again).unwrap();
        assert!(db.get_transcript(id).unwrap().iter().all(|s| s.speaker_name.is_none()));
        db.set_speaker_name(id, 0, "Sam").unwrap();
        db.delete_meeting(id).unwrap();
        let left: i64 = db.conn.query_row("SELECT COUNT(*) FROM speaker_names", [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn old_transcripts_open_with_no_speakers() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..MIGRATIONS.len() - 1] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", (MIGRATIONS.len() - 1) as u32).unwrap();
        conn.execute("INSERT INTO meetings (title, created_at) VALUES ('Old', 1)", []).unwrap();
        conn.execute("INSERT INTO transcript_segments (meeting_id, start_ms, end_ms, text) VALUES (1, 0, 10, 'legacy')", []).unwrap();
        let db = Db { conn };
        db.migrate().unwrap();
        let t = db.get_transcript(1).unwrap();
        assert_eq!((t.len(), t[0].speaker), (1, None));
    }

    #[test]
    fn migrates_to_latest() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap() as usize, MIGRATIONS.len());
    }

    #[test]
    fn create_and_list_newest_first() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("Standup")).unwrap();
        let b = db.create_meeting(Some("  1:1  ")).unwrap();
        assert_eq!(b.title, "1:1");
        let list = db.list_meetings().unwrap();
        assert_eq!(list.iter().map(|m| m.id).collect::<Vec<_>>(), vec![b.id, a.id]);
    }

    /// "Meeting on Sun 22 Nov, 3:45 PM", or with the year when it is not this year.
    fn looks_like_default_title(t: &str) -> bool {
        let Some(rest) = t.strip_prefix("Meeting on ") else { return false };
        let (date, time) = match rest.split_once(", ") {
            Some(x) => x,
            None => return false,
        };
        let w: Vec<&str> = date.split(' ').collect();
        let day_ok = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].contains(&w[0]);
        let month_ok = w.len() >= 3 && ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].contains(&w[2]) && w[1].parse::<u32>().is_ok_and(|d| (1..=31).contains(&d));
        let year_ok = w.len() == 3 || (w.len() == 4 && w[3].len() == 4 && w[3].parse::<u32>().is_ok());
        let (hm, ampm) = match time.split_once(' ') {
            Some(x) => x,
            None => return false,
        };
        let time_ok = hm.split_once(':').is_some_and(|(h, m)| h.parse::<u32>().is_ok_and(|h| (1..=12).contains(&h)) && m.len() == 2 && m.parse::<u32>().is_ok_and(|m| m < 60)) && (ampm == "AM" || ampm == "PM");
        day_ok && month_ok && year_ok && time_ok
    }

    #[test]
    fn empty_title_gets_a_readable_local_time_placeholder() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("   ")).unwrap().title;
        let b = db.create_meeting(None).unwrap().title;
        assert!(looks_like_default_title(&a), "{a}");
        assert!(looks_like_default_title(&b), "{b}");
    }

    #[test]
    fn migration_4_rewrites_only_auto_generated_titles() {
        // A database at schema v3 containing old-style titles.
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..3] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 3u32).unwrap();
        let ins = "INSERT INTO meetings (title, created_at) VALUES (?1, ?2)";
        conn.execute(ins, params!["Meeting 1795278543", 1795278543i64]).unwrap(); // auto-generated
        conn.execute(ins, params!["Meeting 1795278543", 1700000000i64]).unwrap(); // number does not match created_at
        conn.execute(ins, params!["Meeting 5", 1795278543i64]).unwrap(); // user title
        conn.execute(ins, params!["Weekly sync", 1795278543i64]).unwrap();
        let db = Db::init(conn).unwrap();
        assert_eq!(db.schema_version().unwrap() as usize, MIGRATIONS.len());
        let titles: Vec<String> = db.list_meetings().unwrap().into_iter().rev().map(|m| m.title).collect();
        assert!(looks_like_default_title(&titles[0]), "{}", titles[0]);
        assert_eq!(&titles[1..], ["Meeting 1795278543", "Meeting 5", "Weekly sync"]);
    }

    #[test]
    fn rename_and_delete() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Old")).unwrap();
        assert_eq!(db.rename_meeting(m.id, "New").unwrap().title, "New");
        db.delete_meeting(m.id).unwrap();
        assert!(matches!(db.get_meeting(m.id), Err(Error::NotFound(_))));
        assert!(matches!(db.delete_meeting(m.id), Err(Error::NotFound(_))));
    }

    #[test]
    fn reopening_file_keeps_data_and_does_not_remigrate() {
        let dir = std::env::temp_dir().join(format!("meetesh-test-{}", now()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        {
            let db = Db::open(&path).unwrap();
            db.create_meeting(Some("Persisted")).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.list_meetings().unwrap().len(), 1);
        assert_eq!(db.schema_version().unwrap() as usize, MIGRATIONS.len());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused_and_left_untouched() {
        let dir = tmp_root("newer");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.db");
        let newer = MIGRATIONS.len() + 1;
        {
            let db = Db::open(&path).unwrap();
            db.create_meeting(Some("Kept")).unwrap();
            db.conn.pragma_update(None, "user_version", newer as u32).unwrap();
        }
        let before = std::fs::read(&path).unwrap();

        let err = Db::open(&path).err().expect("a newer database must be refused");
        assert!(matches!(err, Error::NewerDatabase { found, known } if found == newer && known == MIGRATIONS.len()), "{err}");
        assert_eq!(std::fs::read(&path).unwrap(), before, "the file must not change");

        // The version that made it can still open it, with everything in it.
        let conn = Connection::open(&path).unwrap();
        assert_eq!(conn.query_row("SELECT title FROM meetings", [], |r| r.get::<_, String>(0)).unwrap(), "Kept");
        drop(conn);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_panic_in_a_thread_that_holds_the_database_leaves_it_usable_and_unchanged() {
        let db = std::sync::Arc::new(parking_lot::Mutex::new(Db::open_in_memory().unwrap()));
        let worker = db.clone();
        let result = std::thread::spawn(move || {
            let db = worker.lock();
            let tx = db.conn.unchecked_transaction().unwrap();
            tx.execute("INSERT INTO meetings (title, created_at) VALUES ('half done', 1)", []).unwrap();
            panic!("on purpose");
        })
        .join();
        assert!(result.is_err());

        assert!(db.lock().list_meetings().unwrap().is_empty(), "the unfinished change must be undone");
        db.lock().create_meeting(Some("After")).unwrap();
        assert_eq!(db.lock().list_meetings().unwrap().len(), 1);
    }

    #[test]
    fn live_lines_that_cannot_be_saved_are_kept_and_saved_later() {
        use crate::asr::live::LineSaver;
        let db = Db::open_in_memory().unwrap();
        let id = db.create_meeting(Some("Full")).unwrap().id;
        let line = |n: i64| vec![TranscriptSegment::new(n * 1000, n * 1000 + 900, "word ".repeat(400))];
        let mut saver = LineSaver::new(id, "m".into());
        saver.save(&db, line(0)).unwrap();
        // No page more than now: what SQLite answers on a full disk.
        let pages: i64 = db.conn.pragma_query_value(None, "page_count", |r| r.get(0)).unwrap();
        let limit = |n: i64| db.conn.pragma_update_and_check(None, "max_page_count", n, |_| Ok(())).unwrap();
        limit(pages);
        let mut sent = 1;
        while saver.waiting() == 0 {
            if let Err(e) = saver.save(&db, line(sent)) {
                assert!(e.may_pass(), "{e}");
            }
            sent += 1;
            assert!(sent < 100, "the database never filled");
        }
        assert!(saver.save(&db, line(sent)).is_err());
        assert_eq!(saver.waiting(), 2);
        assert_eq!(db.get_transcript(id).unwrap().len() as i64, sent - 1, "nothing half saved");
        limit(pages + 1000);
        saver.save(&db, vec![]).unwrap();
        let starts: Vec<i64> = db.get_transcript(id).unwrap().iter().map(|s| s.start_ms / 1000).collect();
        assert_eq!(starts, (0..=sent).collect::<Vec<_>>(), "every line once, in order");

        // A meeting that was deleted meanwhile: an error that will not pass, so nothing is kept for it.
        db.delete_meeting(id).unwrap();
        assert!(!saver.save(&db, line(1)).unwrap_err().may_pass());
        assert_eq!(saver.waiting(), 0);
    }

    /// On a really full disk: see `a_full_disk_loses_only_the_time_it_was_full` (audio/sinks.rs) for how to run it.
    #[test]
    #[ignore = "needs a small disk to fill"]
    fn a_full_disk_keeps_every_live_line_and_finishes_later() {
        use crate::asr::live::LineSaver;
        let root = PathBuf::from(std::env::var("MEETESH_TEST_SMALL_DISK").unwrap()).join("db");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let db = Db::open(root.join("meetesh.db")).unwrap();
        let id = db.start_recording_meeting(Some("Full"), &root).unwrap().id;
        let filler = root.join("filler");
        let mut size = 4_000_000;
        while size > 1000 {
            // as much as fits, down to the last kilobyte
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&filler).unwrap();
            if f.write_all(&vec![1u8; size]).is_err() {
                size /= 2;
            }
        }
        let mut saver = LineSaver::new(id, "m".into());
        let mut failed = 0;
        for n in 0..50 {
            if let Err(e) = saver.save(&db, vec![TranscriptSegment::new(n * 1000, n * 1000 + 900, "word ".repeat(100))]) {
                assert!(e.may_pass(), "{e:?}");
                failed += 1;
            }
        }
        let finish = db.finish_recording(id, 50_000);
        println!("{failed} of 50 saves failed, {} lines waiting; finishing: {:?}", saver.waiting(), finish.as_ref().err());
        assert!(failed > 0 && finish.is_err_and(|e| e.may_pass()));
        std::fs::remove_file(&filler).unwrap();
        saver.save(&db, vec![]).unwrap();
        assert_eq!(db.finish_recording(id, 50_000).unwrap().status, status::STOPPED);
        assert_eq!(db.get_transcript(id).unwrap().len(), 50);
        drop(db);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_long_read_blocks_nobody_and_sees_one_moment() {
        let root = tmp_root("apart");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("meetesh.db");
        let db = Db::open(&path).unwrap();
        let id = db.create_meeting(Some("Kept while reading")).unwrap().id;
        Db::read_apart(&path, |reader| {
            assert_eq!(reader.list_meetings()?.len(), 1);
            // The app's own connection changes things in the middle of the read, without waiting for it.
            db.create_meeting(Some("New"))?;
            db.delete_meeting(id)?;
            assert_eq!(reader.get_meeting(id)?.title, "Kept while reading");
            assert_eq!(reader.list_meetings()?.len(), 1);
            assert!(reader.set_setting("x", "y").is_err(), "it cannot write");
            Ok(())
        })
        .unwrap();
        let titles: Vec<String> = Db::read_apart(&path, |r| r.list_meetings()).unwrap().into_iter().map(|m| m.title).collect();
        assert_eq!(titles, ["New"]);
        drop(db);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn tmp_root(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("meetesh-db-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn recording_lifecycle() {
        let root = tmp_root("life");
        let db = Db::open_in_memory().unwrap();
        let m = db.start_recording_meeting(Some("Call"), &root).unwrap();
        assert_eq!(m.status, status::RECORDING);
        assert!(std::path::Path::new(&m.audio_dir).is_dir());
        let m = db.finish_recording(m.id, 12_000).unwrap();
        assert_eq!((m.status.as_str(), m.duration_ms), (status::STOPPED, 12_000));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn an_imported_file_becomes_a_finished_meeting_with_its_audio() {
        let db = Db::open_in_memory().unwrap();
        let root = std::env::temp_dir().join(format!("meetesh-import-db-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let m = db.start_import("Voice memo 12", &root).unwrap();
        assert_eq!((m.title.as_str(), m.status.as_str()), ("Voice memo 12", status::RECORDING));
        let dir = std::path::PathBuf::from(&m.audio_dir);
        let spec = hound::WavSpec { channels: 1, sample_rate: 16_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(dir.join("seg-000001.wav"), spec).unwrap();
        for _ in 0..16_000 {
            w.write_sample(100i16).unwrap();
        }
        w.finalize().unwrap();
        let done = db.finish_recording(m.id, 1000).unwrap();
        assert_eq!((done.status.as_str(), done.duration_ms), (status::STOPPED, 1000));
    }

    #[test]
    fn a_stopped_meeting_can_be_continued_and_new_audio_follows_the_old() {
        use crate::audio::wav::SegmentWriter;
        let root = tmp_root("resume");
        let db = Db::open_in_memory().unwrap();
        let m = db.start_recording_meeting(Some("Oops"), &root).unwrap();
        let mut w = SegmentWriter::with_segment_seconds(&m.audio_dir, 5).unwrap();
        w.push(&vec![0.1; 16_000 * 7]).unwrap();
        w.finish().unwrap();
        db.finish_recording(m.id, 7_000).unwrap();
        let again = db.resume_recording(m.id, &root).unwrap();
        assert_eq!((again.status.as_str(), again.duration_ms), (status::RECORDING, 7_000));
        let mut w = SegmentWriter::continuing(&again.audio_dir).unwrap();
        w.push(&vec![0.1; 16_000 * 3]).unwrap();
        w.finish().unwrap();
        assert_eq!(crate::audio::wav::list_segments(Path::new(&again.audio_dir)).unwrap().len(), 3);
        assert_eq!(crate::audio::wav::duration_ms(Path::new(&again.audio_dir)).unwrap(), 10_000);
        // a meeting being recorded cannot be continued
        assert!(db.resume_recording(m.id, &root).is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn interrupted_recording_is_recovered_with_audio_intact() {
        use crate::audio::wav::SegmentWriter;
        let root = tmp_root("recover");
        let db = Db::open_in_memory().unwrap();
        let m = db.start_recording_meeting(Some("Crashed"), &root).unwrap();
        let mut w = SegmentWriter::with_segment_seconds(&m.audio_dir, 5).unwrap();
        w.push(&vec![0.1; 16_000 * 2]).unwrap();
        std::mem::forget(w); // app killed: no finish()
        let rec = db.recover_interrupted().unwrap();
        assert_eq!(rec.len(), 1);
        assert_eq!(rec[0].status, status::RECOVERED);
        assert!(rec[0].duration_ms >= 2_000 - 1_000, "got {}", rec[0].duration_ms);
        assert!(db.recover_interrupted().unwrap().is_empty()); // idempotent
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn delete_removes_audio_files() {
        let root = tmp_root("del");
        let db = Db::open_in_memory().unwrap();
        let m = db.start_recording_meeting(None, &root).unwrap();
        std::fs::write(std::path::Path::new(&m.audio_dir).join("seg-000001.wav"), b"x").unwrap();
        db.delete_meeting(m.id).unwrap();
        assert!(!std::path::Path::new(&m.audio_dir).exists());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn cannot_record_over_existing_audio() {
        let root = tmp_root("noover");
        let db = Db::open_in_memory().unwrap();
        let m = db.start_recording_meeting(None, &root).unwrap();
        std::fs::write(std::path::Path::new(&m.audio_dir).join("seg-000001.wav"), b"x").unwrap();
        db.finish_recording(m.id, 1000).unwrap();
        assert!(db.begin_recording(m.id, &root).is_err());
        // and a meeting mid-recording cannot be started twice
        let m2 = db.start_recording_meeting(None, &root).unwrap();
        assert!(db.begin_recording(m2.id, &root).is_err());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn transcript_roundtrip_and_cascade_delete() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("T")).unwrap();
        let seg = |a, b, t: &str| TranscriptSegment::new(a, b, t);
        db.replace_transcript(m.id, "whisper-base.en", &[seg(2000, 3000, "second"), seg(0, 1000, "first")]).unwrap();
        let t = db.get_transcript(m.id).unwrap();
        assert_eq!(t.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["first", "second"]);
        assert_eq!(db.get_meeting(m.id).unwrap().transcript_model, "whisper-base.en");
        // replacing overwrites
        db.replace_transcript(m.id, "whisper-tiny.en", &[seg(0, 1, "only")]).unwrap();
        assert_eq!(db.get_transcript(m.id).unwrap().len(), 1);
        db.append_transcript_segment(m.id, "whisper-tiny.en", &seg(5, 6, "more")).unwrap();
        assert_eq!(db.get_transcript(m.id).unwrap().len(), 2);
        db.delete_meeting(m.id).unwrap();
        assert!(db.get_transcript(m.id).unwrap().is_empty());
    }

    #[test]
    fn agenda_roundtrip_and_old_rows_default_to_empty() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("A")).unwrap();
        assert_eq!(m.agenda, "");
        assert_eq!(db.set_agenda(m.id, "Decide the launch date").unwrap().agenda, "Decide the launch date");
        assert!(matches!(db.set_agenda(999, "x"), Err(Error::NotFound(999))));
    }

    #[test]
    fn segments_remember_their_track_and_interleave_by_time() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("Call")).unwrap();
        assert!(!m.has_system_audio);
        let segs = [
            TranscriptSegment::new(0, 900, "hello").from_source(Source::Mic),
            TranscriptSegment::new(1000, 2000, "hi there").from_source(Source::System),
            TranscriptSegment::new(2500, 3000, "great").from_source(Source::Mic),
        ];
        db.replace_transcript(m.id, "m", &segs).unwrap();
        db.append_transcript_segment(m.id, "m", &TranscriptSegment::new(1500, 1800, "sure").from_source(Source::System)).unwrap();
        let t = db.get_transcript(m.id).unwrap();
        assert_eq!(
            t.iter().map(|s| (s.text.as_str(), s.source)).collect::<Vec<_>>(),
            [("hello", Source::Mic), ("hi there", Source::System), ("sure", Source::System), ("great", Source::Mic)]
        );
        assert!(db.set_system_audio(m.id).unwrap().has_system_audio);
        assert!(matches!(db.set_system_audio(999), Err(Error::NotFound(999))));
    }

    #[test]
    fn upgrading_from_schema_5_keeps_old_transcripts_as_microphone() {
        let path = std::env::temp_dir().join(format!("meetesh-v5-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            // Build a v5 database by hand, with one saved transcript.
            let conn = Connection::open(&path).unwrap();
            for sql in &MIGRATIONS[..5] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 5u32).unwrap();
            conn.execute("INSERT INTO meetings (title, created_at) VALUES ('Old', 1)", []).unwrap();
            conn.execute("INSERT INTO transcript_segments (meeting_id, start_ms, end_ms, text) VALUES (1, 0, 10, 'legacy')", []).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap() as usize, MIGRATIONS.len());
        let t = db.get_transcript(1).unwrap();
        assert_eq!(t[0].source, Source::Mic);
        assert!(!db.get_meeting(1).unwrap().has_system_audio);
        drop(db);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn summary_roundtrip_and_clear() {
        let db = Db::open_in_memory().unwrap();
        let m = db.create_meeting(Some("S")).unwrap();
        assert_eq!((m.summary.as_str(), m.summary_model.as_str()), ("", ""));
        let m = db.set_summary(m.id, "## Summary\nOk.", "gemma").unwrap();
        assert_eq!((m.summary.as_str(), m.summary_model.as_str()), ("## Summary\nOk.", "gemma"));
        let m = db.set_summary(m.id, "", "gemma").unwrap();
        assert_eq!((m.summary.as_str(), m.summary_model.as_str()), ("", ""), "clearing forgets the model too");
        assert!(matches!(db.set_summary(999, "x", "m"), Err(Error::NotFound(999))));
    }

    #[test]
    fn a_title_the_user_chose_is_never_replaced_automatically() {
        let db = Db::open_in_memory().unwrap();
        // Placeholder title: the model may set it, and replace its own title later.
        let m = db.create_meeting(None).unwrap();
        assert_eq!(m.title_source, "default");
        let m = db.set_model_title(m.id, "  Launch date for onboarding  ").unwrap().unwrap();
        assert_eq!((m.title.as_str(), m.title_source.as_str()), ("Launch date for onboarding", "model"));
        let m = db.set_model_title(m.id, "Onboarding launch plan").unwrap().unwrap();
        assert_eq!(m.title, "Onboarding launch plan");
        // The user renames it: from now on the model stays out.
        let m = db.rename_meeting(m.id, "My title").unwrap();
        assert_eq!(m.title_source, "user");
        assert!(db.set_model_title(m.id, "Something else").unwrap().is_none());
        assert_eq!(db.get_meeting(m.id).unwrap().title, "My title");
        // A title given at creation is the user's too.
        let named = db.create_meeting(Some("Standup")).unwrap();
        assert_eq!(named.title_source, "user");
        assert!(db.set_model_title(named.id, "x").unwrap().is_none());
        // Blank suggestions and unknown meetings.
        let d = db.create_meeting(None).unwrap();
        assert!(db.set_model_title(d.id, "   ").unwrap().is_none());
        assert!(matches!(db.set_model_title(999, "x"), Err(Error::NotFound(999))));
    }

    #[test]
    fn upgrading_from_schema_7_marks_existing_custom_titles_as_the_users() {
        let path = std::env::temp_dir().join(format!("meetesh-v7-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            for sql in &MIGRATIONS[..7] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 7u32).unwrap();
            for t in ["Meeting 2026-11-21 21:59", "Quarterly planning", "Meeting with Sam"] {
                conn.execute("INSERT INTO meetings (title, created_at) VALUES (?1, 1)", [t]).unwrap();
            }
        }
        let db = Db::open(&path).unwrap();
        let first = db.get_meeting(1).unwrap();
        assert_eq!(first.title_source, "default", "an untouched placeholder may be replaced");
        assert!(looks_like_default_title(&first.title), "and it now has the readable form: {}", first.title);
        let by_title = |t: &str| db.list_meetings().unwrap().into_iter().find(|m| m.title == t).unwrap().title_source;
        assert_eq!(by_title("Quarterly planning"), "user");
        assert_eq!(by_title("Meeting with Sam"), "user", "only the exact date placeholder counts as untouched");
        drop(db);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn settings_are_stored_and_overwritten() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.get_setting("auto_hints").unwrap(), None);
        db.set_setting("auto_hints", "questions").unwrap();
        db.set_setting("other", "x").unwrap();
        db.set_setting("auto_hints", "off").unwrap();
        assert_eq!(db.get_setting("auto_hints").unwrap().as_deref(), Some("off"));
        assert_eq!(db.get_setting("other").unwrap().as_deref(), Some("x"));
    }

    #[test]
    fn several_meetings_are_deleted_together_or_not_at_all() {
        let db = Db::open_in_memory().unwrap();
        let a = db.create_meeting(Some("a")).unwrap().id;
        let b = db.create_meeting(Some("b")).unwrap().id;
        let c = db.create_meeting(Some("c")).unwrap().id;
        assert!(db.delete_meetings(&[a, 9999]).is_err());
        assert_eq!(db.list_meetings().unwrap().len(), 3, "an unknown id deletes nothing");
        db.delete_meetings(&[a, b]).unwrap();
        let left = db.list_meetings().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, c);
    }

    #[test]
    fn upgrading_rewrites_untouched_date_titles_to_the_readable_form_and_nothing_else() {
        let path = std::env::temp_dir().join(format!("meetesh-v10-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let ts = 1_795_278_543i64;
        {
            let conn = Connection::open(&path).unwrap();
            for sql in &MIGRATIONS[..10] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", 10u32).unwrap();
            let ins = "INSERT INTO meetings (title, created_at, title_source) VALUES (?1, ?2, ?3)";
            conn.execute(ins, params!["Meeting 2026-11-22 15:45", ts, "default"]).unwrap(); // untouched placeholder
            conn.execute(ins, params!["Meeting 2026-11-22 15:45", ts, "user"]).unwrap(); // the user kept that exact text
            conn.execute(ins, params!["Launch date for onboarding", ts, "model"]).unwrap();
            conn.execute(ins, params!["Standup", ts, "user"]).unwrap();
        }
        let db = Db::open(&path).unwrap();
        let by_id = |id: i64| db.get_meeting(id).unwrap().title;
        // What a new meeting created at the same moment would be called.
        let expected: String = db
            .conn
            .query_row(human_title_sql!("SELECT ", "?1", ""), params![ts], |r| r.get(0))
            .unwrap();
        assert!(looks_like_default_title(&expected), "{expected}");
        assert_eq!(by_id(1), expected, "an untouched placeholder is rewritten, to the same text a new meeting gets");
        assert_eq!(by_id(2), "Meeting 2026-11-22 15:45", "a title the user chose is never rewritten");
        assert_eq!(by_id(3), "Launch date for onboarding");
        assert_eq!(by_id(4), "Standup");
        drop(db);
        std::fs::remove_file(path).ok();
    }
}
