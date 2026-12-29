<p align="center">
  <img src="docs/brand/logo.png" alt="Meetesh" width="380">
</p>

<p align="center"><b>A private, local-first AI meeting assistant.</b><br>
Record a meeting, get a live transcript and notes, and ask for a quiet hint while people are talking.<br>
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


<p align="center">
  <img src="docs/gifs/record-live.gif" alt="Recording a meeting: live transcript on the left, live assist and a hint on the right" width="760">
</p>
<p align="center"><sub>The interface running against the built-in sample-data backend (the text is sample text, not a real call).</sub></p>

## Why Meetesh

- **Private by design.** Audio and transcripts stay on your computer. After the one-time model download it works fully offline. No account, no upload.
- **Speaks your languages.** Transcribes English, Hindi, Telugu, Chinese and French with multilingual Whisper models, and writes the notes in English ([details and limits](docs/LANGUAGES.md)).
- **Runs on your own models.** Speech recognition (whisper.cpp, or NVIDIA Parakeet) and the assistant (llama.cpp with Gemma) run on-device. An online model for the notes is an opt-in extra, off until you tick a consent box.
- **Light and native.** Tauri and Rust, not Electron. macOS, Windows and Linux.
- **Open source (MIT).** Read it, fork it, improve it.

## Quick start

1. **Download** the installer for your system below and open it. (Not code-signed yet: your system warns once. [Details](docs/INSTALL.md).)
2. **Follow the first screen.** It downloads a speech model (about 148 MB, once, only when you press the button) and asks for the microphone.
3. **Press New recording.** Say who is being recorded, press start, and the transcript appears as people talk. Press Stop and the notes write themselves.

## What you can do

**Live transcript, and a quiet hint when you want one.** Your microphone is "You". The other participants (a call) are "Others". Ask for a hint with one click, or let it offer one after a question.

**Let it listen for you.** Turn on listening and Meetesh starts and stops meetings by itself when people talk. It keeps nothing while nobody does, and you confirm before it ever turns on.

<p align="center"><img src="docs/gifs/listening.gif" alt="Turning on listening; a meeting starts by itself and is recorded" width="760"></p>

**Notes you did not have to write.** After each meeting: a summary, decisions and action items, written on your computer. Continue a meeting you stopped by mistake. Search everything. Export Markdown.

**Know who said what.** Speakers are told apart after the meeting (Speaker 1, Speaker 2). Optionally, Meetesh remembers a voice you name and suggests the name next time. You confirm every name. Its voice fingerprints stay on your computer and you can delete them.

**From the menu bar.** An icon in the menu bar (macOS) or notification area (Windows, Linux) starts, stops and pauses listening, and opens the meeting being recorded.

**Work, not just meetings.** Meetesh groups what comes back across meetings into threads of work (a contract, a launch, a hire). Home shows where things stand (Now / Next / Later, set by you), your open action items by thread with a "looks done" hint, what is worth a look (a thread gone quiet, an action of yours due soon), threads that look relevant to your profile as suggestions only, and what you were last doing. Each thread keeps a status (done, in progress, blocked, next step, what changed).

<p align="center"><img src="docs/gifs/threads.gif" alt="The Threads page: two threads with their priority, selecting one to see its status and where it stands, and changing its priority" width="760"></p>

**Ask your meetings.** Chat answers from your meetings only and shows where each answer came from. Pick how it is written (answer, bullets, table, email draft, status report, summary), copy it, or save it as a note. You can also ask it to star a meeting, set a category or add an action to a thread: it shows exactly what will change, you press **Do it**, and you can undo it.

<p align="center"><img src="docs/gifs/chat.gif" alt="Chat: asking what is open with Acme and getting a table with sources, then asking to star a meeting, confirming, and undoing it" width="760"></p>

**Group your meetings your way.** Press **Filter** above the list to group it by date, category, label, thread, speaker or starred, or to show only some meetings.

<p align="center"><img src="docs/gifs/grouping.gif" alt="The meeting list grouped by thread, then by category, then by date" width="760"></p>
<p align="center"><sub>The interface running against the built-in sample-data backend (sample text, not real meetings).</sub></p>

**Let your AI app read your meetings.** Optional and read-only: a connector (MCP) lets Claude Desktop or Cursor ask Meetesh for your meetings, live captions, notes and search. It cannot start, stop or change anything.

No MCP allowed at work? An AI agent can get the same read-only answers by running the `meetesh` command (`meetesh search acme pricing`) or from a web address on your computer, protected by a key. Both are under the same switch; [how to use them](docs/MCP.md#without-mcp-the-meetesh-command). The [`meetesh-read` skill](skills/meetesh-read/SKILL.md) teaches an assistant the command.
**Find a setting fast.** Settings are grouped in five tabs, and the search box looks across all of them.

<p align="center"><img src="docs/gifs/settings-search.gif" alt="Typing audio and then key in the Settings search box: only the matching settings stay" width="760"></p>

The full list, with what has been tried by hand and what has not, is in **[docs/FEATURES.md](docs/FEATURES.md)** and **[docs/VERIFICATION.md](docs/VERIFICATION.md)**.

## Install

Download the installer for your system (these are the v0.1.2 files; any newer ones are on the [Releases page](https://github.com/nareshipme/Meetesh/releases/latest)):

| System | File |
|---|---|
| **macOS** 13 or newer, Apple silicon (M1 and later) | [`Meetesh_0.1.2_aarch64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_aarch64.dmg): open it and drag Meetesh to Applications |
| **macOS** 13 or newer, Intel | [`Meetesh_0.1.2_x64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64.dmg) (no Parakeet speech model on Intel Macs: it is not available there; Whisper works) |

The installers are not code-signed yet, so your system will warn the first time (macOS: *Open Anyway* in System Settings > Privacy & Security; Windows: *More info* then *Run anyway*). **Meetesh does not need administrator rights.** Steps for computers where you are not an administrator, and what each password prompt is, are in **[docs/INSTALL.md](docs/INSTALL.md)**.

To build it yourself: **[docs/DEVELOPING.md](docs/DEVELOPING.md)**.

## Status

> **Early.** Recording, live transcription, hints, notes, search, speakers, listening, the menu bar icon and permissions are in and tested by machine. Only part of it has been used by hand on real macOS and Windows machines: [docs/VERIFICATION.md](docs/VERIFICATION.md) lists exactly which. Expect rough edges and please report them.

What is planned next, and the known problems, are in [docs/FEATURES.md](docs/FEATURES.md#roadmap). Stuck? [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Contributing

Issues and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to run the interface in a browser with a fake backend (no Rust build needed), the rules that keep the project private and portable, and good first issues.

The name comes from *ishara* (इशारा), Hindi/Urdu for a quiet hint or signal, like a glance across the table.

## Privacy and recording consent

By default Meetesh does not send audio or transcripts anywhere. The one exception is the **optional online model for meeting notes and titles** in Settings: if you turn it on (it is off, and needs a ticked consent box and your own key), the *text* of the transcript, and later the notes it wrote, are sent to the provider you chose, only when notes or a title are written. Audio is never sent. What the provider keeps is decided by its terms; free models in particular may store or learn from what you send. Listening for meetings by itself keeps the microphone open while the app is open: it is off until you turn it on after a confirmation, only listens while the app is open, and keeps nothing while nobody talks. Recorded audio is deleted once its transcript is ready, unless you choose to keep it (Settings > Audio); telling the speakers apart looks at the audio on this device first and nothing leaves it. Capturing the other participants records everything your computer plays, so tell the people on the call, as with any recording. The only network access is downloading models you ask for (and, only if you turn it on, the online notes provider you choose). The app shows a consent reminder before each recording, but **you are responsible for following the recording laws and meeting etiquette that apply to you**. Many places require everyone's consent.

## License

[MIT](LICENSE) © Meetesh contributors.

Speech recognition uses [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT) and OpenAI Whisper model weights (MIT). Live assist uses [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT) and Google's Gemma 4 E2B (Apache-2.0, GGUF conversion by Unsloth). Models are downloaded on demand. Built with [Tauri](https://tauri.app), [cpal](https://github.com/RustAudio/cpal) and [rusqlite](https://github.com/rusqlite/rusqlite). Inspired by Meetily, the open-source meeting assistant.
