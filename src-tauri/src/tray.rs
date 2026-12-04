//! The menu bar (macOS) / notification area (Windows, Linux) icon: start and stop a recording, pause
//! listening, open the window, quit. It only calls what the window's own buttons call; starting a recording
//! opens the window on the consent notice, because the consent step is never skipped.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::recording;
use crate::state::AppState;

/// The window should open the consent notice for a new recording.
pub const TRAY_NEW_RECORDING: &str = "tray-new-recording";
/// The window should open Settings.
/// Show this meeting (the one being recorded).
pub const TRAY_OPEN_MEETING: &str = "tray-open-meeting";
pub const TRAY_SETTINGS: &str = "tray-settings";
/// A recording started or stopped somewhere other than the window's own buttons; read the list again.
pub const RECORDING_CHANGED: &str = "recording-changed";

struct Items {
    tray: tauri::tray::TrayIcon,
    status: MenuItem<tauri::Wry>,
    new: MenuItem<tauri::Wry>,
    live: MenuItem<tauri::Wry>,
    cont: MenuItem<tauri::Wry>,
    stop: MenuItem<tauri::Wry>,
    pause: MenuItem<tauri::Wry>,
    resume: MenuItem<tauri::Wry>,
    listen_off: MenuItem<tauri::Wry>,
}

/// The meeting that was stopped last, so "Continue last meeting" can open it (0: none yet).
static LAST_STOPPED: AtomicI64 = AtomicI64::new(0);

pub fn set_last_stopped(id: i64) {
    LAST_STOPPED.store(id, Ordering::Relaxed);
}

static ITEMS: Mutex<Option<Items>> = Mutex::new(None);

/// Show and focus the main window (it may be hidden or minimised).
pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Meetesh", false, None::<&str>)?;
    let new = MenuItem::with_id(app, "new", "New recording…", true, None::<&str>)?;
    let live = MenuItem::with_id(app, "live", "Watch live captions", false, None::<&str>)?;
    let cont = MenuItem::with_id(app, "continue", "Continue last meeting…", false, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop recording", false, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause listening for 30 minutes", false, None::<&str>)?;
    let resume = MenuItem::with_id(app, "resume", "Resume listening", false, None::<&str>)?;
    let listen_off = MenuItem::with_id(app, "listen_off", "Stop listening", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Meetesh", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Meetesh", true, None::<&str>)?;
    let sep = |a: &AppHandle| PredefinedMenuItem::separator(a);
    let menu = Menu::with_items(
        app,
        &[&status, &sep(app)?, &new, &cont, &live, &stop, &sep(app)?, &pause, &resume, &listen_off, &sep(app)?, &open, &settings, &sep(app)?, &quit],
    )?;
    let mut builder = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("Meetesh")
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()));
    // macOS wants a single-colour "template" image that follows light and dark menu bars; Windows and Linux
    // show the coloured app icon.
    #[cfg(target_os = "macos")]
    {
        builder = builder.icon(tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?).icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = builder.build(app)?;
    *ITEMS.lock().unwrap() = Some(Items { tray, status, new, live, cont, stop, pause, resume, listen_off });
    refresh(app);
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let st = app.state::<AppState>();
    match id {
        "new" => {
            show_window(app);
            let _ = app.emit(TRAY_NEW_RECORDING, ());
        }
        "live" => {
            let id = st.active.lock().unwrap().as_ref().map(|r| r.meeting_id);
            show_window(app);
            if let Some(id) = id {
                let _ = app.emit(TRAY_OPEN_MEETING, id);
            }
        }
        "continue" => {
            // The meeting opens on its "Continue recording" button, which asks for consent as usual.
            let id = LAST_STOPPED.load(Ordering::Relaxed);
            show_window(app);
            if id > 0 {
                let _ = app.emit(TRAY_OPEN_MEETING, id);
            }
        }
        "stop" => {
            if let Err(e) = recording::stop_recording_with(app) {
                log::warn!("stop from the menu bar failed: {e}");
            }
            refresh(app);
        }
        "pause" => st.listener.pause(Some(30)),
        "resume" => st.listener.resume(),
        "listen_off" => {
            if let Err(e) = crate::listen::turn_off(app) {
                log::warn!("stop listening from the menu bar failed: {e}");
            }
        }
        "open" => show_window(app),
        "settings" => {
            show_window(app);
            let _ = app.emit(TRAY_SETTINGS, ());
        }
        "quit" => app.exit(0),
        _ => {}
    }
}

/// Bring the menu in line with what is happening. Cheap; called whenever recording or listening changes.
/// Reads whether a recording is active, which takes the `active` lock: never call this while holding that lock
/// (use `refresh_with`), or the app freezes on its own lock.
pub fn refresh(app: &AppHandle) {
    let Some(st) = app.try_state::<AppState>() else { return };
    let recording = st.active.lock().unwrap().is_some();
    refresh_with(app, recording);
}

/// Like `refresh`, for a caller that already knows (or holds the lock that says) whether a recording is active.
pub fn refresh_with(app: &AppHandle, recording: bool) {
    let Some(st) = app.try_state::<AppState>() else { return };
    let mode = st.listener.view().mode;
    let guard = ITEMS.lock().unwrap();
    let Some(it) = guard.as_ref() else { return };
    let status = if recording {
        "● Recording"
    } else {
        match mode {
            "listening" => "Listening for meetings",
            "paused" => "Listening is paused",
            _ => "Not recording",
        }
    };
    let _ = it.status.set_text(status);
    let _ = it.new.set_enabled(!recording);
    let _ = it.live.set_enabled(recording);
    let _ = it.cont.set_enabled(!recording && LAST_STOPPED.load(Ordering::Relaxed) > 0);
    let _ = it.stop.set_enabled(recording);
    let _ = it.pause.set_enabled(mode == "listening");
    let _ = it.resume.set_enabled(mode == "paused");
    let _ = it.listen_off.set_enabled(mode != "off");
    let _ = it.tray.set_tooltip(Some(if recording { "Meetesh: recording" } else { "Meetesh" }));
    drop(guard);
    let _ = app.emit(RECORDING_CHANGED, ());
}
