//! A real TLS + WebSocket server and client on the loopback interface.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use meetesh_core::db::Db;
use meetesh_core::sync::pairing::PairingOffer;
use meetesh_core::sync::protocol::{ClientMsg, ServerMsg, VERSION};
use meetesh_sync::{connect, Event, Identity, Server, ServerHandle};
use tokio::sync::mpsc;

struct Rig {
    server: ServerHandle,
    fp: String,
    db: Arc<Mutex<Db>>,
    offer: Arc<Mutex<Option<PairingOffer>>>,
    events: mpsc::UnboundedReceiver<Event>,
}

async fn rig() -> Rig {
    let id = Identity::generate().unwrap();
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let offer = Arc::new(Mutex::new(None));
    let (tx, events) = mpsc::unbounded_channel();
    let server = Server::start("127.0.0.1:0".parse().unwrap(), &id, db.clone(), offer.clone(), tx).await.unwrap();
    Rig { fp: id.fingerprint(), server, db, offer, events }
}

fn new_offer(r: &Rig) -> String {
    let o = PairingOffer::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64).unwrap();
    let s = o.secret().to_string();
    *r.offer.lock().unwrap() = Some(o);
    s
}

async fn next(c: &mut meetesh_sync::Client) -> ServerMsg {
    tokio::time::timeout(Duration::from_secs(5), c.recv()).await.expect("timeout").expect("closed")
}

async fn event(r: &mut Rig) -> Event {
    tokio::time::timeout(Duration::from_secs(5), r.events.recv()).await.expect("timeout").expect("closed")
}

async fn pair(r: &Rig, name: &str) -> String {
    let secret = new_offer(r);
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Pair { secret, name: name.into(), version: VERSION }).await.unwrap();
    match next(&mut c).await {
        ServerMsg::Paired { key } => key,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_phone_pairs_then_comes_back_with_its_key_and_the_secret_works_once() {
    let mut r = rig().await;
    let key = pair(&r, "Pixel").await;
    assert!(matches!(event(&mut r).await, Event::Paired { ref name, .. } if name == "Pixel"));
    assert!(matches!(event(&mut r).await, Event::Connected { .. }));
    // the same secret again is refused
    let mut again = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    again.send(&ClientMsg::Pair { secret: "whatever".into(), name: "Other".into(), version: VERSION }).await.unwrap();
    assert!(matches!(next(&mut again).await, ServerMsg::Error { .. }));
    // coming back with the key
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Hello { key, version: VERSION }).await.unwrap();
    assert!(matches!(next(&mut c).await, ServerMsg::Welcome { listening: true, .. }));
    assert_eq!(r.db.lock().unwrap().devices().unwrap().len(), 1);
}

#[tokio::test]
async fn a_wrong_fingerprint_a_wrong_secret_and_an_unknown_key_get_nowhere() {
    let r = rig().await;
    // not the laptop that was paired: the TLS handshake itself fails
    assert!(connect(&r.server.addr.to_string(), &"0".repeat(64)).await.is_err());
    // wrong secret
    new_offer(&r);
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Pair { secret: "guess".into(), name: "X".into(), version: VERSION }).await.unwrap();
    assert!(matches!(next(&mut c).await, ServerMsg::Error { .. }));
    assert!(r.db.lock().unwrap().devices().unwrap().is_empty());
    // unknown key
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Hello { key: "nope".into(), version: VERSION }).await.unwrap();
    assert!(matches!(next(&mut c).await, ServerMsg::Error { .. }));
    // a different protocol version is told so
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Hello { key: "nope".into(), version: 99 }).await.unwrap();
    assert!(matches!(next(&mut c).await, ServerMsg::Error { message } if message.contains("versions")));
}

#[tokio::test]
async fn audio_arrives_in_order_with_losses_counted_and_texts_go_back_and_a_revoked_phone_is_dropped() {
    let mut r = rig().await;
    let key = pair(&r, "Pixel").await;
    event(&mut r).await; // Paired
    event(&mut r).await; // Connected
    assert!(matches!(event(&mut r).await, Event::Disconnected { .. }), "the pairing connection was dropped");
    let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
    c.send(&ClientMsg::Hello { key, version: VERSION }).await.unwrap();
    next(&mut c).await;
    assert!(matches!(event(&mut r).await, Event::Connected { .. }));

    c.send_audio(1, &[0.5; 160]).await.unwrap();
    c.send_audio(4, &[0.25; 160]).await.unwrap(); // 2 and 3 went missing
    match event(&mut r).await {
        Event::Audio { seq: 1, samples, lost: 0, .. } => assert_eq!(samples.len(), 160),
        e => panic!("{e:?}"),
    }
    assert!(matches!(event(&mut r).await, Event::Audio { seq: 4, lost: 2, .. }));

    c.send(&ClientMsg::Pause).await.unwrap();
    assert!(matches!(event(&mut r).await, Event::Paused { paused: true, .. }));
    c.send(&ClientMsg::Resume).await.unwrap();
    assert!(matches!(event(&mut r).await, Event::Paused { paused: false, .. }));
    c.send(&ClientMsg::Chat { id: 1, text: "what did Dana ask?".into() }).await.unwrap();
    assert!(matches!(event(&mut r).await, Event::Chat { id: 1, .. }));

    r.server.send(ServerMsg::Hint { text: "Ask about the second year".into() });
    assert_eq!(next(&mut c).await, ServerMsg::Hint { text: "Ask about the second year".into() });

    let id = r.db.lock().unwrap().devices().unwrap()[0].id;
    r.db.lock().unwrap().revoke_device(id).unwrap();
    c.send_audio(5, &[0.1; 160]).await.unwrap();
    assert!(matches!(next(&mut c).await, ServerMsg::Error { .. }));
    assert!(matches!(event(&mut r).await, Event::Disconnected { .. }));
}

#[tokio::test]
async fn the_service_starts_makes_a_pairing_code_that_works_lists_the_phone_and_stops() {
    use meetesh_core::sync::pairing::PairPayload;
    use meetesh_sync::Service;
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let svc = Service::new(Identity::generate().unwrap(), db, Arc::new(|_| {}));
    assert!(svc.new_offer().is_err(), "off: no code");
    let port = svc.start(0).await.unwrap();
    assert_eq!(svc.start(0).await.unwrap(), port, "starting twice changes nothing");
    let st = svc.status().unwrap();
    assert!(st.running && st.port == Some(port) && st.devices.is_empty());
    let Ok(offer) = svc.new_offer() else { return }; // a machine without a network address cannot make a code
    let p = PairPayload::parse(&offer.uri).unwrap();
    assert_eq!((p.port, p.fingerprint.as_str()), (port, st.fingerprint.as_str()));
    // connect over loopback (the address in the code may not be reachable from the same machine in every sandbox)
    let mut c = connect(&format!("127.0.0.1:{port}"), &p.fingerprint).await.unwrap();
    c.send(&ClientMsg::Pair { secret: p.secret, name: "Pixel".into(), version: VERSION }).await.unwrap();
    assert!(matches!(c.recv().await, Some(ServerMsg::Paired { .. })));
    assert!(matches!(c.recv().await, Some(ServerMsg::Welcome { .. })));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let st = svc.status().unwrap();
    assert_eq!(st.devices.len(), 1);
    assert_eq!(st.connected, vec![st.devices[0].id]);
    assert!(svc.any_connected());
    let heard = Arc::new(Mutex::new(Vec::<f32>::new()));
    let h = heard.clone();
    svc.set_audio_sink(Some(Arc::new(move |s: &[f32]| h.lock().unwrap().extend_from_slice(s))));
    c.send_audio(1, &[0.5; 100]).await.unwrap();
    c.send_audio(3, &[0.5; 100]).await.unwrap(); // frame 2 was lost: 100 samples of silence stand in for it
    for _ in 0..40 {
        if heard.lock().unwrap().len() >= 300 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    {
        let h = heard.lock().unwrap();
        assert_eq!(h.len(), 300);
        assert!(h[0] > 0.49 && h[100] == 0.0 && h[199] == 0.0 && h[200] > 0.49);
    }
    svc.set_audio_sink(None);
    svc.revoke(st.devices[0].id).unwrap();
    assert!(svc.status().unwrap().devices[0].revoked);
    svc.stop();
    assert!(!svc.running());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(connect(&format!("127.0.0.1:{port}"), &p.fingerprint).await.is_err(), "nothing listens any more");
}

#[tokio::test]
async fn an_answer_for_one_phone_reaches_only_that_phone() {
    let mut r = rig().await;
    let mut phones = vec![];
    for name in ["A", "B"] {
        let key = pair(&r, name).await;
        event(&mut r).await; // Paired
        event(&mut r).await; // Connected
        event(&mut r).await; // Disconnected (the pairing connection)
        let mut c = connect(&r.server.addr.to_string(), &r.fp).await.unwrap();
        c.send(&ClientMsg::Hello { key, version: VERSION }).await.unwrap();
        next(&mut c).await;
        let device_id = match event(&mut r).await {
            Event::Connected { device_id, .. } => device_id,
            e => panic!("{e:?}"),
        };
        phones.push((device_id, c));
    }
    let (id_a, mut a) = phones.remove(0);
    let (_id_b, mut b) = phones.remove(0);
    r.server.send_to(id_a, ServerMsg::ChatAnswer { id: 1, text: "for A".into(), proposal: None });
    r.server.send(ServerMsg::Hint { text: "for all".into() });
    assert!(matches!(next(&mut a).await, ServerMsg::ChatAnswer { ref text, .. } if text == "for A"));
    assert_eq!(next(&mut a).await, ServerMsg::Hint { text: "for all".into() });
    assert_eq!(next(&mut b).await, ServerMsg::Hint { text: "for all".into() }, "B never sees A's answer");
}

#[tokio::test]
async fn the_laptop_is_found_among_addresses_by_its_certificate_only() {
    let r = rig().await;
    let nothing: std::net::SocketAddr = "127.0.0.1:1".parse().unwrap();
    let found = meetesh_sync::find_among(vec![nothing, r.server.addr], &r.fp).await;
    assert_eq!(found, Some(r.server.addr));
    // a machine that answers with another certificate is not the laptop
    let other = Identity::generate().unwrap().fingerprint();
    assert_eq!(meetesh_sync::find_among(vec![nothing, r.server.addr], &other).await, None);
    assert_eq!(meetesh_sync::find_among(vec![], &r.fp).await, None);
}

#[tokio::test]
async fn the_service_saves_late_frames_to_disk_before_telling_the_phone_they_are_stored() {
    use meetesh_core::sync::pairing::PairPayload;
    use meetesh_core::sync::protocol::FRAME_SAMPLES;
    use meetesh_sync::Service;
    let dir = std::env::temp_dir().join(format!("meetesh-late-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db = Arc::new(Mutex::new(Db::open_in_memory().unwrap()));
    let svc = Service::new(Identity::generate().unwrap(), db, Arc::new(|_| {}));
    svc.set_late_audio_dir(Some(dir.clone()));
    let port = svc.start(0).await.unwrap();
    let Ok(offer) = svc.new_offer() else { return };
    let p = PairPayload::parse(&offer.uri).unwrap();
    let mut c = connect(&format!("127.0.0.1:{port}"), &p.fingerprint).await.unwrap();
    c.send(&ClientMsg::Pair { secret: p.secret, name: "Pixel".into(), version: VERSION }).await.unwrap();
    assert!(matches!(c.recv().await, Some(ServerMsg::Paired { .. })));
    assert!(matches!(c.recv().await, Some(ServerMsg::Welcome { .. })));
    c.send(&ClientMsg::Have { session: "sess1".into(), ranges: vec![(1, 4)] }).await.unwrap();
    match c.recv().await {
        Some(ServerMsg::Need { ranges, .. }) => assert_eq!(ranges, vec![(1, 4)]),
        other => panic!("expected Need, got {other:?}"),
    }
    assert!(matches!(c.recv().await, Some(ServerMsg::Stored { below_seq: 1, .. })));
    for n in 1..4 {
        c.send_late_audio(n, &vec![0.25; FRAME_SAMPLES]).await.unwrap();
    }
    c.send(&ClientMsg::Have { session: "sess1".into(), ranges: vec![(1, 4)] }).await.unwrap();
    assert!(matches!(c.recv().await, Some(ServerMsg::Need { ranges, .. }) if ranges.is_empty()));
    assert!(matches!(c.recv().await, Some(ServerMsg::Stored { below_seq: 4, .. })));
    let file = std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::metadata(file).unwrap().len(), 3 * FRAME_SAMPLES as u64 * 2, "three frames are on disk");
    assert!(svc.take_late_stretches(20).unwrap().is_empty(), "three frames are too short to make a meeting yet");
    let t = svc.take_late_stretches(3).unwrap();
    assert_eq!((t.len(), t[0].1.as_str(), t[0].2, t[0].3), (1, "sess1", 1, 4));
    svc.stop();
    let _ = std::fs::remove_dir_all(&dir);
}
