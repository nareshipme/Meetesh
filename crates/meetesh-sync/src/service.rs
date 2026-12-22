use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};

use meetesh_core::db::{Db, Device};
use meetesh_core::sync::pairing::{PairPayload, PairingOffer};
use serde::Serialize;
use tokio::sync::mpsc;

use crate::{Event, Identity, Server, ServerHandle};

/// What the Settings screen shows.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub running: bool,
    pub port: Option<u16>,
    /// Where the laptop is on the local network (None when it has no network address).
    pub address: Option<String>,
    pub fingerprint: String,
    pub devices: Vec<Device>,
    /// Ids of the phones connected right now.
    pub connected: Vec<i64>,
}

/// A pairing code to show: the text the QR code carries and when it stops working (Unix seconds).
#[derive(Debug, Clone, Serialize)]
pub struct OfferInfo {
    pub uri: String,
    pub expires_at: i64,
}

type OnEvent = Arc<dyn Fn(Event) + Send + Sync>;
/// Receives phone audio (16 kHz mono) in order, with silence where frames were lost, so it stays on the same clock.
pub type AudioSink = Arc<dyn Fn(&[f32]) + Send + Sync>;

/// Everything the app needs from the phone receiver in one place: switch it on and off, make pairing codes, list and
/// remove phones. The app shell only calls this and passes the events on.
pub struct Service {
    identity: Identity,
    db: Arc<Mutex<Db>>,
    offer: Arc<Mutex<Option<PairingOffer>>>,
    handle: Mutex<Option<ServerHandle>>,
    connected: Arc<Mutex<BTreeSet<i64>>>,
    on_event: OnEvent,
    sink: Arc<Mutex<Option<AudioSink>>>,
    late_dir: Mutex<Option<std::path::PathBuf>>,
}

/// The address other devices on this network can reach this computer at. No packet is sent: connecting a UDP socket
/// only makes the system pick the interface it would use.
pub fn lan_address() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // a documentation address: nothing is there, nothing is sent
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() && !ip.is_loopback() => Some(ip),
        _ => None,
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Service {
    pub fn new(identity: Identity, db: Arc<Mutex<Db>>, on_event: OnEvent) -> Service {
        Service { identity, db, offer: Arc::new(Mutex::new(None)), handle: Mutex::new(None), connected: Arc::new(Mutex::new(BTreeSet::new())), on_event, sink: Arc::new(Mutex::new(None)), late_dir: Mutex::new(None) }
    }

    /// Where audio a phone sends late (catching up) is saved. Without a folder, phones are not asked for late audio and
    /// keep their copy. Takes effect the next time listening starts.
    pub fn set_late_audio_dir(&self, dir: Option<std::path::PathBuf>) {
        *self.late_dir.lock().unwrap() = dir;
    }

    /// The folder late audio is saved in, if set.
    pub fn late_audio_dir(&self) -> Option<std::path::PathBuf> {
        self.late_dir.lock().unwrap().clone()
    }

    /// Take the late stretches that have grown to at least `min_frames` frames and are not yet a meeting.
    pub fn take_late_stretches(&self, min_frames: u32) -> Result<Vec<(i64, String, u32, u32)>, String> {
        self.db.lock().unwrap().phone_late_take(min_frames).map_err(|e| e.to_string())
    }

    /// Start listening on all network interfaces. `preferred_port` is tried first (so a phone paired earlier finds the
    /// laptop at the same place); if it is taken, the system chooses one. Starting twice does nothing.
    pub async fn start(&self, preferred_port: u16) -> Result<u16, String> {
        if let Some(h) = self.handle.lock().unwrap().as_ref() {
            return Ok(h.addr.port());
        }
        let (tx, mut rx) = mpsc::unbounded_channel();
        let any = |p: u16| SocketAddr::from(([0, 0, 0, 0], p));
        let handle = match Server::start(any(preferred_port), &self.identity, self.db.clone(), self.offer.clone(), tx.clone()).await {
            Ok(h) => h,
            Err(_) => Server::start(any(0), &self.identity, self.db.clone(), self.offer.clone(), tx).await?,
        };
        if let Some(dir) = self.late_dir.lock().unwrap().clone() {
            let store = meetesh_core::sync::session_audio::SessionAudio::new(dir);
            let db = self.db.clone();
            handle.set_late_sink(Some(Arc::new(move |device, session, seq, samples| {
                // Saved on disk first, then noted as waiting for a meeting; only then does the phone hear it is held.
                let saved = store.put(device, session, seq, samples).and_then(|_| db.lock().unwrap().phone_late_add(device, session, seq, seq + 1));
                if let Err(e) = &saved {
                    eprintln!("phone: could not save late audio: {e}");
                }
                saved.is_ok()
            })));
        }
        let port = handle.addr.port();
        let (connected, on_event, sink) = (self.connected.clone(), self.on_event.clone(), self.sink.clone());
        tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                match &e {
                    Event::Connected { device_id, .. } => {
                        connected.lock().unwrap().insert(*device_id);
                    }
                    Event::Disconnected { device_id } => {
                        connected.lock().unwrap().remove(device_id);
                    }
                    Event::Audio { samples, lost, .. } => {
                        let f = sink.lock().unwrap().clone();
                        if let Some(f) = f {
                            if *lost > 0 {
                                // what was lost becomes silence, at most a minute of it
                                let n = (samples.len() as u64 * *lost).min(16_000 * 60) as usize;
                                f(&vec![0.0; n]);
                            }
                            f(samples);
                        }
                    }
                    _ => {}
                }
                on_event(e);
            }
        });
        *self.handle.lock().unwrap() = Some(handle);
        Ok(port)
    }

    /// Stop listening and drop every connection. A pairing code that was showing stops working.
    pub fn stop(&self) {
        *self.handle.lock().unwrap() = None; // dropping the handle stops the server
        *self.offer.lock().unwrap() = None;
        self.connected.lock().unwrap().clear();
    }

    /// Where phone audio goes (the recording that uses the phone as its microphone), or None to drop it.
    pub fn set_audio_sink(&self, sink: Option<AudioSink>) {
        *self.sink.lock().unwrap() = sink;
    }

    /// Whether at least one phone is connected now.
    pub fn any_connected(&self) -> bool {
        !self.connected.lock().unwrap().is_empty()
    }

    pub fn running(&self) -> bool {
        self.handle.lock().unwrap().is_some()
    }

    /// A new one-time pairing code (the old one stops working). Needs the listener to be running and a network address.
    pub fn new_offer(&self) -> Result<OfferInfo, String> {
        let port = self.handle.lock().unwrap().as_ref().map(|h| h.addr.port()).ok_or("Phone connections are off.")?;
        let host = lan_address().ok_or("This computer has no address on a local network. Join the same Wi-Fi as the phone, or start a hotspot.")?;
        let offer = PairingOffer::new(now()).map_err(|e| e.to_string())?;
        let info = OfferInfo {
            uri: PairPayload { host: host.to_string(), port, secret: offer.secret().to_string(), fingerprint: self.identity.fingerprint() }.to_uri(),
            expires_at: offer.expires_at(),
        };
        *self.offer.lock().unwrap() = Some(offer);
        Ok(info)
    }

    pub fn status(&self) -> Result<Status, String> {
        let devices = self.db.lock().unwrap().devices().map_err(|e| e.to_string())?;
        let port = self.handle.lock().unwrap().as_ref().map(|h| h.addr.port());
        Ok(Status {
            running: port.is_some(),
            port,
            address: lan_address().map(|a| a.to_string()),
            fingerprint: self.identity.fingerprint(),
            devices,
            connected: self.connected.lock().unwrap().iter().copied().collect(),
        })
    }

    /// Remove a phone: it cannot connect again and is dropped if it is connected now.
    pub fn revoke(&self, id: i64) -> Result<(), String> {
        self.db.lock().unwrap().revoke_device(id).map_err(|e| e.to_string())
    }

    /// Send a short text to every connected phone.
    pub fn send(&self, m: meetesh_core::sync::protocol::ServerMsg) {
        if let Some(h) = self.handle.lock().unwrap().as_ref() {
            h.send(m);
        }
    }

    /// Send to one phone only.
    pub fn send_to(&self, device_id: i64, m: meetesh_core::sync::protocol::ServerMsg) {
        if let Some(h) = self.handle.lock().unwrap().as_ref() {
            h.send_to(device_id, m);
        }
    }
}
