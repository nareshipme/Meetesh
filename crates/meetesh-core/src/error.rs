use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("meeting {0} not found")]
    NotFound(i64),
    #[error("cancelled")]
    Cancelled,
    /// The database was last used by a newer version of the app (schema `found`; this build knows up to `known`).
    #[error("your meetings were last opened by a newer version of Meetesh (database version {found}, this version knows up to {known})")]
    NewerDatabase { found: usize, known: usize },
    /// One recording is transcribed at a time.
    #[error("A transcription is already running")]
    AlreadyTranscribing,
    #[error("{0}")]
    Other(String),
}

impl Error {
    /// The database could not be written for a reason that can pass (the disk is full or away, another program holds
    /// the file), so the same write is worth trying again later.
    pub fn may_pass(&self) -> bool {
        use rusqlite::ErrorCode::*;
        matches!(self, Error::Db(rusqlite::Error::SqliteFailure(e, _)) if matches!(e.code, DiskFull | SystemIoFailure | DatabaseBusy | DatabaseLocked | CannotOpen))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

// Lets Tauri commands return `Result<T, Error>` directly to the frontend.
impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

/// Run a background job so that a panic inside it ends as an ordinary error: whoever waits for the job is told, and
/// "already running" is cleared, instead of the app waiting for a job that no longer exists until it is restarted.
/// The panic itself is written to the log by the app's panic hook.
pub fn no_panic<T>(job: impl FnOnce() -> Result<T>) -> Result<T> {
    // What the job shared with the rest of the app sits behind locks that stay usable, and an unfinished database
    // change is undone when its transaction is dropped.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| {
        Err(Error::Other("Something went wrong inside Meetesh. Please try again; if it happens again, report it with the log file (Settings > About).".into()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_an_error_that_does_not_quote_it() {
        let text = "what was said in the meeting".to_string();
        let err = no_panic::<()>(|| panic!("{text}")).unwrap_err().to_string();
        assert!(err.contains("try again") && !err.contains("what was said"), "{err}");
    }

    #[test]
    fn results_and_errors_pass_through() {
        assert_eq!(no_panic(|| Ok(1)).unwrap(), 1);
        assert!(matches!(no_panic::<()>(|| Err(Error::Cancelled)), Err(Error::Cancelled)));
    }
}
