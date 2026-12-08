# Phone companion and audio import: design, requirements and work slices

Status: **proposal, not built**. Written so that any session or contributor can pick up a slice without the chat that led to it.

## Why

People record meetings and conversations on devices other than the laptop: a phone, headphones with a microphone, a pendant recorder (for example the NeoSapien Neo 1; we have not verified whether it can export audio). They want the notes, tracks and search that Meetesh gives, without sending the audio to a cloud.

Goal: **record anywhere, keep the audio on the device, send it to the laptop over the local network, and let Meetesh on the laptop do everything else.**

Non-goals: running transcription or models on the phone; a cloud relay; recording people without the consent step; reading from third-party wearables directly (only through audio files they export).

## Two features, in this order

1. **Audio import** (laptop only). Add an audio file (m4a, mp3, wav, ogg, flac, aac) to Meetesh; it becomes a meeting that is transcribed, summarised and filed on tracks like any other. Useful alone, with any recorder, and it is the receiving half of the phone feature.
2. **Phone companion.** A small phone app that records and syncs recordings to a paired laptop. Uses import as its receiving path.

## Design

### 1. Audio import
- Entry points: a menu item and drag-and-drop on the window; the MCP server never imports.
- Decode with a pure-Rust decoder (symphonia) in `meetesh-core`, resample to the pipeline's rate, write the same WAV segments a live recording writes, then run the existing "transcribe a finished recording" path. No new transcription code.
- Meeting metadata: title from the file name (user can rename), date from the file's creation date when readable, duration from the audio. Marked `imported` so the UI can say so.
- Consent: importing is the user's own file; the UI says "Only import recordings you are allowed to keep" once, with no blocking step.
- Failure is plain: unsupported codec, empty file, DRM, too long (warn above a configurable size, do not truncate silently).

### 2. Phone companion
- **App:** Tauri 2 mobile (the core already compiles for mobile targets in CI, job `core-mobile`) with a minimal React UI: Record, list of recordings with sync state, Pair. Android first (background recording is simpler); iOS after, with the microphone background mode and the visible recording indicator.
- **Recording:** phone microphone or the connected headphone microphone. Audio is saved as 16 kHz mono WAV or lossless FLAC in app storage in rolling segments (same crash-safety idea as the laptop: a killed app loses at most one segment).
- **Pairing:** the laptop shows a QR code (laptop address on the local network, a one-time secret, the laptop's certificate fingerprint). Scanning pairs the phone once; the phone keeps a long-lived key, the laptop can revoke it in Settings.
- **Sync:** phone to laptop over the local network, HTTPS with the pinned fingerprint, resumable uploads per segment, verified by hash. The laptop listens only while a toggle in Settings is on (off by default) and only to paired phones. Nothing goes through a server. Later options: Bluetooth or USB cable when no shared network.
- **After sync:** the laptop creates the meeting through the import path and the phone can delete its copy (setting; default: keep until the user confirms the laptop has it).
- **Consent:** the phone app shows the same notice before it records and keeps it on screen while recording; it has no covert mode.

### Data and security
- Audio never leaves the two devices; the laptop is the only place with the transcript and notes.
- Pairing secret is single use and expires in minutes; the long-lived key is stored in the phone keystore and the laptop's app data.
- The phone app has no network permission other than local network.
- Threats considered: another device on the same Wi-Fi (needs the pinned fingerprint and a paired key), a stolen phone (recordings are in app storage; optional app lock, later), a malicious audio file (decoder fuzzing, size limits, decode in a separate thread with a time limit).

## Non-functional requirements

IDs are local to this document (`PC-n`) so they do not clash with the project's other requirement numbering.

| ID | Requirement | How it is checked |
|----|-------------|-------------------|
| PC-1 | Audio import of a 60 minute file starts transcription within 10 seconds and adds no more than 15% to the transcription time of the same audio recorded live | benchmark with a generated 60 min file |
| PC-2 | Import never holds the database lock while decoding (see the listening deadlock fix) | code review and a test with concurrent reads |
| PC-3 | A crash or kill during import or sync leaves no half meeting: the next launch removes it or finishes it | kill test |
| PC-4 | Phone recording survives the app being backgrounded and the screen locking for 2 hours; loses at most one segment (30 s) if killed | manual on a real Android phone, recorded in VERIFICATION.md |
| PC-5 | Phone storage: at 16 kHz mono 16 bit, about 115 MB per hour; the app warns below 1 GB free and stops cleanly, never corrupts a file | unit test + manual |
| PC-6 | Sync is resumable and idempotent: uploading the same segment twice creates one meeting; an interrupted upload resumes from the last verified segment | integration test with a dropped connection |
| PC-7 | Sync throughput is limited by the network, not the app: 1 hour of audio syncs in under 2 minutes on home Wi-Fi | measured |
| PC-8 | Laptop listener is off by default, binds to the local network only when enabled, accepts only paired phones, and can revoke a phone at once | tests plus manual |
| PC-9 | Pairing secret is single use and expires within 5 minutes | test |
| PC-10 | The feature adds no network traffic to the internet; the phone app declares only local network permission | manual packet check |
| PC-11 | The phone app starts recording within 2 seconds of the tap and shows an unmissable recording state | manual |
| PC-12 | Headphone microphone quality is measured and documented: word error rate from a Bluetooth headset versus the phone microphone on the same script, and a plain recommendation | benchmark in docs/bench/phone/ |
| PC-13 | Accessibility: record and stop reachable by screen reader, targets 44 pt or larger | manual |
| PC-14 | Docs: README/FEATURES/TESTING/VERIFICATION/CHANGELOG updated with each slice, as for every change | review |

## Work slices

Each slice is one PR (draft, green CI, then merge), independent unless it says otherwise. Mock-UI checks and screenshots for anything visual, as usual. Slices P1 to P3 are laptop-only and can be done without any phone.

| Slice | Content | Depends on | Size |
|-------|---------|-----------|------|
| **P1** (decoder and database helper done, merged separately from the `imported` flag, which is not added yet) | `meetesh-core`: decode to the pipeline format (symphonia), `import_audio(path)` creating a meeting with segments, `imported` flag and migration, tests with generated files in each format, malformed and empty files, bounds (PC-2, PC-3) | none | M |
| **P2** | Shell command + UI: menu item and drag-and-drop, progress, error text, then the normal transcription and notes path; mock backend and Playwright check; docs | P1 | S |
| **P3** | Benchmark: import vs live on the same speech, plus Bluetooth-headset-quality measurement plan using recorded samples (PC-1, PC-12 groundwork); write `docs/bench/phone/README.md` | P1 | S |
| **P4** | Laptop sync receiver: local HTTPS listener (off by default), certificate and fingerprint, pairing (QR payload, one-time secret, device list, revoke) in Settings, resumable segment upload endpoint calling import; tests (PC-6, PC-8, PC-9) | P1 | L |
| **P5** | Phone app skeleton: Tauri mobile target builds in CI (Android first), Record screen, local storage in segments, consent notice | P1 (format), independent of P4 | L |
| **P6** | Phone sync: scan QR, pair, upload segments, sync state in the list, delete-after-sync setting | P4, P5 | L |
| **P7** | Background recording hardening on Android (foreground service, screen lock, low storage), measured on a real phone (PC-4, PC-5, PC-11) | P5 | M |
| **P8** | iOS build: background audio mode, recording indicator, TestFlight notes | P5, P6 | L |
| **P9** | Optional: Bluetooth or USB transfer when no shared network; app lock | P6 | M |

Order of work when picked up: P1, P2, P3 (value on its own), then P4, P5, P6, P7. P8 and P9 only after the maintainer has used P7 on a real phone.

## Decisions needed from the maintainer (not blocking P1 to P3)
- Android first, then iOS: confirm. (Reason: the maintainer can test Android without an Apple developer account; iOS needs signing and TestFlight.)
- Which phone to test on, and which headphones (PC-12).
- Whether the phone app lives in this repository (recommended: same repository, `src-tauri` mobile targets) or a separate one.
