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
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

// Lets Tauri commands return `Result<T, Error>` directly to the frontend.
impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
