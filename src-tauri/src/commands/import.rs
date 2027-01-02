//! Bring in an audio file (a voice memo, a recording made elsewhere) as a meeting. Decoding happens on a
//! background thread without holding the database lock; the transcript then comes from the normal pipeline.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use meetesh_core::audio::import::decode_to_dir;
use meetesh_core::{Error, Meeting, Result};
use meetesh_core::error::no_panic;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::transcription::transcribe_when_free;
use crate::state::AppState;

pub const IMPORT_PROGRESS: &str = "import-progress";

#[derive(Serialize, Clone)]
pub struct ImportEvent {
    pub meeting_id: i64,
    pub progress: f32,
    pub done: bool,
    pub error: Option<String>,
}

fn title_of(path: &Path) -> String {
    path.file_stem().and_then(|s| s.to_str()).filter(|s| !s.trim().is_empty()).unwrap_or("Imported audio").to_string()
}

/// Import `path` as a new meeting. Returns at once with the meeting; progress arrives as `import-progress`.
#[tauri::command]
pub fn import_audio(app: AppHandle, path: String) -> Result<Meeting> {
    let path = PathBuf::from(path.trim().trim_matches('"'));
    if !path.is_file() {
        return Err(Error::Other("That file was not found.".into()));
    }
    import_file(app, path.clone(), title_of(&path), false)
}

/// The work of [`import_audio`] for a file the app made itself: `delete_source` removes it once it has been decoded.
pub fn import_file(app: AppHandle, path: PathBuf, title: String, delete_source: bool) -> Result<Meeting> {
    let st = app.state::<AppState>();
    let meeting = st.db.lock().start_import(&title, &st.recordings_root)?;
    let id = meeting.id;
    let dir = PathBuf::from(&meeting.audio_dir);
    std::thread::spawn(move || {
        let emit = |progress, done, error| {
            let _ = app.emit(IMPORT_PROGRESS, ImportEvent { meeting_id: id, progress, done, error });
        };
        let cancel = AtomicBool::new(false);
        let result = no_panic(|| decode_to_dir(&path, &dir, &cancel, |p| emit(p, false, None))); // a damaged file must not end the job silently
        if delete_source {
            let _ = std::fs::remove_file(&path);
        }
        let st = app.state::<AppState>();
        match result {
            Ok(imported) => {
                let finished = st.db.lock().finish_recording(id, imported.duration_ms as i64);
                match finished {
                    Ok(_) => {
                        emit(1.0, true, None);
                        if let Err(e) = transcribe_when_free(&app, id) {
                            log::info!("imported meeting {id} not transcribed automatically: {e}");
                        }
                    }
                    Err(e) => emit(1.0, true, Some(e.to_string())),
                }
            }
            Err(e) => {
                // Nothing usable was made: remove the empty meeting and what was written.
                let _ = st.db.lock().abort_recording(id);
                let _ = std::fs::remove_dir_all(&dir);
                emit(1.0, true, Some(e.to_string()));
            }
        }
    });
    Ok(meeting)
}
