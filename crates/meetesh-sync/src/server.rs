use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use meetesh_core::db::Db;
use meetesh_core::sync::pairing::PairingOffer;
use meetesh_core::sync::protocol::{decode_frame, ClientMsg, FrameCounter, ServerMsg, VERSION};
use meetesh_core::sync::ranges::Ranges;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

use crate::Identity;

/// What the laptop's app hears from the phones.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A phone paired for the first time.
    Paired { device_id: i64, name: String },
    Connected { device_id: i64, name: String },
    Disconnected { device_id: i64 },
    /// A chunk of audio (16 kHz mono) in order; `lost` frames went missing just before it.
    Audio { device_id: i64, seq: u32, samples: Vec<f32>, lost: u64 },
    /// A frame the phone sent late (catching up after the connection was down): frame number `seq` of listening
    /// session `session`. Not part of the live captions; each frame arrives once.
    LateAudio { device_id: i64, session: String, seq: u32, samples: Vec<f32> },
    /// The person paused or resumed listening on the phone.
    Paused { device_id: i64, paused: bool },
    Chat { device_id: i64, id: u32, text: String },
    Confirm { device_id: i64, id: u32, yes: bool },
}

/// Saves one late frame `(device, session, seq, samples)`; true when it is safely stored.
pub type LateSink = Arc<dyn Fn(i64, &str, u32, &[f32]) -> bool + Send + Sync>;

pub struct Server;

/// A running listener. Dropping it, or `stop()`, closes the listener and every connection.
pub struct ServerHandle {
    pub addr: SocketAddr,
    stop: watch::Sender<bool>,
    out: broadcast::Sender<(Option<i64>, ServerMsg)>,
    late_sink: Arc<Mutex<Option<LateSink>>>,
}

impl ServerHandle {
    /// Send a short text to every connected phone (points, a hint, a decision).
    pub fn send(&self, m: ServerMsg) {
        let _ = self.out.send((None, m));
    }
    /// Send to one phone only (an answer to its own question).
    pub fn send_to(&self, device_id: i64, m: ServerMsg) {
        let _ = self.out.send((Some(device_id), m));
    }
    /// Where late frames (a phone catching up) are saved. With no sink (the default) they are neither asked for nor
    /// taken. A frame counts as held, and so lets the phone delete its copy, only when the sink returned true.
    pub fn set_late_sink(&self, sink: Option<LateSink>) {
        *self.late_sink.lock().unwrap() = sink;
    }
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

impl Server {
    /// Listen on `addr` (use port 0 to let the system choose). `offer` is the pairing offer currently shown as a QR code,
    /// if any. `listening` is what a phone is told when it connects.
    pub async fn start(addr: SocketAddr, identity: &Identity, db: Arc<Mutex<Db>>, offer: Arc<Mutex<Option<PairingOffer>>>, events: mpsc::UnboundedSender<Event>) -> Result<ServerHandle, String> {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_der.clone()));
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(identity.cert_der.clone())], key)
            .map_err(|e| e.to_string())?;
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind(addr).await.map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let (stop_tx, stop_rx) = watch::channel(false);
        let (out_tx, _) = broadcast::channel(64);
        let out = out_tx.clone();
        let late_sink: Arc<Mutex<Option<LateSink>>> = Arc::new(Mutex::new(None));
        let late_flag = late_sink.clone();
        tokio::spawn(async move {
            let mut stop = stop_rx.clone();
            loop {
                tokio::select! {
                    _ = stop.changed() => break,
                    accepted = listener.accept() => {
                        let Ok((tcp, _)) = accepted else { continue };
                        let (acceptor, db, offer, events, late) = (acceptor.clone(), db.clone(), offer.clone(), events.clone(), late_flag.clone());
                        let (out_rx, stop) = (out.subscribe(), stop_rx.clone());
                        tokio::spawn(async move {
                            let _ = serve(tcp, acceptor, db, offer, events, out_rx, stop, late).await;
                        });
                    }
                }
            }
        });
        Ok(ServerHandle { addr, stop: stop_tx, out: out_tx, late_sink })
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

async fn serve(
    tcp: TcpStream,
    acceptor: tokio_rustls::TlsAcceptor,
    db: Arc<Mutex<Db>>,
    offer: Arc<Mutex<Option<PairingOffer>>>,
    events: mpsc::UnboundedSender<Event>,
    mut out: broadcast::Receiver<(Option<i64>, ServerMsg)>,
    mut stop: watch::Receiver<bool>,
    late_sink: Arc<Mutex<Option<LateSink>>>,
) -> Result<(), String> {
    let tls = acceptor.accept(tcp).await.map_err(|e| e.to_string())?;
    let mut ws = tokio_tungstenite::accept_async(tls).await.map_err(|e| e.to_string())?;

    // The first message decides who this is.
    let first = tokio::time::timeout(HELLO_TIMEOUT, ws.next()).await.map_err(|_| "no hello".to_string())?;
    let Some(Ok(Message::Text(text))) = first else { return Err("no hello".into()) };
    let say = |m: ServerMsg| Message::text(m.to_json());
    let (device_id, name) = match ClientMsg::parse(text.as_str()) {
        Ok(ClientMsg::Hello { key, version }) if version == VERSION => {
            let found = db.lock().unwrap().authenticate_device(&key, now());
            match found {
                Ok(Some(d)) => (d.id, d.name),
                _ => {
                    let _ = ws.send(say(ServerMsg::Error { message: "This phone is not paired with this laptop (or was removed). Pair it again.".into() })).await;
                    return Err("unknown key".into());
                }
            }
        }
        Ok(ClientMsg::Pair { secret, name, version }) if version == VERSION => {
            // Lock the offer, then the database, in that order, and never across an await.
            let redeemed = {
                let mut o = offer.lock().unwrap();
                match o.as_mut() {
                    Some(off) => off.redeem(&db.lock().unwrap(), &secret, &name, now()),
                    None => Err(meetesh_core::Error::Other("Nothing is waiting to pair.".into())),
                }
            };
            match redeemed {
                Ok(key) => {
                    let d = db.lock().unwrap().authenticate_device(&key, now()).ok().flatten();
                    let Some(d) = d else { return Err("paired but unknown".into()) };
                    ws.send(say(ServerMsg::Paired { key })).await.map_err(|e| e.to_string())?;
                    let _ = events.send(Event::Paired { device_id: d.id, name: d.name.clone() });
                    (d.id, d.name)
                }
                Err(e) => {
                    let _ = ws.send(say(ServerMsg::Error { message: e.to_string() })).await;
                    return Err("pairing refused".into());
                }
            }
        }
        Ok(ClientMsg::Hello { .. }) | Ok(ClientMsg::Pair { .. }) => {
            let _ = ws.send(say(ServerMsg::Error { message: "This phone app and the laptop app are different versions. Update the older one.".into() })).await;
            return Err("version".into());
        }
        _ => return Err("bad hello".into()),
    };
    ws.send(say(ServerMsg::Welcome { version: VERSION, listening: true })).await.map_err(|e| e.to_string())?;
    let _ = events.send(Event::Connected { device_id, name });

    let mut counter = FrameCounter::default();
    // Which frames of the phone's current listening session the laptop holds (told by its first `Have`).
    let mut session: Option<String> = None;
    let mut known = Ranges::new();
    let mut unsaved = 0u32;
    let save = |session: &Option<String>, known: &Ranges| {
        if let Some(s) = session {
            let _ = db.lock().unwrap().phone_frames_set(device_id, s, known);
        }
    };
    let result: Result<(), String> = async {
        loop {
            tokio::select! {
                _ = stop.changed() => return Ok(()),
                msg = out.recv() => match msg {
                    Ok((to, m)) => {
                        if to.is_none() || to == Some(device_id) {
                            ws.send(say(m)).await.map_err(|e| e.to_string())?;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {} // a slow phone misses old texts; the newest matter
                    Err(_) => return Ok(()),
                },
                incoming = ws.next() => match incoming {
                    None | Some(Ok(Message::Close(_))) | Some(Err(_)) => return Ok(()),
                    Some(Ok(Message::Binary(b))) => {
                        // A phone that was revoked while connected is dropped at its next frame.
                        if !db.lock().unwrap().devices().map(|v| v.iter().any(|d| d.id == device_id && !d.revoked)).unwrap_or(false) {
                            let _ = ws.send(say(ServerMsg::Error { message: "This phone was removed from the laptop.".into() })).await;
                            return Ok(());
                        }
                        let Ok((seq, late, samples)) = decode_frame(&b) else { continue };
                        if late {
                            // Catching up: only for a session the phone named, and only what is not held yet.
                            let sink = late_sink.lock().unwrap().clone();
                            if let (Some(sess), Some(sink)) = (&session, sink) {
                                if !known.contains(seq) && sink(device_id, sess, seq, &samples) {
                                    known.insert(seq, seq + 1);
                                    unsaved += 1;
                                    let _ = events.send(Event::LateAudio { device_id, session: sess.clone(), seq, samples });
                                }
                            }
                        } else {
                            let before = counter.lost;
                            if counter.accept(seq) {
                                // Already held (it came late first): not played twice.
                                let repeat = session.is_some() && known.contains(seq);
                                if session.is_some() && !repeat {
                                    known.insert(seq, seq + 1);
                                    unsaved += 1;
                                }
                                if !repeat {
                                    let _ = events.send(Event::Audio { device_id, seq, samples, lost: counter.lost - before });
                                }
                            }
                        }
                        if unsaved >= 20 {
                            save(&session, &known);
                            unsaved = 0;
                        }
                    }
                    Some(Ok(Message::Text(t))) => match ClientMsg::parse(t.as_str()) {
                        Ok(ClientMsg::Pause) => { let _ = events.send(Event::Paused { device_id, paused: true }); }
                        Ok(ClientMsg::Resume) => { let _ = events.send(Event::Paused { device_id, paused: false }); }
                        Ok(ClientMsg::Chat { id, text }) => { let _ = events.send(Event::Chat { device_id, id, text }); }
                        Ok(ClientMsg::Confirm { id, yes }) => { let _ = events.send(Event::Confirm { device_id, id, yes }); }
                        Ok(ClientMsg::Have { session: name, ranges }) if !name.is_empty() && name.len() <= 64 => {
                            // A new connection (or an upload that finished) says what the phone holds: remember what we
                            // hold, ask for the difference, and say how far everything is safe.
                            save(&session, &known);
                            known = db.lock().unwrap().phone_frames(device_id, &name).unwrap_or_default();
                            unsaved = 0;
                            let need = if late_sink.lock().unwrap().is_some() { known.lacking_from(&Ranges::from_pairs(ranges)) } else { Ranges::new() };
                            let below_seq = known.contiguous_from(1);
                            session = Some(name.clone());
                            ws.send(say(ServerMsg::Need { session: name.clone(), ranges: need.pairs().to_vec() })).await.map_err(|e| e.to_string())?;
                            ws.send(say(ServerMsg::Stored { session: name, below_seq })).await.map_err(|e| e.to_string())?;
                        }
                        _ => {}
                    },
                    Some(Ok(_)) => {}
                },
            }
        }
    }
    .await;
    save(&session, &known);
    let _ = events.send(Event::Disconnected { device_id });
    result
}
