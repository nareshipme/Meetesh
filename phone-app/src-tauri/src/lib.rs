//! The Meetesh phone app. It listens by itself once paired, sends the sound to the laptop over the local network, and
//! shows only the points, hints and decisions the laptop sends back. One tap pauses (the microphone is closed).
//! Everything that decides something lives in `meetesh-sync`; this file connects it to a window and a microphone.

mod mic;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use meetesh_sync::{PairedLaptop, PhoneAppState, PhoneModel, PhoneSession, SessionEvent};
use tauri::{AppHandle, Emitter, Manager, State};

const CHANGED: &str = "phone-app-changed";

struct App {
    dir: PathBuf,
    laptop: Mutex<Option<PairedLaptop>>,
    model: Mutex<Arc<PhoneModel>>,
    session: Mutex<Option<Arc<PhoneSession>>>,
    mic: Mutex<Option<mic::Mic>>,
}

type CmdResult<T> = Result<T, String>;

impl App {
    fn file(&self) -> PathBuf {
        self.dir.join("laptop.json")
    }

    fn save(&self) {
        match self.laptop.lock().unwrap().as_ref() {
            Some(l) => {
                let _ = std::fs::create_dir_all(&self.dir);
                if let Err(e) = std::fs::write(self.file(), l.to_json()) {
                    log::warn!("could not keep the pairing: {e}");
                }
            }
            None => {
                let _ = std::fs::remove_file(self.file());
            }
        }
    }

    fn state(&self) -> PhoneAppState {
        let kept = self.session.lock().unwrap().as_ref().map(|s| s.kept_seconds()).unwrap_or(0);
        let model = self.model.lock().unwrap();
        model.set_kept_secs(kept);
        model.state()
    }
}

/// Open or close the microphone to match `paused`, and give audio to the session while it is open.
fn sync_mic(app: &App, paused: bool) -> Result<(), String> {
    let result = open_or_close_mic(app, paused);
    app.model.lock().unwrap().set_mic(result.clone().map(|_| !paused));
    result
}

fn open_or_close_mic(app: &App, paused: bool) -> Result<(), String> {
    let mut mic = app.mic.lock().unwrap();
    if paused {
        if let Some(m) = mic.take() {
            m.stop();
        }
        return Ok(());
    }
    if mic.is_none() {
        let session = app.session.lock().unwrap().clone().ok_or("Not paired")?;
        *mic = Some(mic::Mic::start(Arc::new(move |s: &[f32]| session.push_audio(s)))?);
    }
    Ok(())
}

/// Connect to the paired laptop and start listening. Must run inside the async runtime.
fn start_session(handle: &AppHandle, app: &App) {
    let Some(laptop) = app.laptop.lock().unwrap().clone() else { return };
    let model = Arc::new(PhoneModel::new(Some(&laptop)));
    *app.model.lock().unwrap() = model.clone();
    let h = handle.clone();
    let on_event: Arc<dyn Fn(SessionEvent) + Send + Sync> = Arc::new(move |e| {
        let app = h.state::<App>();
        if let SessionEvent::Paired { key } = &e {
            if let Some(l) = app.laptop.lock().unwrap().as_mut() {
                l.key = key.clone();
                l.secret.clear(); // the one-time secret is spent
            }
            app.save();
        }
        if let SessionEvent::Moved { addr } = &e {
            if let Some(l) = app.laptop.lock().unwrap().as_mut() {
                l.addr = addr.clone(); // the laptop has a new address: keep it for the next start
            }
            app.save();
        }
        model.apply(&e);
        let _ = h.emit(CHANGED, ());
    });
    // The phone's own copy of what it hears lives in its private storage, so a restart or a long outage loses nothing.
    // If the folder cannot be used, the ten-minute copy in memory is used instead.
    let session = Arc::new(match meetesh_sync::FileStore::open(app.dir.join("heard"), meetesh_sync::file_store::DEFAULT_BUDGET, meetesh_sync::new_session_id) {
        Ok((store, id)) => {
            let store: meetesh_sync::Store = Arc::new(Mutex::new(store));
            PhoneSession::start_with(laptop.session_config(), on_event, store, id)
        }
        Err(e) => {
            log::warn!("no files for the phone's own copy ({e}); keeping ten minutes in memory");
            PhoneSession::start(laptop.session_config(), on_event)
        }
    });
    if let Some(old) = app.session.lock().unwrap().replace(session) {
        old.stop();
    }
    // Listening starts by itself.
    match sync_mic(app, false) {
        Ok(()) => log::info!("microphone open"),
        Err(e) => log::warn!("the microphone did not start: {e}"),
    }
    // If it could not start (the permission is still being asked, another app has the microphone), try again until it
    // does: the person should not have to find out that nothing is being heard.
    let h = handle.clone();
    let mine = app.session.lock().unwrap().clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let app = h.state::<App>();
        let current = app.session.lock().unwrap().clone();
        match (&current, &mine) {
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => {}
            _ => return, // forgotten or replaced by another session
        }
        let st = app.state();
        if !st.paused && !st.mic_open {
            let _ = sync_mic(&app, false); // records the reason if it fails again
            let _ = h.emit(CHANGED, ());
        }
    });
}

fn stop_all(app: &App) {
    let _ = sync_mic(app, true);
    if let Some(s) = app.session.lock().unwrap().take() {
        s.stop();
    }
}

#[tauri::command]
fn phone_app_state(app: State<App>) -> PhoneAppState {
    app.state()
}

#[tauri::command]
async fn phone_app_pair(handle: AppHandle, app: State<'_, App>, uri: String) -> CmdResult<PhoneAppState> {
    let laptop = PairedLaptop::from_code(&uri, &phone_name())?;
    stop_all(&app);
    *app.laptop.lock().unwrap() = Some(laptop);
    app.save();
    start_session(&handle, &app);
    Ok(app.state())
}

#[tauri::command]
fn phone_app_set_paused(app: State<App>, paused: bool) -> CmdResult<PhoneAppState> {
    if let Some(s) = app.session.lock().unwrap().as_ref() {
        s.set_paused(paused);
    }
    app.model.lock().unwrap().set_paused(paused);
    sync_mic(&app, paused)?;
    Ok(app.state())
}

/// Ask the laptop's Chat a question; the answer arrives as a change of state.
#[tauri::command]
fn phone_app_ask(app: State<App>, text: String) -> CmdResult<PhoneAppState> {
    let id = app.model.lock().unwrap().ask(&text)?;
    match app.session.lock().unwrap().as_ref() {
        Some(s) => s.chat(id, text.trim().to_string()),
        None => return Err("Not paired".into()),
    }
    Ok(app.state())
}

/// Say yes or no to the change the laptop proposed for a question.
#[tauri::command]
fn phone_app_confirm(app: State<App>, id: u32, yes: bool) -> CmdResult<PhoneAppState> {
    app.model.lock().unwrap().confirm(id)?;
    match app.session.lock().unwrap().as_ref() {
        Some(s) => s.confirm(id, yes),
        None => return Err("Not paired".into()),
    }
    Ok(app.state())
}

#[tauri::command]
fn phone_app_forget(app: State<App>) -> PhoneAppState {
    stop_all(&app);
    *app.laptop.lock().unwrap() = None;
    app.save();
    *app.model.lock().unwrap() = Arc::new(PhoneModel::new(None));
    app.state()
}

/// What the laptop calls this phone in its list.
fn phone_name() -> String {
    std::env::var("MEETESH_PHONE_NAME").unwrap_or_else(|_| "Phone".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("Meetesh"));
        // A Rust panic on Android otherwise leaves only "signal 6 (SIGABRT)" in the log, without the reason.
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log::error!("panic: {info}");
            default_hook(info);
        }));
    }
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let laptop = std::fs::read_to_string(dir.join("laptop.json")).ok().and_then(|t| PairedLaptop::from_json(&t));
            let paired = laptop.is_some();
            log::info!("starting; data folder {}, paired before: {paired}", dir.display());
            app.manage(App {
                dir,
                model: Mutex::new(Arc::new(PhoneModel::new(laptop.as_ref()))),
                laptop: Mutex::new(laptop),
                session: Mutex::new(None),
                mic: Mutex::new(None),
            });
            if paired {
                // Paired before: listening comes back by itself.
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let app = handle.state::<App>();
                    start_session(&handle, &app);
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![phone_app_state, phone_app_pair, phone_app_set_paused, phone_app_ask, phone_app_confirm, phone_app_forget])
        .run(tauri::generate_context!())
        .expect("error while running the Meetesh phone app");
}
