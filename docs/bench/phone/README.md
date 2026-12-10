# Audio import and headset quality: measurements and plan

Part of [the phone companion design](../../design/phone-companion.md) (slice P3). Everything here says what was
measured, on what, and what has not been measured yet.

## PC-1: import speed (measured: decoding only)

PC-1 asks that a 60 minute import starts transcription within 10 seconds and adds no more than 15% to the
transcription time of the same audio recorded live.

Measured with `cargo test -p meetesh-core --release --lib import_timing -- --ignored --nocapture`, which writes one
hour of 44.1 kHz stereo 16-bit WAV, then decodes it to 16 kHz mono segments:

| Input | Audio length | Decode and resample time | Machine |
|---|---|---|---|
| WAV, 44.1 kHz stereo | 3600 s | 2.05 s | the cloud build container, release build |

What this shows: decoding is not the bottleneck. The 10 second start limit holds with a wide margin for WAV.
What it does not show:

- MP3, M4A/AAC, FLAC and Ogg were not timed; compressed formats cost more CPU than WAV. Run the same test with a
  converted copy of a real file once a real file is at hand.
- The "no more than 15% over live" half needs the speech model, so it can only be measured on a real machine. Plan:
  record 10 minutes of a scripted talk live (live transcription on), import the same audio as a file, and compare
  the wall time from stop to a finished transcript and the word error rate of the two transcripts against the script.
  Record the numbers here and in `docs/VERIFICATION.md`.

## Headset quality (not measured)

Bluetooth headsets switch to a narrow-band call profile while their microphone is used, which can hurt
recognition. Nothing about this has been measured yet. Plan, for when the maintainer has the headphones:

1. Read the same 3 minute script (numbers, names and plain sentences) in a quiet room, on three microphones: the
   laptop's own, a wired headset, and the Bluetooth headset in call mode.
2. Import each file and compare word error rate with the usual speech model (`docs/bench` harness for WER).
3. Record the sample rate the headset really delivers (many give 8 or 16 kHz), because that decides whether
   the phone app should record from the headset or from the phone's own microphone.

Decision rule to write down before measuring: if the headset's error rate is more than 5 points above the laptop
microphone's, the phone app should default to the phone's microphone and treat the headset as an option.
