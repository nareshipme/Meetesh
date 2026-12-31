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
- **App:** Tauri 2 mobile (the core already compiles for mobile targets in CI: job `core-android`, and a step of the macOS job for iOS) with a minimal React UI: Record, list of recordings with sync state, Pair. Android first (background recording is simpler); iOS after, with the microphone background mode and the visible recording indicator.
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

## Decisions (phase 1)
- Same repository, Tauri 2 mobile targets for Android and iOS (decided 2026-12-18). Android is tested first because it needs no Apple developer account; iOS follows with its own CI target.
- Still open, not blocking: which phone to test on and which headphones (PC-12).

## Phase 2: the live companion (proposal, added 2026-12-18 at the maintainer's request)

Not built. Phase 1 above records on the phone and syncs afterwards. Phase 2 adds what the maintainer asked for: the phone **listens continuously and streams to the laptop while the meeting happens**, and the laptop sends **live hints, decisions and chat answers back to the phone**. Still no models on the phone.

### What it would do
- **Phone to laptop (audio):** the phone captures the microphone (or a headset microphone) and streams 16 kHz mono audio in small frames to the laptop. The laptop treats it as one more audio source of a meeting: the existing live transcription, live points, speaker labelling and notes then work as they do for the laptop microphone. A listening session ("continuous") is cut into meetings by the laptop's existing listen mode (voice activity, silence gaps), not by the phone.
- **Laptop to phone (back-channel):** over the same connection the laptop pushes the live transcript lines (optional), the "now discussing" points, hints (automatic and on request), and decisions / action items as they are noticed. The phone shows them as a compact list and can vibrate for a hint.
- **Chat on the phone:** a Chat screen sends the question to the laptop, where the laptop's own model answers from the person's meetings (and the chat actions ask for confirmation on the phone). The phone never holds the meetings or a model.
- **Offline fallback:** if the connection drops, the phone keeps recording locally in segments (phase 1) and syncs when the laptop is back; nothing is lost, only the live hints.

### Transport: what is realistic
| Option | Fit | Notes |
|---|---|---|
| Local network (same Wi-Fi, or the phone's or laptop's hotspot), WebSocket over TLS with the pinned fingerprint from phase 1 pairing | **Recommended** | Enough bandwidth (16 kHz 16-bit mono is 256 kbit/s), two-way, works on both Android and iOS, the same pairing as phase 1 |
| Bluetooth classic audio (headset profile) | Poor | Only gives 8 or 16 kHz telephone-quality audio, no data channel back, and the laptop would have to act as a headset |
| Bluetooth Low Energy | Possible, later | About 1 Mbit/s at best, fragile in the background, needs its own pairing and a native plugin on each system; useful where there is no shared network |
| Bluetooth tethering / USB | Possible, later | Gives an IP link, so the same WebSocket protocol runs over it with no new code on top |

So "connected live via Bluetooth" is best met by running the same protocol over any IP link (Wi-Fi, hotspot, Bluetooth tethering, USB); a separate BLE audio path is not recommended before the Wi-Fi path has been used on a real phone.

### Continuous listening: constraints to be honest about
- **Consent:** recording people continuously is the biggest risk of this feature. The phone must show an unmissable listening state, keep the consent notice on screen, have a one-tap pause, and never run in the background without the visible notification (Android foreground service; iOS shows its own indicator). No covert mode, as in phase 1.
- **Battery:** continuous capture plus streaming costs battery; voice-activity gating on the phone (send only while someone is speaking) is the first measure. To be measured on a real phone, not promised.
- **Background limits:** Android foreground service works; **iOS suspends background apps aggressively** and live streaming there is the least certain part. Android first.
- **Laptop must be awake and reachable;** the listener stays off by default and binds to the local network only when enabled (as PC-8).

### Added requirements
| ID | Requirement | How it is checked |
|----|-------------|-------------------|
| PC-15 | Phone speech reaches a transcript line on the laptop within 3 seconds on home Wi-Fi (about the same as the laptop microphone) | measured with a scripted clip |
| PC-16 | A hint or decision produced on the laptop appears on the phone within 1 second of being produced | measured |
| PC-17 | The connection dropping loses no recorded audio: recording continues locally and syncs afterwards (PC-6) | kill-the-Wi-Fi test |
| PC-18 | The streamed audio is never sent anywhere except the paired laptop; the phone has only the local-network permission | manual packet check |
| PC-19 | Pausing on the phone stops capture and streaming at once and shows it | manual |
| PC-20 | Chat from the phone cannot change anything without a confirmation shown on the phone (same rule as chat actions on the laptop) | test |

### Work slices (after phase 1's P4 to P7)
| Slice | Content | Depends on | Size |
|-------|---------|-----------|------|
| **P10** | Laptop live-source: accept a streamed audio source from a paired phone into the existing live pipeline (core: a source that takes frames; shell: the WebSocket endpoint on the P4 listener); tests with a scripted frame stream | P4 | M |
| **P11** | Phone live capture: stream frames while recording, reconnect, keep local segments as the fallback | P5, P10 | M |
| **P12** | Back-channel: laptop pushes points, hints and decisions to the phone; compact list and vibration for a hint | P10, P11 | M |
| **P13** | Chat on the phone through the laptop, with confirmation on the phone for actions | P12 | M |
| **P14** | Optional: other links (Bluetooth tethering or USB documented; BLE only if the Wi-Fi path proves insufficient) | P11 | S to M |

### Decisions (recorded 2026-12-18, from the maintainer)
1. **Live over the local network (Wi-Fi or hotspot): yes.** Build this first. Bluetooth only later, as an IP link if ever.
2. **One codebase: Tauri 2 mobile in this repository, for Android and iOS.** The order (Android first) is only about what can be tested without Apple signing; iOS gets a CI build target too. iOS background limits (see above) still apply and are measured, not promised.
3. **The phone shows points, hints and decisions only, not the full transcript.**
4. **Continuous listening starts by itself** (no tap needed), and the person can **pause and resume at any time, like the desktop app** (one tap on the phone, also the same pause as on the laptop). The listening state must stay unmissable on screen and in the notification while it runs, and a pause stops capture and streaming at once (PC-19). Consent notice kept (PC-9).

Building order from here: P4 (laptop receiver, core first), P5 (phone app skeleton), P10 to P13 on top.

## Phase 3: the phone's own copy and catching up after a long outage (design, 2026-12-22; not built)

### What exists today and what is missing
Today the phone streams 0.5-second frames, each with a sequence number. When the laptop is out of reach the phone keeps up to **ten minutes** of frames in memory and sends them in order when the connection is back; the laptop counts anything older as lost and fills the gap with silence (`Event::Audio.lost`). So a short Wi-Fi drop loses nothing, but: an outage longer than ten minutes loses the oldest audio, closing or restarting the phone app loses everything not yet sent, and nothing on the phone can be played back or re-transcribed later. PC-17 ("the connection dropping loses no recorded audio") is therefore only met for ten minutes.

### Decisions (made by the builder, per the maintainer's "decide, do not wait" rule; revisit when the phone has been used)
1. **The phone writes its own copy as it listens**, in files of five minutes (16 kHz, 16-bit mono WAV in the app's private storage, named by the listening session and the sequence number of the first frame). It is written whether or not the laptop is reachable. Frames still stream live; the copy is the safety net, not the transport.
2. **The copy is the truth for catching up, the live stream is the fast path.** On every (re)connection the phone says which sequence ranges it has stored (`Have { session, from_seq, to_seq }`) and the laptop answers with the ranges it did **not** receive (`Need { session, ranges }`). The phone uploads exactly those ranges, in order, in chunks of at most five seconds (the existing frame limit), tagged `late` so the laptop knows they are not live. Nothing is uploaded that the laptop already has, so a long outage costs only what it lost, and uploading twice is harmless (the laptop ignores ranges it already holds: PC-6).
3. **Late audio is not fed into the live captions.** It goes to the laptop's existing audio import for that listening session: the laptop keeps one WAV per phone listening session, writes late chunks into the right time position (the position is `seq * 0.5 s`), and when a range arrives the meeting's transcript for that stretch is transcribed from the file with the normal finished-recording pipeline (the same one "Transcribe this recording" uses), so the lines land in time order with the right timestamps. Hints and live points are not produced for late audio (they would arrive minutes too late to matter).
4. **Which meeting it belongs to** is decided by the laptop, not the phone: a phone listening session is already cut into meetings by the laptop's listen mode, and the laptop records, per meeting, the sequence range it covered. A late range inside a known meeting's range is added to that meeting; a range outside any meeting goes to a new "recovered from phone" meeting, like a recovered recording.
5. **Retention on the phone:** the copy is deleted when the laptop confirms (`Stored { session, up_to_seq }`) that it holds everything up to that point, and in any case after seven days. A setting (default on) "Keep nothing on the phone after it reached the laptop" is the same as the delete-after-sync setting planned in P6; turning copying off entirely is possible but then PC-17 only holds for ten minutes, and the screen says so.
6. **Privacy and consent:** the copy is audio of other people, so it is only written while the listening state is on and visible (same as streaming), it stays in the app's private storage (not the photo or file library), it is never sent anywhere but the paired laptop, and pausing stops writing at once (PC-19). The phone shows how much audio is waiting to be uploaded.
7. **Budget:** one hour of 16 kHz 16-bit mono is 115 MB, so a day of continuous listening is about 2.8 GB on the phone before upload; the phone refuses to start a new five-minute file below 500 MB free and says so rather than silently stopping.

### Protocol additions (version 2; a version-1 phone keeps working with the ten-minute buffer)
| Message | From | Meaning |
|---|---|---|
| `Have { session, ranges }` | phone | stored ranges of this listening session (sent after Hello; also after each new file closes) |
| `Need { session, ranges }` | laptop | the parts of those ranges it does not hold |
| audio frame with `late` flag | phone | an upload chunk for a needed range (same binary frame plus a flag byte) |
| `Stored { session, up_to_seq }` | laptop | everything up to here is safe on the laptop: the phone may delete those files |

### Work slices
| Slice | Content | Tests |
|---|---|---|
| **P15** | Core: sequence-range arithmetic (merge, subtract, chunking) and the laptop's per-session received-ranges ledger, persisted so a laptop restart does not forget | unit tests on the arithmetic and the ledger (no network) |
| **P16** | Protocol v2 messages and the loopback tests: phone offers ranges, laptop asks for the gaps, the gaps arrive, a repeat upload changes nothing, a dropped connection resumes from the last stored range | `meetesh-sync` loopback tests, run three times |
| **P17** | Phone: write the five-minute files while listening, the free-space rule, deletion on `Stored` and after seven days | unit tests on file naming and expiry; the Android and iOS CI builds |
| **P18** | Laptop: write late chunks into the session WAV, attach the range to a meeting (or a recovered one), transcribe the stretch with the finished-recording pipeline | core test with a scripted session; shell code compiled in CI |

Not built yet. Nothing in this phase has run on a real phone; PC-17 for outages longer than ten minutes can only be claimed after a real kill-the-Wi-Fi test (Wi-Fi off for 30 minutes while someone talks, then on).

## Phase 3b: putting late audio back into its meeting (design, 2026-12-29; not built)

Today (slices P17 to P18b) late audio is saved on the laptop and becomes its own "Recovered from phone" meeting. That loses nothing but splits one conversation in two. This is how to put the stretch back where it belongs.

### What makes it possible
When a meeting is recorded with the phone as its microphone, live frames are written to the meeting's audio at their position, and a frame that never arrived is filled with silence (`Event::Audio.lost`), so **the meeting's clock and the phone's frame numbers move together**: frame `n` of the phone session sits at `clock_base_ms + (n - first_seq) * 500` ms on the meeting's clock. So one small record per phone-microphone meeting is enough: `(meeting_id, device_id, session, first_seq, clock_base_ms)`, plus `last_seq` when the recording stops. Nothing else about the pipeline has to change, and no per-frame bookkeeping is needed because the gaps are already known from the `phone_frames` ledger (what the laptop held live) against the late ranges.

### Decisions
1. **Record the mapping when the first live frame of a phone-microphone recording arrives** (the app shell already knows the open meeting and `ActiveRecording::clock_base_ms`; the receiver knows device, session and sequence number). Store it in a new table `meeting_phone_source`; set `last_seq` when the recording ends. A meeting without a row (laptop microphone, or recorded before this existed) keeps today's behaviour: the late stretch becomes its own meeting.
2. **Only finished meetings are patched.** When late frames arrive for a range inside `[first_seq, last_seq]` of a finished meeting, the stretch waits (as now) until the quiet period ends. If the meeting is still being recorded the stretch waits until it is finished; the live pipeline is never touched.
3. **Patching, not appending.** The stretch's PCM is written into the meeting's audio file at its time position (the audio store is a sequence of fixed-size WAV segments or one WAV; the patch must keep the file valid at every moment: write the new samples to a temporary copy of the affected segment and swap it in with a rename). The old audio at that position is silence by construction, so nothing real is overwritten; the patch refuses if the stretch is not (nearly) silent there (peak below a small threshold), as a guard against a wrong mapping.
4. **Transcribing the stretch** uses the finished-recording pipeline on just that time range of the meeting (start and end in ms), with its lines stored with their right timestamps in the meeting's own transcript, "You"/"Others" attribution as for the rest of the microphone track. Lines already in the meeting that overlap the range are kept (live captions sometimes caught the start of an outage); the new lines are added and the list is sorted by time. Notes are not regenerated automatically; the meeting shows "N minutes were added from the phone" with a button to refresh the notes.
5. **If the mapping looks wrong** (a stretch lies partly outside the meeting's range, the meeting was continued and the clock base changed, the meeting's audio is deleted by retention), the stretch falls back to a recovered meeting. Nothing is ever dropped.
6. **Retention:** the late PCM file on the laptop is deleted only after the patch and the transcript lines were written, or after the fallback meeting was made.

### Slices
| Slice | Content | Tests |
|---|---|---|
| **M1** | (done: table, `PhoneSource`, `LiveSpan` tracker in meetesh-sync's service, written when a phone recording stops; shell part type-checked only) Table `meeting_phone_source`, written from the shell when a phone-microphone recording starts and finished when it stops; pure function `time_of_frame(source, seq) -> Option<ms>` and its inverse | unit tests on the arithmetic, including a continued meeting |
| **M2** | (done in core: `wav::patch_range`, not used yet) | Core: patch a time range of a meeting's audio from PCM with the silence guard and atomic swap | core tests on a temporary meeting folder: patch, refuse non-silent, crash between write and swap leaves the old file |
| **M3** | (done in core: `read_range`, `transcribe_stretch`, `lines_not_yet_in`, `Db::add_late_lines`; not used yet) | Core: transcribe a time range with a scripted transcriber and merge the lines in time order | core test with a fake transcriber |
| **M4** | (done, shell part type-checked only; the "N minutes were added" line and notes button are not built; the notes are marked out of date) | Shell: decide per stretch (patch, wait, or fall back to a recovered meeting) and the "added from the phone" line with the notes button | shell compiled in CI; mock-backend check of the line |

M1 to M3 are testable here; M4 and the whole flow need a real phone-microphone recording with the Wi-Fi switched off, which has not been done.
