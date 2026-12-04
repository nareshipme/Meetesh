<p align="center">
  <img src="docs/brand/logo.png" alt="Meetesh" width="380">
</p>

<p align="center"><b>A private, local-first AI meeting assistant.</b><br>
Record a meeting, get a live transcript, and ask for a quiet hint during the conversation.<br>
All on your own machine, with no account and no cloud.</p>

<p align="center">
  <a href="https://github.com/nareshipme/Meetesh/releases/latest"><b>Download</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#what-works-today">What works</a> ·
  <a href="#privacy-and-recording-consent">Privacy</a> ·
  <a href="https://github.com/nareshipme/Meetesh/issues">Issues</a>
</p>

[![CI](https://github.com/nareshipme/Meetesh/actions/workflows/ci.yml/badge.svg)](https://github.com/nareshipme/Meetesh/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/nareshipme/Meetesh?include_prereleases)](https://github.com/nareshipme/Meetesh/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

> **Status: early.** Recording, live transcription, live hints, notes, search and permissions are in and tested by machine. Only part of it has been used by hand on real macOS and Windows machines: [docs/VERIFICATION.md](docs/VERIFICATION.md) lists exactly which. Expect rough edges (see [Known issues](#known-issues-and-planned-work)). Bug reports are very welcome.

## Install

Download the installer for your system (these are the v0.1.2 files; any newer ones are on the [Releases page](https://github.com/nareshipme/Meetesh/releases/latest)):

| System | File |
|---|---|
| **macOS** 13 or newer, Apple silicon (M1 and later) | [`Meetesh_0.1.2_aarch64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_aarch64.dmg): open it and drag Meetesh to Applications |
| **macOS** 13 or newer, Intel | [`Meetesh_0.1.2_x64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64.dmg) (no Parakeet speech model on Intel Macs: it is not available there; Whisper works) |
| **Windows** 10 / 11 | [`Meetesh_0.1.2_x64-setup.exe`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64-setup.exe) or [`Meetesh_0.1.2_x64_en-US.msi`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64_en-US.msi) |
| **Linux** (Ubuntu 24.04 or newer) | [`.AppImage`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_amd64.AppImage), [`.deb`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_amd64.deb) or [`.rpm`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh-0.1.2-1.x86_64.rpm) |

**The installers are not code-signed yet**, so your system will warn the first time. That is expected for now; it does not mean anything is wrong with the file.

- **macOS without administrator rights** (you cannot install into Applications, or "Open Anyway" asks for an admin password): open the `.dmg`, drag Meetesh to a folder in your own home (for example `~/Applications`, or the Desktop), then run this once in Terminal and open the app: `xattr -dr com.apple.quarantine ~/Applications/Meetesh.app`. Do not run it from inside the disk image (it is read-only, so the flag cannot be cleared there). If macOS then says the app is "damaged", run `codesign --force --deep --sign - ~/Applications/Meetesh.app` and open it again. A managed (work) Mac may block this by policy.
- **macOS:** after dragging the app to Applications, open it. macOS says it cannot verify it. Open **System Settings > Privacy & Security**, scroll down to the message about Meetesh and choose **Open Anyway** (older macOS: right-click the app, then Open). You do this once. If macOS instead says the app is "damaged", run this once in Terminal and open it again: `xattr -dr com.apple.quarantine /Applications/Meetesh.app`
- **Windows:** SmartScreen shows "Windows protected your PC": choose **More info**, then **Run anyway**.

### Administrator rights

**Meetesh does not need administrator rights, and it never asks for them or uses them.** Nothing in it installs a driver, a service or a system file, or runs with raised privileges; its data (recordings, transcripts, models, settings) stays in your own user folder. When a password prompt does appear, it is the operating system's, in these cases, each with a way around it:

| Where the prompt comes from | Why | Without administrator rights |
|---|---|---|
| Copying the app into **Applications** (macOS) | On many managed Macs only an administrator can write there | Put it in `~/Applications` or on the Desktop (see above) |
| **Open Anyway** for the unsigned app (macOS) | macOS asks for it for any app without a paid developer certificate | The `xattr` command above, once |
| **Screen & System Audio Recording** permission (macOS 13 to 14.3, the old way to hear the other participants) | macOS lets only an administrator approve it | On **macOS 14.4 and newer** Meetesh uses *System Audio Recording Only* instead, which you can allow yourself (checked on a work Mac without administrator rights) |
| The **`.msi`** installer (Windows) | An MSI installs for every user of the computer | Use the **`.exe`** installer, which installs for your user only (Tauri's default; not yet tried on a locked-down Windows machine) |
| The **`.deb`** and **`.rpm`** packages (Linux) | Installing a package is a system change | Use the **`.AppImage`**, which runs from any folder |

The **microphone** is an ordinary Allow / Don't Allow prompt that needs no administrator. A work or school profile can still restrict the microphone or screen permissions for every app; Meetesh then says **Restricted by a profile** and only whoever manages the computer can change that.

Then just open it. The first screen walks you through the two things it needs: a speech model (about 148 MB, downloaded once, only when you press the button) and microphone access. After that you can record. Everything else is optional and in **Settings**.

The name comes from *ishara* (इशारा), Hindi/Urdu for a quiet hint or signal, like a glance across the table.

## Why Meetesh

- **Private by design.** Audio and transcripts stay on your device. After the one-time model download, the app works fully offline. Nothing is uploaded.
- **Local models.** Speech recognition ([whisper.cpp](https://github.com/ggml-org/whisper.cpp), or NVIDIA Parakeet on ONNX Runtime) and live hints ([llama.cpp](https://github.com/ggml-org/llama.cpp) with Gemma 4 E2B) run on-device. No API keys needed. An online model for the meeting notes is an opt-in extra (see Privacy).
- **Light and native.** Built with [Tauri](https://tauri.app) and Rust, not Electron.
- **Swappable models.** Models are listed in a manifest, not hard-coded, so improving or replacing one is a data change.
- **Open source (MIT).** Read it, fork it, improve it.

## Screenshots

These show the interface running against the built-in sample-data backend (see [CONTRIBUTING.md](CONTRIBUTING.md)), so the transcript text is sample text, not a real recording.

![The live screen while recording](docs/screenshots/live-screen.png)
*While recording: the transcript on the left (You and Others), live assist on the right with the hint button, automatic hints and the current hint.*

![The review page after a meeting](docs/screenshots/review-notes.png)
*After the meeting: tabs for Notes, Transcript and Goals; rarer actions are in the ⋯ menu.*

![The transcript tab with You and Others labels](docs/screenshots/review-transcript.png)
*The transcript of a call: your microphone and the other participants' audio, labelled You and Others.*

![The Settings dialog with a model choice per job](docs/screenshots/settings.png)

![Features: one switch per feature, with what each needs](docs/screenshots/features.png)

![Permissions: each feature, required or optional, with its state and what you can do](docs/screenshots/permissions.png)

![Optional online meeting notes: off by default, a plain warning, a key in the keychain, and a consent box before it can be turned on](docs/screenshots/online-notes.png)
*Settings: one model choice for each job (speech, hints, notes), with downloads in the same place.*

<img src="docs/screenshots/narrow-live.png" alt="The live screen at phone width" width="260">

*A narrow window: the assist area moves under the transcript.*

## What works today

| Feature | State |
|---|---|
| Record from the microphone, saved as crash-safe segments (about 1 s of audio at risk after a crash) | Working |
| Recover interrupted recordings on next launch | Working |
| Local transcription of a finished recording (Whisper) with timestamps | Working |
| Live transcription while recording (text a few seconds behind speech) | Working |
| Quiet or distant voices are no longer ignored: speech detection follows the room's noise level instead of a fixed volume, and each chunk is volume-normalized before Whisper hears it (on synthetic speech from a faint microphone: 62 of 62 words lost before, 0 lost now) | Working on synthetic speech; needs confirming on real recordings ([#4](https://github.com/nareshipme/Meetesh/issues/4)) |
| Model downloads you can pause, resume, retry or discard, with progress and a SHA-256 check (hashed while downloading, so there is no wait at 100%) | Working |
| Models load in the background at startup, with a progress bar (real percentage for the live-assist model) and a warm-up, so the first hint is not slow | Working |
| Live assist: ask for a short hint from the last few minutes (button or Ctrl/Cmd+Shift+H), written by an on-device model (Gemma 4 E2B), streamed into the window and labelled GPU or CPU | Working (manual trigger) |
| If the GPU cannot run the model, hints automatically fall back to the CPU, the sidebar says "CPU (GPU failed)", and llama.cpp's own error goes to the log | Working (a GPU failure is simulated in tests) |
| GPU for live assist: Metal on macOS, opt-in Vulkan on Windows and Linux (see [GPU acceleration](#gpu-acceleration)) | Metal compiles in CI but is failing on at least one Mac ([#3](https://github.com/nareshipme/Meetesh/issues/3)); Vulkan verified with a software Vulkan device only |
| `gpu_probe` tool that tries the known GPU workarounds and reports which one works | Working (Linux verified) |
| Hints never slow down live transcription: while the transcriber has work pending, hint generation pauses (in small steps, bounded so a hint is never starved). Measured with both real models on a 4-core CPU: live text arrived over 30 s late on average (up to 50 s) while hints ran before, and 2.6 s late now, about the same as with no hints (2.3 s) | Working |
| **Automatic hints (opt-in)**: the "Auto hints" menu above the transcript (off by default, remembered). *On questions*: when the other participants ask something (needs system audio, which is what tells their voice from yours) and you have not started answering within 1.5 s. *Questions and pauses*: also after 12 s of quiet following a stretch of talk (at least 30 words), which works with a microphone alone. At most one automatic hint per 45 s; a hint that finds nothing useful stays silent, and it is labelled "after a question" or "during a pause" | Rules unit-tested, wiring only exercised against the mock backend; **not yet tried on a real call** |
| **Hints remember earlier meetings**: when a hint is written, the app picks the words that matter in the last few minutes ("vendor", "contract"), looks them up in the local search index of all your other meetings (notes first, then transcript lines), and shows the model up to three short excerpts with the meeting's name and day. The hint says where it came from, and the hint card lists the meetings it saw as chips that open them. It is keyword matching, not meaning: it finds "the vendor contract" when it is called that again, not a paraphrase. Nothing leaves the device. With the real Gemma 4 E2B on a scripted case (an earlier meeting capped a contract at 40 thousand; the current call asks to sign for 60) the hint without memory was generic ("Ask if there is flexibility on the budget") and with memory it said "Can we revisit the $40,000 limit mentioned in the budget review meeting?"; it took about 4 s longer on a CPU (8.1 s against 11.9 s) because the prompt is longer | Working in unit tests and one scripted real-model case; not yet tried on real meetings |
| **Live points ("Now discussing")**: while recording, a short list in the live assist column of what is being discussed right now plus the points, decisions ("Decided: …") and open questions ("Open: …") so far, updated by itself about once a minute from the lines said since the last update (so the prompt stays small however long the meeting is). It never competes with a hint (it steps aside and is redone), and on a slow machine it rests longer between updates (at least a minute, or twice as long as the last update took). On/off in the panel and in Settings, on by default. Real Gemma 4 E2B on a 4-core CPU, scripted three-topic call: each update took 16 to 20 s, the "now" line followed each topic and decisions and open questions were marked, but older points were kept word for word rather than merged | Working in unit tests and one scripted real-model case; not yet tried on a real call |
| Optional meeting goals that keep hints on topic | Working |
| One-click recording: **New recording** (Ctrl/Cmd+N) opens the consent notice straight away, so starting is one click plus Enter. The consent reminder is still shown before every recording. The microphone is chosen in the same step and remembered | Working |
| **System audio: the other participants.** Tick "Also record the other participants" in the consent step and what the computer plays (a call in Zoom, Meet, Teams, a browser) is recorded as a second track, transcribed live next to your microphone, and shown as **You** / **Others**. Hints see who said what. Windows: WASAPI loopback of the default speakers. macOS 14.4+: a Core Audio tap (asks for "System Audio Recording Only", its own permission, not screen recording); macOS 13 to 14.3, or if the tap cannot start: ScreenCaptureKit (asks for Screen & System Audio Recording). Linux: not yet. If the second track cannot start, the microphone recording carries on and you are told | Implemented and compiled for Windows and macOS in this environment, tested with synthetic audio; **not yet run on real Windows or macOS hardware** (see [TESTING.md](TESTING.md#system-audio-the-other-participants)) |
| **Meeting notes**: after a recording stops (or on demand with **✦ Write meeting notes** / **Regenerate**) the on-device model writes a short summary, decisions and action items, saved with the meeting, copyable, with a progress bar and Cancel. Long meetings are summarized in steps (transcript parts become notes, notes become the summary) so they fit the model's 4k context. Notes are written **in the background, one meeting at a time, in a line** (ask for several and they queue; the Notes tab says "waiting for its turn, 2 ahead"). A hint you ask for always goes first: the notes step stops, waits and is redone afterwards, so the hint is not delayed (measured: a hint asked 4 s into the notes took 6.0 s, the same as on an idle model). On a machine without a GPU, notes **pause while you record**, so live transcription keeps up, and carry on by themselves afterwards; with a GPU model they keep running. Nothing is cancelled by any of this, only by you | Working. Real Gemma 4 E2B on a 4-core CPU, scripted call: 11 lines took 29 s; 176 lines (about 26 minutes of speech, 4 steps) took 222 s, and the notes were faithful. Quality checked on scripted dialogue only, not yet on a real meeting |
| **Readable default titles**: a new meeting is called "Meeting on Sun 22 Nov, 3:45 PM" (the year only when it is not this year) instead of "Meeting 2026-11-22 15:45"; untouched old ones are renamed on upgrade, titles you chose never are | Working |
| **Automatic titles** ([#7](https://github.com/nareshipme/Meetesh/issues/7)): once the notes are written, a meeting that still has the date placeholder ("Meeting on Sun 22 Nov, 3:45 PM") gets a short title from the model, e.g. "Onboarding flow launch date decision" (about 6 s on a 4-core CPU). A title you typed is never replaced, whether you typed it before or after (it is tracked per meeting, and existing custom titles were marked as yours when you upgrade) | Working |
| **Search** across everything: titles, notes and transcript lines, as you type (Ctrl/Cmd+K), with the matched words highlighted and up to three places per meeting (a transcript hit shows its timestamp). Every word must appear, each as a prefix ("quarter road" finds "quarterly roadmap"); case and accents are ignored. Built on SQLite FTS5, so it stays on the device; on a synthetic archive of 500 meetings and 200,000 transcript lines, building the index took 0.3 s (once, on upgrade), a search of two common words 80 ms, and saving a live line with the index kept up to date 0.9 ms. Live text is searchable as it arrives | Working |
| **Markdown export**: **Copy Markdown** or **Export Markdown** (a `.md` file in the app's `exports` folder) with title, date, duration, goals, notes and the transcript (You / Others when both sides were recorded) | Working |
| Meetings list, rename, delete (audio is deleted with the meeting), WAV export | Working |
| **A calmer layout**: while recording, a *live screen* (transcript on the left; on the right the hint button, the automatic-hints menu, the current hint and the meeting goals). After recording, a *review page* with tabs **Notes / Transcript / Goals**, and a **⋯** menu for the rarer actions (copy or export Markdown, export audio, re-transcribe, delete). Everything you set up once is in one **Settings** dialog (gear, or Ctrl/Cmd+,). The sidebar is only meetings, search and a one-line model status | Working in the mock-backend UI checks; not yet used on real hardware |
| **Choose the model for each job** (closes [#8](https://github.com/nareshipme/Meetesh/issues/8)): speech to text (Whisper Tiny, Base, Small compact, or Parakeet TDT 0.6B v3), hints (Qwen2.5 0.5B, Gemma 3 1B, Gemma 4 E2B, Gemma 3 4B) and meeting notes and titles (same as hints, or another model, e.g. a bigger one since it runs in the background). Choices are remembered; a model that is not installed shows its download in the same box; a model nobody uses any more is released from memory | Selection logic unit-tested; see "Model choices" below for what was measured |
| **Parakeet speech engine** (second engine next to Whisper): NVIDIA Parakeet TDT 0.6B v3, int8, 670 MB in a folder of three files. It writes punctuation and capitals, detects the language itself (25 European languages; **not** Hindi or other Indian languages) and is several times faster than Whisper Small on CPU. Whisper stays the default | Real model run in a Linux sandbox (see "Model choices"); not yet tried on a real call, macOS or Windows ([docs/VERIFICATION.md](docs/VERIFICATION.md)) |
| **Optional online model for meeting notes and titles** (OpenRouter free models, Sarvam, or any OpenAI-compatible address, including Ollama on this computer). Off by default. Turning it on needs a ticked consent box; the key goes into the operating system's keychain; notes are then written online when you click the button (or after every meeting, only if you also choose that); hints and live points never go online. A busy provider is retried with backoff; an empty reply is an error; error messages never contain the key or your text; plain `http://` is refused except for this computer | Client tested against a local mock server (request format, both key styles, retries and Retry-After, errors, cancel, model list); the card checked in the mock-backend UI. **Not tried against a real provider** (the build machine cannot reach them) or with the real keychain |
| **Permissions screen** (Settings > Permissions): every permission with the feature that needs it, **Required** or **Optional**, its state, and what you lose without it. Only the microphone (and Meetesh's own files) is required. The microphone and macOS "Screen & System Audio Recording" can be asked for here and are taken back in the system's settings (an app cannot revoke a system permission; the button opens the right page). Two switches are Meetesh's own and take effect at once: **Internet access** (off = offline mode: no model downloads, no online notes, no network request at all) and **record the other participants**. The keychain row shows whether an API key is stored and removes it. Shown again whenever you return to the window | Rules and wording unit-tested; checked in the mock-backend UI (17 checks). A microphone restricted by a profile (work Macs) shows as **Restricted by a profile**, and recording or listening is refused rather than capturing silence. The macOS and Windows state checks are **not verified on real machines** (macOS code compiled in CI only) |
| **Features list** (Settings > Features): every feature with its own switch, grouped (recording, hints, notes, online): hear the other participants, listen for meetings by itself (can be turned off here; it is turned on from the bar after a confirmation), hints, automatic hints, hints remembering earlier meetings, live points, automatic notes, automatic titles, online notes. Turning one off really stops it where it is used (no Hint button, no automatic offers, no memory lookup, no notes started by themselves, ...). A feature that needs another one says so and cannot be switched on until that is on; online notes can only be switched on after the setup and consent under their own card. The list, defaults and dependency rules are unit-tested; the same switch for the other participants is shared with Settings > Permissions | Rules unit-tested; checked in the mock-backend UI (21 checks, including the Hint button disappearing). Not yet used on real hardware |
| **Listening for meetings by itself** (off until you turn it on, from the bar at the top of the window, after a confirmation). While the app is open it watches the microphone, and the other participants' audio when that is allowed, with a very light speech detector. Nothing is saved or transcribed while nobody talks: only the last 15 seconds are held in memory. When someone has talked for about four seconds (and kept going), a meeting starts by itself, beginning with those 15 seconds so the first words are not lost, and uses the same recording, live transcript, hints and notes as the Record button. After five quiet minutes, or three hours, it stops. A "meeting" with less than 20 seconds of speech is deleted again (the bar counts these as skipped). You can pause it for 30 minutes, an hour or until you resume, and turn it off in the bar or in Settings > Features; if you press Stop yourself it does not start another for half an hour. It only listens while the app is open, and comes back by itself the next time the app opens if it was on. Windows and macOS (macOS asks for the microphone, and for Screen & System Audio Recording if the other participants are included) | The rules (when a meeting starts and ends) are unit-tested without a microphone; the controller compiles for Linux, and for Windows and macOS in CI only; the bar is checked in the mock-backend UI (11 checks). **Not yet tried with a real microphone or a real meeting** |
| **Audio is not kept by default** (Settings > Audio): once a meeting's transcript is complete its audio files (both tracks) are deleted and only the text, notes and duration stay. Other choices: keep for 7 days, 30 days, or until you delete the meeting. Applies to meetings recorded after you update; meetings recorded before keep their audio. A recording that was interrupted by a crash, or one still being recorded, is never deleted, and neither is audio whose transcript failed. A meeting without audio cannot be re-transcribed or exported as audio, and says so | Rules unit-tested (8 tests, including the upgrade line and a crash); the setting checked in the mock-backend UI. Not yet seen on a real recording |
| **Menu bar / tray icon:** an icon in the macOS menu bar, Windows notification area or Linux tray shows whether you are recording and offers New recording… (the window opens on the consent step), Stop recording, pause/resume/stop listening, Open, Settings and Quit. Closing the window while recording keeps recording; use the icon to reopen | Compiled in CI for all three systems and the window-side handling checked against the mock backend; **the icon itself is not yet seen on real macOS, Windows or Linux desktops** (see [TESTING.md](TESTING.md#6h-menu-bar--tray-icon)) |
| **Connect other apps (MCP):** Settings > Other apps (off until you agree) lets an AI app on this computer read your meetings through MCP: list, search, read one, and follow the meeting being recorded. Read-only; it cannot start or stop recording. The other app runs `Meetesh --mcp` (the settings page gives the line to paste, e.g. for Claude Desktop). While it is on, any program that can run Meetesh on your computer can read your transcripts | Server, switch and read-only access unit-tested (protocol handshake, refused while off, cannot change data, live meeting) and run end to end through the real binary over standard input/output; settings screen checked in the mock UI. **Not yet tried from Claude Desktop or another real client**, nor on Windows (see [TESTING.md](TESTING.md#6i-connect-other-apps-mcp)) |
| **Speaker labels** (Settings > Models > Speaker labels, a 384 MB optional download; switch in Settings > Features): once a meeting is transcribed, Meetesh works out who spoke each line and the transcript, the Markdown export, copied text and the notes say **Speaker 1, Speaker 2, ...** instead of **Others** (up to 8 people; you stay **You**). With the other participants recorded on their own track, only that track is split; with one microphone in a room, the microphone is. A track with only one voice gets no labels. It runs on this device (NVIDIA Sortformer v3 on the ONNX Runtime that Parakeet uses, so **not on Intel Macs**), reads the audio a piece at a time, and takes about a minute per hour of meeting. It happens before the notes are written and before audio is deleted (Settings > Audio), so it works under the default "do not keep audio"; for older meetings or one recorded before the model was downloaded use **⋯ > Tell the speakers apart** while the audio is kept. **Click a speaker's name in the Transcript tab to name them** ("Speaker 2" becomes "Priya", up to 60 characters, empty goes back): the name is on all their lines, in the copied text and in the Markdown export of **that meeting only**; nothing is remembered about the voice. Notes written before you named someone keep saying "Speaker 2" until you press Regenerate. Working the speakers out again, or transcribing again, drops the names (the numbering may change). **People** (Settings > People, off until you agree; needs a 25 MB voice model under Models): name a speaker, choose **Remember this voice**, and later meetings suggest "Speaker 2 sounds like Priya" with **Yes** / **No** (a click always decides; wrong suggestions are only a dismiss away). The fingerprint is a list of numbers made on this computer, kept with your meetings because the audio is deleted; it is biometric data, so each person or all of it can be deleted in Settings > People | Measured on scripted meetings with neural text-to-speech voices ([docs/bench/diarization](docs/bench/diarization/README.md)): 2, 3 and 4 voices found correctly, 91 to 95 % of speech given to the right speaker, also with overlapping turns and noise; a one-hour file in 68 s and under 1 GB of memory. **Not tried on a real meeting**: real rooms, one microphone and similar voices will be worse. Voice fingerprints ([docs/bench/people](docs/bench/people/README.md)): 80 clips from 10 synthetic voices, same-voice similarity median 0.89 against 0.10 for different voices, 30 of 30 remembered voices matched, no stranger named at the shipped threshold; real voices not yet tried. Rules, database and export unit-tested; the real model run through the app's own code on a 3-voice meeting (all 10 lines right); screens checked in the mock-backend UI |
| Responsive, dark-mode-aware UI | Working |

What a person has actually tried on real hardware, and what only has automated checks, is tracked in [docs/VERIFICATION.md](docs/VERIFICATION.md).

## Roadmap

| | Planned |
|---|---|
| Next | A global hotkey and a hint overlay that floats over other apps (so a hint is visible while another app is in front) |
| Then | Choosing where an export is saved (a file dialog), exporting several meetings, a Claude-with-your-own-key option for summaries (an idea, not a plan) |
| Then | System audio on Linux (PipeWire/PulseAudio monitor), and capturing one app or window instead of everything |
| Then | Settings and onboarding, signed installers and auto-update |
| Next (continuing "listening") | Remembered voices you name once ("People", local only, on by default but inert until you install the voice model and name a speaker, deletable), meetings grouped by who and what, and notes that add up across a series |
| Later | Mobile companion app, audio-file import |

## Known issues and planned work

Tracked as GitHub issues:

| Issue | Kind |
|---|---|
| [#3 GPU is not used for model inference](https://github.com/nareshipme/Meetesh/issues/3) (diagnostics, log capture and opt-in Vulkan added; the Mac cause still needs a `gpu_probe` run) | Bug |
| [#4 Missing words in the live transcript: improve audio before transcription](https://github.com/nareshipme/Meetesh/issues/4) (quiet-microphone loss fixed in tests; real-speech confirmation and a larger model option still open) | Improvement |

## Limitations

- Automatic hints only show inside the Meetesh window for now (no overlay or notification over other apps yet). A question is recognised from its wording ("?" or an opening like "Can you…"), so a rhetorical question counts and a question Whisper did not punctuate may be missed. With a microphone alone, questions cannot be told from your own speech, so only the pause trigger applies.
- The live-assist model is a 3.1 GB download and, once downloaded, is loaded into memory at every start (about 4 GB). A per-user switch to load it only on demand is planned.
- Models may run on the CPU even when a GPU is present ([#3](https://github.com/nareshipme/Meetesh/issues/3)). Speech recognition (Whisper) always runs on the CPU. On a CPU-only 4-core Linux machine a hint takes about 6 s.
- Meeting notes need the live-assist model (the same 3.1 GB download). On a CPU-only 4-core machine each step of about 2,000 tokens of transcript took 20 to 85 s in our runs, so a one-hour meeting can take around ten minutes (it runs in the background and can be cancelled; a GPU is much faster). Notes can mishear or omit things, like the transcript they come from.
- A hint can take longer to appear while people are talking, because it yields the processor to live transcription (a few seconds longer on a CPU-only machine; the transcript is never held up).
- Some words can still be missing or wrong in the live transcript ([#4](https://github.com/nareshipme/Meetesh/issues/4)). Faint voices used to be dropped entirely; that is fixed on synthetic test speech but not yet confirmed on real recordings. The default speech model (Whisper base) also simply mishears words, more so with accents and noise; a larger model is not offered yet.
- The other side of a call is captured as one "Others" track: everything the computer plays, so music or notification sounds are included, and several remote speakers are not told apart. Use headphones: with speakers, your microphone also hears the call and the same words appear under both You and Others. Linux has no system-audio capture yet. Not yet verified on real Windows or macOS hardware.
- Packaged macOS builds require macOS 13 or newer (ScreenCaptureKit audio).
- English-only speech models are in the manifest for now.
- One recording per meeting.
- Whisper can mishear words, especially with noise or accents. The transcript is editable data, not ground truth.

## Models will not download

Models come from huggingface.co. If your network blocks it (a company or school network, some countries) or inspects encrypted traffic, a download fails with a plain explanation (for example "Could not find huggingface.co" or "the security certificate was refused"). Open **Settings > Models > Cannot download models?**:

1. **Download from somewhere else:** pick another download address (a community mirror, your company's own, or one on this computer) and/or a proxy, press **Test** to see whether it works and why not, then **Save**. Every file is checked against a fixed checksum, so any address is safe: a wrong or tampered file is rejected.
2. **Download the files yourself:** each model lists its files with the exact name to give them, a link to copy, the size and the checksum. Download them on a network that allows it (or another computer), put them in the models folder (**Open the models folder** shows and opens it), then press **Check my files** for that model.

Meetesh trusts the operating system's own certificates, so a company certificate installed in macOS or Windows is accepted. Online meeting notes, if you use them, need their own provider's address to be reachable.

## Troubleshooting

**The live-assist row says "CPU" or "CPU (GPU failed)", or a hint failed with "llama decode failed".** The GPU could not run the model (seen with Metal on macOS). Meetesh falls back to the CPU automatically, and llama.cpp's own error message is written to the log file, so nothing is lost. To find out which GPU setting works on your machine, run the probe. It tries the known workarounds, each in a fresh process, and prints which one works and the real error from the ones that fail:

```bash
cargo run -p meetesh-core --example gpu_probe --features metal      # macOS
cargo run -p meetesh-core --example gpu_probe --features vulkan     # Windows / Linux (needs the Vulkan SDK)
```
It looks for the model in the app's models folder; or pass the path as the last argument. Paste the whole output into [#3](https://github.com/nareshipme/Meetesh/issues/3), together with your Mac model, chip, macOS version and memory.

Other switches: `MEETESH_GPU=off` forces the CPU, and `MEETESH_LLAMA_LOGS=1` also writes llama.cpp's routine messages to the log (very chatty).

**Where is the log file?** In the app's log folder, usually `~/Library/Logs/app.meetesh.desktop/` on macOS, `%LOCALAPPDATA%\app.meetesh.desktop\logs` on Windows and `~/.local/share/app.meetesh.desktop/logs` on Linux. The sidebar shows the exact folder when the GPU failed. Logs never contain transcript or audio content.

**A model download is stuck or failed.** Use Pause, Resume, Retry or Discard in the model panel. A paused or failed download keeps what it already has, so Resume continues from there.

**A model fails to load ("Could not load").** Press Retry in the model panel. If it keeps failing, there may not be enough free memory (the assist model needs about 4 GB).

**Where is my data?** The database, recordings and models live in the app data folder (see [TESTING.md](TESTING.md)). Deleting a meeting deletes its audio.

## Build from source

You need Rust, Node 20+, a C/C++ toolchain with `cmake` and clang (Whisper compiles from source on the first build), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
git clone https://github.com/nareshipme/Meetesh.git
cd Meetesh
npm install
npm run tauri dev
```

The first build takes several minutes: Whisper and llama.cpp compile from source, and dependencies are built optimized even in dev builds (so hashing a 3 GB model is fast). Then in the app:
1. Open **Settings** (the gear, or Ctrl/Cmd+,) and download the speech model (Whisper Base, about 148 MB, once). The optional live-assist model (Gemma 4 E2B) is 3.1 GB; a smaller, faster one (Gemma 3 1B, 0.8 GB) is also offered. Downloaded models load in the background at every start; the bar at the top shows progress.
2. Click **● New recording** (or press Ctrl/Cmd+N) and confirm the consent notice. Your OS may ask for microphone permission.
3. Talk. Live text appears as you speak. Click **Stop** when done.

See [TESTING.md](TESTING.md) for a full manual test checklist.

## GPU acceleration

Only the live-assist model (llama.cpp) can use the GPU. Speech recognition runs on the CPU on every platform.

| Platform | How |
|---|---|
| macOS | Metal is compiled in automatically. If it fails on your Mac the app falls back to the CPU (see Troubleshooting). |
| Windows, Linux | **Opt-in** Vulkan (a normal build has no GPU support at all, and the sidebar then says "CPU (no GPU support in this build)") (works with NVIDIA, AMD and Intel GPUs). Install the Vulkan SDK first (Windows: LunarG SDK; Ubuntu: `sudo apt install libvulkan-dev glslc spirv-headers`), then run `npm run tauri:gpu` (the same as `npm run tauri dev -- --features vulkan`). |

**Windows Vulkan build.** It builds, but only with the Ninja generator. With the default Visual Studio generator, llama.cpp's shader generator fails (`CMake error : Not a file: ...cmake_install.cmake`, "cannot find the batch label specified - VCEnd"), on Visual Studio 2022 and 18 alike and with short paths, so this is not the path limit or the Visual Studio version. CI shows the following works on a clean machine: install the LunarG Vulkan SDK and Ninja, open an **x64 Native Tools Command Prompt for VS**, then

```bat
set CMAKE_GENERATOR=Ninja
npm run tauri:gpu
```

CI built it this way in about 8 minutes and a program linked against the Vulkan loader started (the runner has no GPU, so nothing was run on one). **Whether it uses your GPU and how fast is not yet verified**; the live-assist row should say "GPU", and please send the time a hint takes.

The Vulkan build has been verified to compile, load the model onto a Vulkan device and generate with it on Linux using a software Vulkan driver (so the speed on a real GPU is not yet measured). CUDA is not wired up yet.

## Model choices

Each job picks its own model in **Settings**. What we measured on a 4-core CPU with no GPU (Linux sandbox), so you can choose, and so you can compare with your own machine:

**Speech to text.** Mean word error rate over seven synthetic scenarios (clean, quiet, noisy, rushed, trailing off, hum, far microphone; machine-made speech, so absolute numbers are pessimistic and only the comparison matters). Lower is better; "live" is the path used while recording, "whole" is a pass over the finished recording.

| Model | Download | Live | Whole | Time for the bench |
|---|---|---|---|---|
| Whisper Tiny (English) | 78 MB | 23.0% | 21.2% | 175 s (includes a first compile) |
| Whisper Base (English), the default | 148 MB | 18.4% | 14.1% | 288 s |
| Whisper Base, 5-bit | 60 MB | 21.0% | 15.4% | 261 s (not offered: smaller but not faster) |
| Whisper Small (English, compact) | 190 MB | 15.4% | 10.4% | 854 s (measured while other work ran, so roughly 2.5 to 3 times Base) |
| Parakeet TDT 0.6B v3 (int8, 25 European languages) | 670 MB | 17.7% | 15.7% | 47 s |

Speed, measured separately with nothing else running (`report_speed` in the bench: 26 s of speech, one warm-up pass first): Parakeet **14 to 16 times faster than real time**, Whisper Tiny 7.2x, Whisper Base 3.5x, Whisper Small (compact) 0.9x, which is slower than real time on 4 cores, so while recording it could fall behind.

How to read the Parakeet row: its mean is pulled up by one scenario. On the six ordinary scenarios (clean, quiet, noisy, rushed, trailing off, hum) it made about 9% word errors live and 9% on the whole file, against 12 to 29% for Whisper Base; it also adds punctuation and capital letters itself. On the very faint, distant microphone scenario (speech at -48 dB, noise at -58 dB) it did clearly worse: 69% live and 58% whole, against 24% and 21% for Whisper Base. So Parakeet looks better for normal laptop microphones and worse for a very quiet or far-away one. This is machine-made speech and one 62-word script, so the differences are indicative only; confirming on real voices is on the checklist in [docs/VERIFICATION.md](docs/VERIFICATION.md). It is not the default: Whisper Base stays the default until someone has tried both on real calls.

**Language models** (same scripted 11-line call and 176-line meeting for all):

| Model | Download | Memory | A hint | Notes, short call | Notes, 26 min | Title |
|---|---|---|---|---|---|---|
| Gemma 3 1B | 0.8 GB | 0.9 GB | 4.1 to 4.6 s | 19 s | 145 s | 3.5 s |
| Gemma 4 E2B, the default | 3.1 GB | about 4 GB | about 6 s | 29 s | 222 s | 6.4 s |
| Gemma 3 4B | 2.5 GB | 3.9 GB | 12.7 to 13.1 s | 46 s | 354 s | 9.7 s |

**Tiny models for hints** (all under 1 GB; five scripted meeting moments, same prompt, one run each at the hint temperature, 4-core CPU, nothing else running; `hint_models` in the tests):

| Model | File | Memory | Hint (mean) | Follows the format | What it did |
|---|---|---|---|---|---|
| Gemma 3 270M | 253 MB | 0.3 GB | 0.5 s | 5/5 | **Returned nothing at all** for every case (not investigated: it may be our prompt handling or the model; not offered) |
| SmolLM2 360M | 386 MB | 0.4 GB | 3.0 s | 2/5 | Chatty: three sentences, quoted timestamps, invented a reply to the speaker; not offered |
| Qwen3 0.6B | 397 MB | 0.6 GB | 1.9 s | 5/5 | Answered "NO_HINT" or "What should I say next?" almost every time; useless as set up; not offered |
| **Qwen2.5 0.5B** | 491 MB | 0.5 GB | 2.6 s | 5/5 | Short "You should ask: ..." hints, mostly about the right thing (budget review, the support tier), one off the point, and it did not stay quiet during small talk. **Offered as "tiny"** |
| Llama 3.2 1B | 808 MB | 1.2 GB | 4.2 s | 5/5 | Formulaic "You could ask: ..." and not better than Gemma 3 1B, with more memory; not offered |
| Gemma 3 1B (comparison) | 806 MB | 0.8 GB | 4.0 s | 5/5 | The tersest and most to the point; stays the recommended small model |

So nothing beat Gemma 3 1B on the hint text; Qwen2.5 0.5B is the one trade worth offering (about a third faster and 40% smaller, for plainer hints). Honest limits: five invented moments, one run each, a keyword check that is only a rough guide, and I read the hints myself. Qwen3 may do better with its thinking mode handled differently, and Gemma 3 270M may be fixable; neither was tried further.

What the notes looked like: Gemma 4 E2B was faithful to the script; Gemma 3 1B was faster but repeated bullets and put action items under decisions; Gemma 3 4B was well structured but not clearly better than E2B on this script, and slower, so it is offered as an alternative, not as an upgrade. These are single scripted dialogues, not real meetings: treat the quality notes as a first impression. A GPU changes all the speeds.

### Building a binary to give to other people

By default whisper.cpp is compiled for the CPU of the machine that builds it (`-march=native`), which is fastest for you but crashes with "illegal instruction" on an older CPU. For anything you distribute, build with `GGML_NATIVE=OFF` (CI does, after a real SIGILL on a CI runner whose cached build came from a different CPU model). llama.cpp already avoids native code unless you set `RUSTFLAGS=-C target-cpu=native`.

## How it works

```
mic (cpal) ─> resample to 16 kHz mono ─┬─> segmented WAV on disk   (crash-safe)
                                       ├─> level meter
                                       └─> VAD chunker ─> bounded queue ─> Whisper worker ─> transcript (SQLite) ─> UI

system audio (WASAPI loopback / Core Audio tap / ScreenCaptureKit) ─> same pipeline, own folder (recordings/<id>/system) and own
                                       VAD chunker, tagged "Others"; padded with silence so both tracks share one clock
```

- The audio callback never blocks. Slow transcription drops live chunks (counted) instead of slowing capture, and a full pass over the saved audio fills any gaps after you stop.
- Everything that does not depend on the operating system lives in a platform-neutral Rust crate, so other front ends (and later a mobile app) can reuse it.

```
crates/meetesh-core/   platform-neutral core: storage, audio pipeline, ASR, model manager (no desktop-only deps)
src-tauri/             desktop shell: microphone and system-audio capture (capture.rs, system_audio/) and thin Tauri commands over the core (commands/, state, live, events)
src/                   React + TypeScript UI: components/, hooks/, lib/ (all backend calls go through src/api.ts)
prototype-web/         the original Python/browser prototype, kept for reference
```

Meeting notes use the same on-device model: `crates/meetesh-core/src/assist/summary.rs` (prompts, parsing and the step-by-step plan for long meetings) is pure and tested with a scripted fake model; `src-tauri/src/commands/summary.rs` runs it in the background.

Models are described in [`crates/meetesh-core/manifest.json`](crates/meetesh-core/manifest.json): id, URL, SHA-256, size, license and per-device defaults.

## Development

```bash
cargo test --workspace      # unit and end-to-end tests, no hardware or models needed
```

Tests that run a real speech model are opt-in:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-tiny.en.bin \
  cargo test -p meetesh-core --features whisper --test whisper_fixture --test whisper_live -- --nocapture
```

```bash
npm run tauri build         # installers for the OS you build on
```

### Transcription quality bench

Changes to voice detection, chunking or volume handling must be measured, not guessed. `tests/asr_quality.rs` plays known sentences (synthetic speech, see `tests/fixtures/speech/README.md`) through the pipeline in different conditions (clean, quiet, noisy, no pauses, trailing off, hum, faint far-away microphone) and reports the word error rate and how many words went missing, for the live path and for the whole recording:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-base.en.bin \
  cargo test -p meetesh-core --features whisper --test asr_quality -- --nocapture
# one change at a time (old behaviour, each feature alone, everything):
MEETESH_ABLATION=1 MEETESH_TEST_MODEL=... cargo test -p meetesh-core --features whisper --test asr_quality ablation -- --nocapture
```

For Parakeet the same bench runs against a folder with `encoder-model.int8.onnx`, `decoder_joint-model.int8.onnx` and `vocab.txt` (the app downloads these for you into `models/parakeet-tdt-0.6b-v3-int8/`):

```bash
MEETESH_TEST_PARAKEET=/path/to/folder cargo test --release -p meetesh-core --features parakeet --test asr_quality -- --nocapture
MEETESH_TEST_PARAKEET=/path/to/folder cargo test --release -p meetesh-core --features parakeet --test parakeet_real -- --nocapture
```

The Parakeet engine is a default feature of the app (`parakeet`): the build downloads a prebuilt ONNX Runtime from the `ort` project's CDN and links it in, so nothing extra has to be installed or shipped. **Intel Macs are the exception**: ONNX Runtime ships no prebuilt library for them, so there the Parakeet engine is simply left out of the build (the model is not offered; Whisper works as everywhere). On a machine that cannot download it (offline, or a locked-down network), use `--features parakeet-dynamic` instead and point `ORT_DYLIB_PATH` at an ONNX Runtime library (for example the one inside the `onnxruntime` Python wheel); **Linux needs a recent system for the default build:** the prebuilt ONNX Runtime was compiled against glibc 2.38 and a newer libstdc++, so linking it fails on Ubuntu 22.04 (CI hit exactly this and now builds on Ubuntu 24.04). On an older distribution build with `--no-default-features` (no Parakeet) or `parakeet-dynamic` with an ONNX Runtime library of your own. `cargo build -p meetesh --no-default-features` builds the app without Parakeet, and the model is then simply not offered.

The speech is synthetic, so it checks the audio handling and says nothing about Whisper's accuracy on real voices. Numbers vary by a few words between runs of different settings, so compare more than one model before trusting a small difference.

### Hints versus live transcription

`tests/hint_vs_live.rs` plays speech through live transcription in real time while hints are generated back to back, and reports how late each transcript segment arrives (no hints, hints that ignore transcription, hints that yield). It needs both models:

```bash
MEETESH_TEST_MODEL=/path/to/ggml-base.en.bin MEETESH_TEST_ASSIST_MODEL=/path/to/gemma-4-E2B-it-Q4_K_M.gguf \
  cargo test -p meetesh-core --features "whisper llm" --test hint_vs_live -- --nocapture
```

## Contributing

Issues, ideas and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Good places to start: testing on Windows or macOS, accuracy and latency reports with different microphones, and anything under "Roadmap".

## Privacy and recording consent

By default Meetesh does not send audio or transcripts anywhere. The one exception is the **optional online model for meeting notes and titles** in Settings: if you turn it on (it is off, and needs a ticked consent box and your own key), the *text* of the transcript, and later the notes it wrote, are sent to the provider you chose, only when notes or a title are written. Audio is never sent. What the provider keeps is decided by its terms; free models in particular may store or learn from what you send. Listening for meetings by itself keeps the microphone open while the app is open: it is off until you turn it on after a confirmation, only listens while the app is open, and keeps nothing while nobody talks. Recorded audio is deleted once its transcript is ready, unless you choose to keep it (Settings > Audio); telling the speakers apart looks at the audio on this device first and nothing leaves it. Capturing the other participants records everything your computer plays, so tell the people on the call, as with any recording. The only network access is downloading models you ask for (and, only if you turn it on, the online notes provider you choose). The app shows a consent reminder before each recording, but **you are responsible for following the recording laws and meeting etiquette that apply to you**. Many places require everyone's consent.

## License

[MIT](LICENSE) © Meetesh contributors.

Speech recognition uses [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT) and OpenAI Whisper model weights (MIT). Live assist uses [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT) and Google's Gemma 4 E2B (Apache-2.0, GGUF conversion by Unsloth). Models are downloaded on demand. Built with [Tauri](https://tauri.app), [cpal](https://github.com/RustAudio/cpal) and [rusqlite](https://github.com/rusqlite/rusqlite). Inspired by Meetily, the open-source meeting assistant.
