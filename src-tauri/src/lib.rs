//! Desktop shell: a thin command layer over `meetesh-core`.
//! Business logic belongs in the core crate, not here (NFR-22).
//!
//! - `state`: shared application state
//! - `commands`: Tauri commands grouped by area (meetings, recording, models, transcription)
//! - `live`: glue for live transcription
//! - `events`: events pushed to the UI
//! - `capture`: microphone capture (platform specific)
//! - `system_audio`: capturing the other participants (platform specific)

mod auto_hints;
mod capture;
mod commands;
mod events;
mod listen;
mod live;
mod live_points;
mod os_permissions;
mod runtime;
mod mcp;
mod startup_error;
mod state;
mod system_audio;
mod tray;

use commands::{about, assist, chat, downloads, features, import, listen as listen_commands, meetings, retention, speakers, models, mcp as mcp_commands, online, people, permissions, phone as phone_commands, recording, summary, translate, tracks, transcription, widget};
use state::AppState;
use tauri::Manager;

/// Write a line to the log when a thread panics: without it, only a program started from a terminal says anything.
/// The place in the code and the thread, never the message, which can quote the text being worked on (NFR-15).
fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        log::error!("internal error (panic) at {at} in thread {:?}", std::thread::current().name().unwrap_or("unnamed"));
        default_hook(info);
    }));
}

/// `Meetesh --mcp`: serve other apps over standard input/output instead of opening a window.
pub fn run_mcp(args: &[String]) -> i32 {
    mcp::run(args)
}

/// Was the program started with a command such as `meetesh meetings`?
pub fn is_command(args: &[String]) -> bool {
    meetesh_core::cli::is_command(args)
}

/// `meetesh meetings` and the other commands: print an answer instead of opening a window.
pub fn run_command(args: &[String]) -> i32 {
    mcp::run_command(args)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    log_panics();
    let app = tauri::Builder::default()
        // Log file in the app log dir, plus stdout (NFR-15). Never log transcript content.
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .max_file_size(10_000_000)
                .build(),
        )
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state = match AppState::open(&data_dir) {
                Ok(state) => state,
                Err(e) => startup_error::show_and_exit(&e, &data_dir),
            };
            app.manage(state);
            // Delete audio kept past the number of days the person chose.
            commands::retention::sweep(app.handle());
            // Load installed models in the background now, so nobody waits for them later.
            runtime::preload_all(app.handle());
            // Listening comes back by itself if it was on when the app was last closed.
            listen::resume_at_startup(app.handle());
            // Phone connections come back by themselves if they were on.
            phone_commands::init(app.handle());
            phone_commands::resume_at_startup(app.handle());
            // The local web API too, if it was on.
            if let Err(e) = mcp_commands::sync_api(&app.state::<AppState>()) {
                log::warn!("local web API not started: {e}");
            }
            if let Err(e) = tray::setup(app.handle()) {
                log::warn!("menu bar icon not created: {e}");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window while a meeting is being recorded hides it (the menu bar icon stays) instead of
            // ending the app and the recording.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let busy = app.try_state::<AppState>().map(|s| s.active.lock().is_some()).unwrap_or(false);
                if busy && window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            meetings::create_meeting,
            meetings::list_meetings,
            meetings::rename_meeting,
            meetings::delete_meeting,
            meetings::delete_meetings,
            meetings::meeting_set_starred,
            meetings::meeting_set_category,
            meetings::meeting_add_label,
            meetings::meeting_remove_label,
            meetings::meetings_set_starred,
            meetings::meetings_set_category,
            meetings::meetings_add_label,
            meetings::meeting_categories,
            meetings::meeting_labels,
            meetings::set_agenda,
            meetings::search_meetings,
            meetings::meeting_markdown,
            meetings::export_markdown,
            recording::list_input_devices,
            recording::active_recording,
            recording::recording_elapsed,
            recording::system_audio_support,
            recording::start_recording,
            recording::resume_recording,
            import::import_audio,
            recording::stop_recording,
            recording::export_audio,
            models::list_models,
            models::model_selection,
            models::speech_language,
            models::set_speech_language,
            models::select_model,
            models::download_model,
            models::cancel_download,
            models::delete_model,
            models::discard_download,
            models::model_runtime,
            models::retry_model_load,
            models::log_dir,
            transcription::get_transcript,
            transcription::transcribe_meeting,
            transcription::cancel_transcription,
            transcription::active_transcription,
            assist::request_hint,
            assist::cancel_hint,
            assist::meeting_assist_log,
            assist::assist_ready,
            assist::active_hint,
            assist::get_live_points,
            assist::set_live_points,
            assist::get_auto_hints,
            assist::set_auto_hints,
            summary::summarize_meeting,
            summary::cancel_summary,
            translate::translate_meeting,
            translate::clear_translation,
            summary::summary_status,
            summary::clear_summary,
            online::online_status,
            online::save_online,
            online::set_online_key,
            online::clear_online_key,
            online::test_online,
            online::list_online_models,
            permissions::list_permissions,
            permissions::request_permission,
            permissions::open_system_settings,
            permissions::set_permission_switch,
            about::open_link,
            downloads::network_settings,
            downloads::set_network_settings,
            downloads::test_download_address,
            downloads::models_folder,
            downloads::open_models_folder,
            downloads::verify_model_files,
            speakers::label_speakers,
            speakers::rename_speaker,
            speakers::notes_old_names,
            phone_commands::phone_added_secs,
            phone_commands::phone_added_clear,
            tracks::tracks_list,
            tracks::track_detail,
            tracks::meeting_tracks,
            tracks::meeting_actions,
            tracks::track_rename,
            tracks::track_set_priority,
            tracks::track_place,
            tracks::thread_suggestions,
            tracks::hide_thread_suggestion,
            tracks::home_nudges,
            tracks::dismiss_nudge,
            tracks::track_merge,
            tracks::track_delete,
            tracks::track_split,
            tracks::track_reject_segment,
            tracks::track_set_action_done,
            tracks::track_edit_action,
            tracks::tracks_find,
            tracks::track_create,
            tracks::tracks_write_titles,
            speakers::meeting_speakers,
            speakers::named_speakers,
            speakers::rename_speaker_everywhere,
            meetings::suggest_categories,
            meetings::pending_category_suggestion,
            meetings::answer_category_suggestion,
            meetings::meeting_facets,
            meetings::profile_get,
            meetings::profile_set,
            widget::widget_open,
            widget::widget_close,
            widget::widget_set_on_top,
            chat::chat_send,
            chat::chat_propose,
            chat::chat_apply,
            chat::chat_save_note,
            chat::chat_cancel,
            chat::chat_history,
            chat::chat_clear,
            chat::chat_delete,
            tracks::track_gather,
            tracks::track_gather_accept,
            tracks::track_gather_reject,
            tracks::track_set_description,
            tracks::tracks_delete_many,
            tracks::tracks_merge_many,
            tracks::tracks_set_priority_many,
            tracks::actions_set_done_many,
            tracks::actions_delete_many,
            tracks::track_delete_action,
            tracks::tracks_undo,
            tracks::tracks_can_undo,
            mcp_commands::mcp_info,
            mcp_commands::set_mcp_enabled,
            mcp_commands::set_api_enabled,
            mcp_commands::new_api_key,
            phone_commands::phone_info,
            phone_commands::set_phone_enabled,
            phone_commands::phone_pair_offer,
            phone_commands::phone_revoke,
            people::people_state,
            people::set_people_enabled,
            people::rename_person,
            people::delete_person,
            people::forget_voices,
            people::speaker_suggestions,
            people::confirm_voice,
            people::dismiss_voice,
            people::remember_voice,
            people::meeting_voice_speakers,
            retention::get_audio_retention,
            retention::set_audio_retention,
            retention::set_audio_pinned,
            retention::audio_pinned,
            listen_commands::get_listen_state,
            listen_commands::set_listening,
            listen_commands::pause_listening,
            listen_commands::resume_listening,
            features::list_features,
            features::set_feature
        ])
        .build(tauri::generate_context!())
        .expect("error while building Meetesh");
    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Stop listening and let go of the models before the process ends (see `release_models`).
            if let Some(state) = handle.try_state::<AppState>() {
                state.listener.stop();
                state.release_models();
            }
        }
    });
}
