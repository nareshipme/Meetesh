//! Turn an audio file made elsewhere (a phone's voice memo, a recorder, a downloaded call) into the same 16 kHz mono
//! WAV segments a live recording leaves, so the usual transcription and notes path can run on it unchanged.
//!
//! Pure decoding: it never touches the database (so no database lock is held while a long file is decoded) and never
//! plays or sends anything anywhere. Formats: WAV, MP3, AAC / M4A, FLAC, Ogg Vorbis (what the decoder crate supports).

use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::audio::wav::SegmentWriter;
use crate::audio::Resampler;
use crate::error::{Error, Result};

/// Longest recording accepted (hours). Protects the disk and the person's patience from a mistaken file.
pub const MAX_HOURS: u64 = 8;
/// A file where more than this share of packets cannot be decoded is treated as damaged, not as quiet.
const MAX_BAD_PACKETS_PERCENT: u64 = 20;

fn sym(e: SymError) -> Error {
    Error::Other(format!("This file could not be read as audio ({e})."))
}

/// What was imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub duration_ms: u64,
    /// Packets that were damaged and skipped.
    pub skipped_packets: u64,
}

/// Decode `path` into `dir` as 16 kHz mono WAV segments. Returns `Error::Cancelled` if `cancel` is set, and a plain
/// error for a file that is not audio, is empty, or is too long. On any error the caller deletes `dir`.
pub fn decode_to_dir(path: &Path, dir: &Path, cancel: &AtomicBool, mut on_progress: impl FnMut(f32)) -> Result<Imported> {
    let file = File::open(path).map_err(|e| Error::Other(format!("Cannot open the file: {e}")))?;
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return Err(Error::Other("The file is empty.".into()));
    }
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&ext.to_lowercase());
    }
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| Error::Other("This does not look like an audio file Meetesh can read (WAV, MP3, M4A/AAC, FLAC and Ogg are supported).".into()))?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| Error::Other("There is no audio in this file.".into()))?;
    let track_id = track.id;
    let total_frames = track.codec_params.n_frames;
    let in_rate = track.codec_params.sample_rate;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| Error::Other("This audio format is not supported.".into()))?;

    let mut writer = SegmentWriter::new(dir)?;
    let mut resampler: Option<(Resampler, u32, u16)> = None;
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut out: Vec<f32> = vec![];
    let (mut packets, mut bad, mut frames_in) = (0u64, 0u64, 0u64);
    let max_samples = MAX_HOURS * 3600 * crate::audio::TARGET_RATE as u64;

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, // normal end of file
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(sym(e)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        packets += 1;
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymError::DecodeError(_)) | Err(SymError::IoError(_)) => {
                bad += 1;
                continue;
            }
            Err(e) => return Err(sym(e)),
        };
        let spec = *decoded.spec();
        let (rate, channels) = (spec.rate, spec.channels.count() as u16);
        if resampler.as_ref().map_or(true, |(_, r, c)| *r != rate || *c != channels) {
            resampler = Some((Resampler::new(rate, channels), rate, channels));
        }
        if buf.as_ref().map_or(true, |b| b.capacity() < decoded.capacity() * spec.channels.count()) {
            buf = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        }
        let b = buf.as_mut().unwrap();
        b.copy_interleaved_ref(decoded);
        frames_in += (b.samples().len() / channels.max(1) as usize) as u64;
        out.clear();
        resampler.as_mut().unwrap().0.process(b.samples(), &mut out);
        writer.push(&out)?;
        if writer.total_samples() > max_samples {
            return Err(Error::Other(format!("This recording is longer than {MAX_HOURS} hours, which Meetesh does not import.")));
        }
        if let (Some(total), Some(r)) = (total_frames, in_rate) {
            if total > 0 && r > 0 && packets % 50 == 0 {
                on_progress((frames_in as f32 / total as f32).min(1.0));
            }
        }
    }
    let samples = writer.finish()?;
    if packets > 0 && bad * 100 > packets * MAX_BAD_PACKETS_PERCENT {
        return Err(Error::Other("This file is damaged: too much of it could not be read.".into()));
    }
    if samples == 0 {
        return Err(Error::Other("There is no audio in this file.".into()));
    }
    on_progress(1.0);
    Ok(Imported { duration_ms: samples * 1000 / crate::audio::TARGET_RATE as u64, skipped_packets: bad })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{SampleFormat, WavSpec, WavWriter};

    fn tmp(name: &str) -> std::path::PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("meetesh-import-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wav(path: &Path, rate: u32, channels: u16, bits: u16, secs: f32) {
        let spec = WavSpec { channels, sample_rate: rate, bits_per_sample: bits, sample_format: SampleFormat::Int };
        let mut w = WavWriter::create(path, spec).unwrap();
        let n = (rate as f32 * secs) as usize;
        let max = ((1i64 << (bits - 1)) - 1) as f32;
        for i in 0..n {
            let v = ((2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin() * 0.4 * max) as i32;
            for _ in 0..channels {
                w.write_sample(v).unwrap();
            }
        }
        w.finalize().unwrap();
    }

    fn run(path: &Path) -> (Result<Imported>, std::path::PathBuf) {
        let dir = tmp("out");
        (decode_to_dir(path, &dir, &AtomicBool::new(false), |_| {}), dir)
    }

    #[test]
    fn wav_files_of_any_rate_and_layout_become_16k_mono_segments() {
        for (rate, ch, bits) in [(44_100, 2, 16), (48_000, 1, 16), (8_000, 1, 16), (16_000, 1, 24)] {
            let d = tmp("in");
            let f = d.join("memo.wav");
            wav(&f, rate, ch, bits, 3.0);
            let (r, dir) = run(&f);
            let got = r.unwrap_or_else(|e| panic!("{rate}/{ch}/{bits}: {e}"));
            assert!((got.duration_ms as i64 - 3000).abs() < 60, "{rate}/{ch}/{bits}: {} ms", got.duration_ms);
            let segs = crate::audio::wav::list_segments(&dir).unwrap();
            assert!(segs.len() >= 1);
            let samples: Vec<f32> = segs.iter().flat_map(|p| crate::audio::wav::read_segment(p).unwrap()).collect();
            let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.2 && peak < 0.6, "the tone survived: peak {peak}");
        }
    }

    #[test]
    fn an_empty_file_a_text_file_and_a_missing_file_say_what_is_wrong() {
        let d = tmp("bad");
        std::fs::write(d.join("empty.mp3"), b"").unwrap();
        assert!(run(&d.join("empty.mp3")).0.unwrap_err().to_string().contains("empty"));
        std::fs::write(d.join("notes.m4a"), "this is a text file, not audio ".repeat(100)).unwrap();
        assert!(run(&d.join("notes.m4a")).0.unwrap_err().to_string().contains("audio"));
        assert!(run(&d.join("nope.wav")).0.unwrap_err().to_string().contains("Cannot open"));
    }

    #[test]
    fn a_cut_off_wav_keeps_what_it_has() {
        let d = tmp("cut");
        let f = d.join("cut.wav");
        wav(&f, 16_000, 1, 16, 4.0);
        let bytes = std::fs::read(&f).unwrap();
        std::fs::write(&f, &bytes[..bytes.len() / 2]).unwrap();
        let (r, _) = run(&f);
        let got = r.expect("a truncated recording is better than none");
        assert!(got.duration_ms > 1000 && got.duration_ms < 3000, "{} ms", got.duration_ms);
    }

    #[test]
    fn cancelling_stops_and_reports_it() {
        let d = tmp("cancel");
        let f = d.join("long.wav");
        wav(&f, 16_000, 1, 16, 5.0);
        let dir = tmp("out2");
        let cancel = AtomicBool::new(true);
        assert!(matches!(decode_to_dir(&f, &dir, &cancel, |_| {}), Err(Error::Cancelled)));
    }

    #[test]
    fn progress_reaches_one() {
        let d = tmp("prog");
        let f = d.join("a.wav");
        wav(&f, 16_000, 1, 16, 2.0);
        let dir = tmp("out3");
        let mut last = 0.0;
        decode_to_dir(&f, &dir, &AtomicBool::new(false), |p| last = p).unwrap();
        assert_eq!(last, 1.0);
    }

    /// Timing for PC-1 (docs/bench/phone): `cargo test -p meetesh-core --release --lib import_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn import_timing_of_an_hour_of_44k_stereo() {
        let d = tmp("hour");
        let f = d.join("hour.wav");
        wav(&f, 44_100, 2, 16, 3600.0);
        let t = std::time::Instant::now();
        let (r, _) = run(&f);
        let took = t.elapsed();
        let r = r.unwrap();
        println!("IMPORT_TIMING decoded {} s of audio in {:.2} s", r.duration_ms / 1000, took.as_secs_f32());
        assert!(r.duration_ms >= 3_599_000);
    }
}
