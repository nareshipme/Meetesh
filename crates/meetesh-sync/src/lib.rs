//! The laptop side (and a test client) of the phone companion on the local network.
//!
//! A phone connects over TLS to a self-signed certificate it already knows by fingerprint (from the QR code), speaks
//! WebSocket, and first either pairs (with the one-time secret) or says who it is (with its key). After that audio
//! frames come in and short texts go out. Everything that decides something (who may pair, which key is valid, how
//! frames are read) lives in `meetesh_core::sync` and is tested there; this crate only moves bytes.

mod client;
mod discover;
mod identity;
mod phone_app;
mod server;
mod service;
mod session;

pub use phone_app::{ChatLine, PairedLaptop, PhoneAppState, PhoneModel};
pub mod file_store;
pub use file_store::FileStore;
pub use session::{new_session_id, FrameStore, MemoryStore, PhoneSession, SessionConfig, SessionEvent, Store};
pub use client::{connect, Client};
pub use discover::{find_among, find_laptop, neighbours};
pub use identity::Identity;
pub use service::{lan_address, AudioSink, OfferInfo, Service, Status};
pub use server::{Event, LateSink, Server, ServerHandle};
