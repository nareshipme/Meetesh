//! Meetesh core: everything that must work on desktop and, later, mobile.
//!
//! Rule (NFR-22): no windowing, no OS-specific audio, no Tauri here.
//! Platform specifics live behind traits in the shell crates.

pub mod api;
pub mod asr;
pub mod assist;
pub mod audio;
pub mod cli;
pub mod db;
pub mod diarize;
pub mod error;
pub mod export;
pub mod features;
pub mod listen;
pub mod mcp;
pub mod models;
pub mod online;
pub mod people;
pub mod permissions;
pub mod retention;
pub mod sync;
pub mod tracks;

pub use asr::{Source, TranscriptSegment, Transcriber};
pub use db::{Db, Meeting};
pub use error::{Error, Result};
