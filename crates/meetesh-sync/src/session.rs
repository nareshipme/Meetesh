//! The phone's side of the connection: pair or sign in, stream the microphone, reconnect by itself, pause and resume.
//!
//! The app feeds it audio with [`PhoneSession::push_audio`] and listens to [`SessionEvent`]s. Audio that cannot be sent
//! (the laptop is out of reach) is kept in order, up to ten minutes, and sent when the connection is back.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use meetesh_core::sync::protocol::{ClientMsg, ServerMsg, SAMPLE_RATE, VERSION};
use tokio::sync::mpsc;

use crate::{connect, Client};

/// One frame is half a second of audio.
const FRAME_SAMPLES: usize = SAMPLE_RATE as usize / 2;
/// At most ten minutes wait for a connection.
const MAX_PENDING_FRAMES: usize = 20 * 60;

/// How to reach the laptop and who to be.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// `host:port` of the laptop.
    pub addr: String,
    /// Fingerprint of the laptop's certificate (from the QR code).
    pub fingerprint: String,
    /// What this phone is called on the laptop.
    pub name: String,
    /// The key from an earlier pairing, if any.
    pub key: Option<String>,
    /// The one-time secret from the QR code, used when there is no key yet.
    pub secret: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SessionEvent {
    /// Paired: keep this key, it is how the phone signs in from now on.
    Paired { key: String },
    Connected { listening: bool },
    /// The connection is down; the session tries again by itself.
    Disconnected { reason: String },
    /// A text from the laptop (points, hint, decision, chat answer).
    Message(ServerMsg),
    /// The laptop refused this phone for good (not paired, removed, other version): the app should say so and stop.
    Refused { message: String },
    /// The laptop was found at another address (its network address changed): keep it.
    Moved { addr: String },
}

enum Cmd {
    Audio(Vec<f32>),
    Paused(bool),
    Chat { id: u32, text: String },
    Confirm { id: u32, yes: bool },
    Stop,
}

pub struct PhoneSession {
    tx: mpsc::UnboundedSender<Cmd>,
    leftover: std::sync::Mutex<Vec<f32>>,
    paused: std::sync::atomic::AtomicBool,
}

impl PhoneSession {
    pub fn start(cfg: SessionConfig, on_event: Arc<dyn Fn(SessionEvent) + Send + Sync>) -> PhoneSession {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(run(cfg, on_event, rx));
        PhoneSession { tx, leftover: std::sync::Mutex::new(Vec::new()), paused: std::sync::atomic::AtomicBool::new(false) }
    }

    /// Hand over what the microphone just heard (16 kHz mono). Ignored while paused.
    pub fn push_audio(&self, samples: &[f32]) {
        if self.paused.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut left = self.leftover.lock().unwrap();
        left.extend_from_slice(samples);
        while left.len() >= FRAME_SAMPLES {
            let rest = left.split_off(FRAME_SAMPLES);
            let frame = std::mem::replace(&mut *left, rest);
            let _ = self.tx.send(Cmd::Audio(frame));
        }
    }

    /// One tap to pause or resume listening. While paused nothing is captured or sent.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, std::sync::atomic::Ordering::Relaxed);
        if paused {
            self.leftover.lock().unwrap().clear();
        }
        let _ = self.tx.send(Cmd::Paused(paused));
    }

    pub fn paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn chat(&self, id: u32, text: String) {
        let _ = self.tx.send(Cmd::Chat { id, text });
    }

    /// Answer yes or no to the change the laptop proposed for question `id`.
    pub fn confirm(&self, id: u32, yes: bool) {
        let _ = self.tx.send(Cmd::Confirm { id, yes });
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

impl Drop for PhoneSession {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn run(mut cfg: SessionConfig, on_event: Arc<dyn Fn(SessionEvent) + Send + Sync>, mut rx: mpsc::UnboundedReceiver<Cmd>) {
    let mut pending: VecDeque<(u32, Vec<f32>)> = VecDeque::new();
    let mut seq: u32 = 0;
    let mut paused = false;
    let mut wait = Duration::from_millis(500);
    let mut fails: u32 = 0;
    loop {
        // Try to get a connection; keep collecting audio while it is down.
        let client = match open(&mut cfg, &on_event).await {
            Ok(c) => c,
            Err(Fail::Refused(message)) => {
                on_event(SessionEvent::Refused { message });
                return;
            }
            Err(Fail::Down(reason)) => {
                fails += 1;
                on_event(SessionEvent::Disconnected { reason });
                // Down several times in a row: the laptop may have a new address. Look for it by its certificate.
                if fails % 3 == 0 {
                    let port = cfg.addr.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(47890);
                    if let Some(found) = crate::find_laptop(port, &cfg.fingerprint).await {
                        let addr = found.to_string();
                        if addr != cfg.addr {
                            cfg.addr = addr.clone();
                            on_event(SessionEvent::Moved { addr });
                            wait = Duration::from_millis(500);
                            continue;
                        }
                    }
                }
                let until = tokio::time::sleep(wait);
                tokio::pin!(until);
                loop {
                    tokio::select! {
                        _ = &mut until => break,
                        cmd = rx.recv() => match cmd {
                            None | Some(Cmd::Stop) => return,
                            Some(Cmd::Audio(f)) => { queue(&mut pending, &mut seq, f); }
                            Some(Cmd::Paused(p)) => paused = p,
                            Some(Cmd::Chat { .. } | Cmd::Confirm { .. }) => {}
                        }
                    }
                }
                wait = (wait * 2).min(Duration::from_secs(10));
                continue;
            }
        };
        wait = Duration::from_millis(500);
        fails = 0;
        let mut client: Client = client;
        let mut flushed = true;
        if paused && client.send(&ClientMsg::Pause).await.is_err() {
            flushed = false;
        }
        let reason = loop {
            // send what waits, oldest first
            while flushed {
                let Some((s, f)) = pending.front() else { break };
                if client.send_audio(*s, f).await.is_err() {
                    flushed = false;
                    break;
                }
                pending.pop_front();
            }
            if !flushed {
                break "connection lost".to_string();
            }
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    None | Some(Cmd::Stop) => return,
                    Some(Cmd::Audio(f)) => queue(&mut pending, &mut seq, f),
                    Some(Cmd::Paused(p)) => {
                        paused = p;
                        let m = if p { ClientMsg::Pause } else { ClientMsg::Resume };
                        if client.send(&m).await.is_err() { break "connection lost".into(); }
                    }
                    Some(Cmd::Chat { id, text }) => {
                        if client.send(&ClientMsg::Chat { id, text }).await.is_err() { break "connection lost".into(); }
                    }
                    Some(Cmd::Confirm { id, yes }) => {
                        if client.send(&ClientMsg::Confirm { id, yes }).await.is_err() { break "connection lost".into(); }
                    }
                },
                msg = client.recv() => match msg {
                    Some(ServerMsg::Error { message }) => {
                        // Told off while connected (for example removed on the laptop): do not keep knocking.
                        on_event(SessionEvent::Refused { message });
                        return;
                    }
                    Some(m) => on_event(SessionEvent::Message(m)),
                    None => break "the laptop closed the connection".to_string(),
                },
            }
        };
        on_event(SessionEvent::Disconnected { reason });
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

fn queue(pending: &mut VecDeque<(u32, Vec<f32>)>, seq: &mut u32, frame: Vec<f32>) {
    *seq = seq.wrapping_add(1);
    pending.push_back((*seq, frame));
    while pending.len() > MAX_PENDING_FRAMES {
        pending.pop_front(); // the oldest is given up first; the laptop counts the gap as lost
    }
}

enum Fail {
    /// Worth trying again.
    Down(String),
    /// The laptop said no: trying again would not help.
    Refused(String),
}

async fn open(cfg: &mut SessionConfig, on_event: &Arc<dyn Fn(SessionEvent) + Send + Sync>) -> Result<Client, Fail> {
    let mut c = connect(&cfg.addr, &cfg.fingerprint).await.map_err(|e| {
        // A certificate that is not the paired one will not fix itself.
        if e.contains("not the laptop") { Fail::Refused("This is not the laptop that was paired. Scan the code on your laptop again.".into()) } else { Fail::Down(e) }
    })?;
    let hello = match (&cfg.key, &cfg.secret) {
        (Some(key), _) => ClientMsg::Hello { key: key.clone(), version: VERSION },
        (None, Some(secret)) => ClientMsg::Pair { secret: secret.clone(), name: cfg.name.clone(), version: VERSION },
        (None, None) => return Err(Fail::Refused("This phone is not paired yet.".into())),
    };
    c.send(&hello).await.map_err(Fail::Down)?;
    loop {
        match c.recv().await {
            Some(ServerMsg::Paired { key }) => {
                cfg.key = Some(key.clone());
                cfg.secret = None;
                on_event(SessionEvent::Paired { key });
            }
            Some(ServerMsg::Welcome { listening, .. }) => {
                on_event(SessionEvent::Connected { listening });
                return Ok(c);
            }
            Some(ServerMsg::Error { message }) => return Err(Fail::Refused(message)),
            Some(_) => {}
            None => return Err(Fail::Down("the laptop closed the connection".into())),
        }
    }
}
