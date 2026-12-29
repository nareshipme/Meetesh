//! Audio pipeline: capture source -> resample -> fan-out to sinks (disk, level meter, VAD/ASR).
//!
//! The capture side (cpal, system audio, mobile APIs) lives in the platform shells and only
//! needs a `Pusher`. Everything here is pure Rust and testable without hardware.

pub mod follow;
pub mod import;
pub mod pipeline;
pub mod resample;
pub mod sinks;
pub mod wav;

/// Where the other participants' track of a recording lives inside the meeting's audio directory.
pub fn system_dir(audio_dir: &std::path::Path) -> std::path::PathBuf {
    audio_dir.join("system")
}

pub use pipeline::{FrameSink, GapFiller, Pusher, PusherFactory, RecordingSession, SessionReport};
pub use resample::{Resampler, TARGET_RATE};
