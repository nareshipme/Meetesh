use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use parking_lot::Mutex;

use meetesh_core::db::{Db, Device};
use meetesh_core::sync::live_span::LiveSpan;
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
/// Longest stretch of silence put in for frames that never arrived (samples).
const MAX_FILLED_GAP: u64 = 16_000 * 60;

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
    /// The live frames that went into the recording using the phone as its microphone (see `live_span`).
    span: Arc<Mutex<Option<LiveSpan>>>,
    late_dir: Mutex<Option<std::path::PathBuf>>,
}

/// The address other devices on this network can reach this computer at: the Wi-Fi or Ethernet address, not a VPN's.
/// (Asking the system which interface it would use for the internet gives the VPN's address while one is on, such as
/// Tailscale's 100.x, which a phone on the Wi-Fi cannot reach.)
pub fn lan_address() -> Option<Ipv4Addr> {
    let ifaces: Vec<(String, Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) => Some((i.name.clone(), ip)),
            _ => None,
        })
        .collect();
    pick_lan_address(default_route_address(), &ifaces)
}

/// The address of the interface the system would use for the internet. No packet is sent: connecting a UDP socket
/// only makes the system pick the interface.
fn default_route_address() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?; // a documentation address: nothing is there, nothing is sent
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}

/// VPN and tunnel interfaces by name (macOS utun, Linux tun/wg/tailscale, ZeroTier, PPP, IPsec).
fn is_tunnel(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["utun", "tun", "tap", "wg", "tailscale", "zt", "ppp", "ipsec", "gif", "stf", "nordlynx", "proton"].iter().any(|p| n.starts_with(p))
}

/// Private home/office ranges (192.168/16, 10/8, 172.16/12). 100.64/10 (carrier NAT, used by Tailscale) is not one.
fn is_private_lan(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168)
}

/// Choose the address for the pairing code. The default route's address when it is a private address on a real
/// interface; otherwise the first private address on a real interface; otherwise any usable address on a real
/// interface; the default route's address as a last resort (better than nothing on unusual networks).
fn pick_lan_address(default: Option<Ipv4Addr>, ifaces: &[(String, Ipv4Addr)]) -> Option<Ipv4Addr> {
    let usable = |ip: &Ipv4Addr| !ip.is_unspecified() && !ip.is_loopback() && !ip.is_link_local();
    let real: Vec<Ipv4Addr> = ifaces.iter().filter(|(n, ip)| !is_tunnel(n) && usable(ip)).map(|(_, ip)| *ip).collect();
    if let Some(d) = default.filter(|d| real.contains(d) && is_private_lan(*d)) {
        return Some(d);
    }
    real.iter().copied().find(|ip| is_private_lan(*ip))
        .or_else(|| real.first().copied())
        .or(default.filter(usable))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

impl Service {
    pub fn new(identity: Identity, db: Arc<Mutex<Db>>, on_event: OnEvent) -> Service {
        Service { identity, db, offer: Arc::new(Mutex::new(None)), handle: Mutex::new(None), connected: Arc::new(Mutex::new(BTreeSet::new())), on_event, sink: Arc::new(Mutex::new(None)), span: Arc::new(Mutex::new(None)), late_dir: Mutex::new(None) }
    }

    /// Where audio a phone sends late (catching up) is saved. Without a folder, phones are not asked for late audio and
    /// keep their copy. Takes effect the next time listening starts.
    pub fn set_late_audio_dir(&self, dir: Option<std::path::PathBuf>) {
        *self.late_dir.lock() = dir;
    }

    /// The folder late audio is saved in, if set.
    pub fn late_audio_dir(&self) -> Option<std::path::PathBuf> {
        self.late_dir.lock().clone()
    }

    /// The meetings recorded from one phone session, with where their frames sit.
    pub fn phone_sources_of(&self, device_id: i64, session: &str) -> Result<Vec<(i64, meetesh_core::db::PhoneSource)>, String> {
        self.db.lock().phone_sources_of(device_id, session).map_err(|e| e.to_string())
    }

    /// Put frames `[from, to)` back among the late stretches that wait for a meeting.
    pub fn keep_late_waiting(&self, device_id: i64, session: &str, from: u32, to: u32) -> Result<(), String> {
        self.db.lock().phone_late_add(device_id, session, from, to).map_err(|e| e.to_string())
    }

    /// Take the late stretches that have grown to at least `min_frames` frames and are not yet a meeting.
    pub fn take_late_stretches(&self, min_frames: u32) -> Result<Vec<(i64, String, u32, u32)>, String> {
        self.db.lock().phone_late_take(min_frames).map_err(|e| e.to_string())
    }

    /// Start listening on all network interfaces. `preferred_port` is tried first (so a phone paired earlier finds the
    /// laptop at the same place); if it is taken, the system chooses one. Starting twice does nothing.
    pub async fn start(&self, preferred_port: u16) -> Result<u16, String> {
        if let Some(h) = self.handle.lock().as_ref() {
            return Ok(h.addr.port());
        }
        let (tx, mut rx) = mpsc::unbounded_channel();
        let any = |p: u16| SocketAddr::from(([0, 0, 0, 0], p));
        let handle = match Server::start(any(preferred_port), &self.identity, self.db.clone(), self.offer.clone(), tx.clone()).await {
            Ok(h) => h,
            Err(_) => Server::start(any(0), &self.identity, self.db.clone(), self.offer.clone(), tx).await?,
        };
        if let Some(dir) = self.late_dir.lock().clone() {
            let store = meetesh_core::sync::session_audio::SessionAudio::new(dir);
            let db = self.db.clone();
            handle.set_late_sink(Some(Arc::new(move |device, session, seq, samples| {
                // Saved on disk first, then noted as waiting for a meeting; only then does the phone hear it is held.
                let saved = store.put(device, session, seq, samples).and_then(|_| db.lock().phone_late_add(device, session, seq, seq + 1));
                if let Err(e) = &saved {
                    eprintln!("phone: could not save late audio: {e}");
                }
                saved.is_ok()
            })));
        }
        let port = handle.addr.port();
        let (connected, on_event, sink, span) = (self.connected.clone(), self.on_event.clone(), self.sink.clone(), self.span.clone());
        tokio::spawn(async move {
            while let Some(e) = rx.recv().await {
                match &e {
                    Event::Connected { device_id, .. } => {
                        connected.lock().insert(*device_id);
                    }
                    Event::Disconnected { device_id } => {
                        connected.lock().remove(device_id);
                    }
                    Event::Audio { device_id, session, seq, samples, lost } => {
                        let f = sink.lock().clone();
                        if let Some(f) = f {
                            let gap = samples.len() as u64 * *lost;
                            LiveSpan::note(&mut span.lock(), *device_id, session.as_deref(), *seq, *lost, gap > MAX_FILLED_GAP);
                            if *lost > 0 {
                                // what was lost becomes silence, at most a minute of it
                                let n = gap.min(MAX_FILLED_GAP) as usize;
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
        *self.handle.lock() = Some(handle);
        Ok(port)
    }

    /// Stop listening and drop every connection. A pairing code that was showing stops working.
    pub fn stop(&self) {
        *self.handle.lock() = None; // dropping the handle stops the server
        *self.offer.lock() = None;
        self.connected.lock().clear();
    }

    /// Where phone audio goes (the recording that uses the phone as its microphone), or None to drop it.
    pub fn set_audio_sink(&self, sink: Option<AudioSink>) {
        if sink.is_some() {
            *self.span.lock() = None; // a new recording starts a new run of frames
        }
        *self.sink.lock() = sink;
    }

    /// The live frames that went into the recording that used the phone as its microphone, as far as they stayed one
    /// unbroken run. It stays readable after the sink is taken away, until the next recording starts.
    pub fn live_span(&self) -> Option<LiveSpan> {
        self.span.lock().clone()
    }

    /// Whether at least one phone is connected now.
    pub fn any_connected(&self) -> bool {
        !self.connected.lock().is_empty()
    }

    pub fn running(&self) -> bool {
        self.handle.lock().is_some()
    }

    /// A new one-time pairing code (the old one stops working). Needs the listener to be running and a network address.
    pub fn new_offer(&self) -> Result<OfferInfo, String> {
        let port = self.handle.lock().as_ref().map(|h| h.addr.port()).ok_or("Phone connections are off.")?;
        let host = lan_address().ok_or("This computer has no address on a local network. Join the same Wi-Fi as the phone, or start a hotspot.")?;
        let offer = PairingOffer::new(now()).map_err(|e| e.to_string())?;
        let info = OfferInfo {
            uri: PairPayload { host: host.to_string(), port, secret: offer.secret().to_string(), fingerprint: self.identity.fingerprint() }.to_uri(),
            expires_at: offer.expires_at(),
        };
        *self.offer.lock() = Some(offer);
        Ok(info)
    }

    pub fn status(&self) -> Result<Status, String> {
        let devices = self.db.lock().devices().map_err(|e| e.to_string())?;
        let port = self.handle.lock().as_ref().map(|h| h.addr.port());
        Ok(Status {
            running: port.is_some(),
            port,
            address: lan_address().map(|a| a.to_string()),
            fingerprint: self.identity.fingerprint(),
            devices,
            connected: self.connected.lock().iter().copied().collect(),
        })
    }

    /// Remove a phone: it cannot connect again and is dropped if it is connected now.
    pub fn revoke(&self, id: i64) -> Result<(), String> {
        self.db.lock().revoke_device(id).map_err(|e| e.to_string())
    }

    /// Send a short text to every connected phone.
    pub fn send(&self, m: meetesh_core::sync::protocol::ServerMsg) {
        if let Some(h) = self.handle.lock().as_ref() {
            h.send(m);
        }
    }

    /// Send to one phone only.
    pub fn send_to(&self, device_id: i64, m: meetesh_core::sync::protocol::ServerMsg) {
        if let Some(h) = self.handle.lock().as_ref() {
            h.send_to(device_id, m);
        }
    }
}

#[cfg(test)]
mod lan_address_tests {
    use super::pick_lan_address;
    use std::net::Ipv4Addr;

    fn ip(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn a_vpn_address_is_not_put_in_the_pairing_code() {
        // Tailscale on a Mac: the default route goes through utun with a 100.x address.
        let ifaces = vec![("lo0".into(), ip("127.0.0.1")), ("en0".into(), ip("192.168.1.23")), ("utun4".into(), ip("100.101.102.103"))];
        assert_eq!(pick_lan_address(Some(ip("100.101.102.103")), &ifaces), Some(ip("192.168.1.23")));
    }

    #[test]
    fn a_company_vpn_with_a_10_address_is_skipped_by_its_interface() {
        let ifaces = vec![("en0".into(), ip("192.168.0.9")), ("utun2".into(), ip("10.8.0.4"))];
        assert_eq!(pick_lan_address(Some(ip("10.8.0.4")), &ifaces), Some(ip("192.168.0.9")));
    }

    #[test]
    fn without_a_vpn_the_default_route_wins() {
        let ifaces = vec![("en0".into(), ip("10.0.0.5")), ("bridge100".into(), ip("192.168.64.1"))];
        assert_eq!(pick_lan_address(Some(ip("10.0.0.5")), &ifaces), Some(ip("10.0.0.5")));
    }

    #[test]
    fn link_local_and_loopback_are_never_chosen() {
        let ifaces = vec![("lo".into(), ip("127.0.0.1")), ("en5".into(), ip("169.254.3.4"))];
        assert_eq!(pick_lan_address(None, &ifaces), None);
    }
}
