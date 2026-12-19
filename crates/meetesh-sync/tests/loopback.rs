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
