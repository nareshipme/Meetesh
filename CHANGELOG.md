# Changelog

All notable changes to Meetesh. Dates are when a version was released. What has been tried by hand on real
machines, as opposed to tested by machine, is in [docs/VERIFICATION.md](docs/VERIFICATION.md).

## Unreleased

- **A skill for reading Meetesh without MCP.** `skills/meetesh-read/` lets an AI assistant answer questions from your meetings (notes, transcripts, tracks, open actions, search) for organisations that do not allow MCP servers. It runs a small helper, `crates/meetesh-core/examples/meetesh_read.rs`, that opens the database read-only and uses the same tools as the MCP server, so the Settings > Other apps switch still applies. A test checks that reading never changes the database file, that a newer schema is refused with a message, and that the switch off refuses it. Audio is never read.
- **A clearer recording bar (redesign C4, part).** While recording, the top of the live view is one red bar: a pulsing dot, "Recording", the timer, the level meter, **Stop** on the right, and a line under it that says everyone who can be heard has been told. Red is used only for recording. Not done: a Pause button for a manual recording (it needs a new recorder command); listening mode already has pause.
- **A way to measure "too many tracks".** `cargo run -p meetesh-core --example track_stats -- <meetesh.db>` reads your database (read-only) and prints tracks per meeting, the share of single-meeting tracks and, with `--sample N`, stretches to mark by hand. Targets and how to use it are in docs/bench/tracks/README.md. No filing rule is changed yet: measure first.
- **A fresh Apple silicon build every morning.** The release workflow now also runs every night at 23:00 UTC (4:30 in the morning in India), builds the Apple silicon installer from the newest `main` and keeps it as the `installers-macos-cross` artifact of that run (Actions > Release). It never makes or changes a release. The installer is not signed, as before.
- **README: a GIF of Home and the Tracks page**, recorded from the interface running against the sample-data backend (not a real call).
- **Voice agent spike: Chatterbox measured on CPU.** Not usable live on a CPU (4 to 7 times slower than real time, about 6.9 GB of memory). Notes in docs/bench/voice/README.md. No product code.
- **Home shows where things stand.** Tracks you marked Now, Next or Later appear on Home in three lanes, each with its blocker, next step and what changed at the last meeting; click one to open it. Open actions are listed Now first. Nothing is added to the lanes by the app: only tracks you marked appear.

- **A finished meeting shows the tracks it touched.** Above the notes, with the stretch of the meeting (such as 0:00–10:00), the track's first status line, a link to the track's page and "Not this track" (undo it from the Tracks page). Hidden when Tracks is off or the meeting touched none.

- **Home page.** When nothing is open, the main area now shows Home: where you left off (the latest meeting, with a button to open it), your open actions grouped by track with tick boxes (and the "looks done" hint when a later meeting seems to close one), and recent meetings with the tracks each touched. The actions and chips need Settings > Features > Tracks; without it Home shows the resume card and recent meetings only. "Continue recording" from Home and the Now/Next/Later status lines come later.
- **Import an audio file.** Sidebar > "or import an audio file" (or drop a file on the window) turns a voice memo or call recording (WAV, MP3, M4A/AAC, FLAC, Ogg, up to 8 hours) into a meeting and transcribes it with the usual speech model. The file is read on this computer and never uploaded; a file that is not audio gives a plain error and leaves nothing behind. Tried only against the mock UI so far, see TESTING.md.
- **Hints know your tracks.** When the live conversation is clearly about a track of work (its name, summary, status, open actions or recent excerpts share at least two distinctive words with what was just said), the hint is also given that track's status lines, open actions and latest excerpts, and the source chips name the meetings they came from. If two tracks fit about equally, or only one word matches, nothing from tracks is used. Follows Settings > Features > Tracks and "Hints remember earlier meetings". Measured only on a small synthetic set (9 of 9 right, 0 wrong, 4 of 4 correctly silent; written by the same author as the rules, so optimistic); not tried with a real model yet.

## 0.1.3 (2026-12-04)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.3)

- **Settings are grouped and searchable.** Five groups (Models & notes, Features, Privacy & data, Other apps, About) as tabs, plus a search box that looks across all of them. The online model list now loads by itself once a key is saved (a small ↻ refreshes it); the "List models" button is gone.
- **Continue recording.** A finished meeting has a "Continue recording" button (and the menu bar icon has "Continue last meeting…"): what is said now is added to the same meeting after the transcript so far, and the notes are written again. The consent notice is shown again.
- **Tracks of work.** After a meeting's notes are written, Meetesh looks (in the background, at low priority) for threads of work that come back across meetings, such as a contract, a launch or a hire, and files the matching stretches of each meeting under a track. Fully automatic and local: a track needs a topic that recurs, or a long stretch with action items; small talk never makes one. Sidebar > **Tracks of work** shows each track's running summary, its open actions (with a hint when a later meeting seems to close one) and the history of excerpts. Rename, merge, split, "Not this track", remove, and **Undo** for any of them. A meeting can belong to several tracks, or none. Turn off in Settings > Features. If online notes are on, track summaries are written by that provider, so the track text goes to it like the notes do.
- **Status on demand (first part).** Action items on a track now show who they are for, who asked and when they are due, when the words say so ("Priya to review the redline by Friday"; nothing is guessed when they do not). Each track has a five-line status (Done, In progress, Blocked on, Next step, Changed) written from its action items and excerpts, and a priority you set yourself (Now, Next, Later). Priorities are never changed by the app. Found by plain rules, measured only on hand-written phrasings so far (docs/bench/tracks).
- **A new sidebar (first step of a redesign).** Search comes first (Ctrl/Cmd+K), then the record button (it becomes a red "Recording now" button that takes you to the meeting while recording), a Meetings / Tracks switch (Tracks shows how many actions are open), the tracks you marked Now or Next, the recent meetings, and "Your audio stays on this computer". A small line shows when listening for meetings is on or paused; turning it on is still done in the bar at the top, with its consent step.
- **Claude and other apps can read your tracks.** The MCP server (Settings > Other apps) has three new tools, `list_tracks`, `get_track` and `open_actions`, and `search_meetings` can be limited to a track. Ask an AI app that is also connected to Teams, Outlook or Confluence "what is the status of Acme?" or "what is still open?" and it can combine them. Still read-only and off until you turn it on; the other app reads Meetesh only when you ask it something. See [docs/MCP.md](docs/MCP.md).
- **Audio files can be decoded for import (groundwork, not in the app yet).** The core can now read WAV, MP3, M4A/AAC, FLAC and Ogg files into the same 16 kHz segments a recording leaves, so a voice memo or a recorder's file can later become a meeting with notes. Nothing in the window uses it yet (next step: an Import menu item and drag and drop). See docs/design/phone-companion.md.
- **People is on by default.** It stays inert until you install the voice fingerprint model and name a speaker; turn it off or delete everything in Settings > People.
- **Fixed: Meetesh stopped responding as soon as you started a recording** (seen on Windows and an Intel Mac with 0.1.2; it affected every system). The new menu bar icon asked for a lock the recording start was already holding, so the app waited on itself forever. Please skip 0.1.2.
- **Fixed: a downloaded speaker model (or voice fingerprint model) showed "starting to load..." forever.** These models are not kept in memory; they load for a few seconds when a meeting is processed. The row now says so.
- Also in this version, already inside the 0.1.2 installers but not described in their notes:
  - **Connect other apps (MCP).** Settings > Other apps: let an AI app on this computer (Claude Desktop, Cursor, anything that speaks MCP) read your meetings. Read-only, off until you agree, and checked on every request so turning it off is immediate. Tools: `list_meetings`, `search_meetings`, `get_meeting`, `get_live_meeting` (the meeting being recorded, including one listening mode started, with its latest lines). It cannot start or stop recording or change anything, because that would let another program record people without the consent step. It runs as `Meetesh --mcp` (no extra download); the settings page shows the exact line to paste into the other app.
  - **Menu bar / notification area icon.** A Meetesh icon (macOS menu bar, Windows notification area, Linux tray) with: status, **New recording…** (opens the window on the usual consent step, which is never skipped), **Stop recording**, **Pause listening for 30 minutes** / **Resume listening** / **Stop listening**, **Open Meetesh**, **Settings…** and **Quit**. When listening starts a meeting, the bar now has a clear **Watch live captions and points** button (and the icon has **Watch live captions**) that opens the live view; it is shown whichever meeting is open. Closing the window while a meeting is being recorded now hides it instead of ending the app and the recording; use the icon to bring it back or **Quit**.
  - **People: remembered voices** (Settings > People, off until you agree). Name a speaker, choose "Remember this voice", and later meetings suggest "Speaker 2 sounds like Priya" with Yes / No; nothing is named without your click. A small 25 MB model (WeSpeaker ResNet34, Apache-2.0) turns each voice into a fingerprint on this computer; fingerprints are kept because the audio is deleted. One person or everything can be deleted at any time. Not on Intel Macs (same runtime as speaker labels). Measured on synthetic voices only.

## 0.1.2 (2026-12-03)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.2)

- The README now says plainly that Meetesh needs no administrator rights, and lists the cases where the operating system asks for a password anyway, with a way around each.
- macOS 14.4 and newer: the other participants are now heard through a Core Audio tap, which asks for "System Audio Recording Only" (its own permission, in its own list) instead of "Screen & System Audio Recording", which is often locked on work Macs. Older macOS, or a tap that cannot start, keeps the previous way.
- Hints: in the narrow live-assist column the hint text could shrink to a sliver, one word per line, beside the "during a pause" chip, the timing and the close button (seen in the Mac app). The text now takes the whole width of the card and those three sit on a row beneath it.
- New recordings: after the system refuses to let Meetesh hear the other participants, the "Also record the other participants" box starts unticked (with the reason and "tick to ask again") instead of asking macOS at every recording. Listening and recording share this memory for the session.
- Listening: when the system does not allow hearing the other participants, listening carries on with the microphone alone, says so in the bar, and does not ask again until you switch listening off and on (pausing, resuming and meetings used to make macOS ask every time).
- Quitting: the app now lets go of its models before it exits. On a Mac with the GPU model loaded, the exit could abort and macOS showed "Meetesh quit unexpectedly" every time (the cause is a likely one, not yet confirmed from a crash report).
- Speaker labels: when the speaker model is not downloaded, the transcript now says that different people are not told apart and why, with a link to Settings (it used to skip this silently, and the default audio rule then deleted the recording, so that meeting could never be labelled).
- macOS: the installed app now carries the microphone entitlement. Without it the system refuses the microphone before showing any prompt, so Meetesh never appeared under System Settings > Privacy & Security > Microphone and always showed as blocked (the app run from source was unaffected).
- A microphone that a profile on the computer restricts (a work or school Mac) is now shown as **Restricted by a profile**, with who to ask, instead of "Blocked" with a dead-end settings link.
- Meetesh no longer starts recording (or listening) into a blocked or restricted microphone, which only ever captured silence; it says why instead.
- Audio is never deleted when nothing was transcribed from it (a blocked microphone, a failed model): it stays so it can be transcribed again.
- Speakers can be named per meeting: click "Speaker 2" in the transcript and type "Priya". The name is used for that meeting only.
- Speaker labels: after a meeting is transcribed, the transcript says Speaker 1, Speaker 2 instead of Others (optional 384 MB download; not on Intel Macs). It runs on this device before the audio is deleted, and the notes, copied text and Markdown export carry the names.

## 0.1.1 (2026-12-02)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.1)

- Meetesh can listen for meetings by itself instead of you pressing Record each time (off until you turn it on, with a confirmation): it starts when people start talking, includes the seconds before, stops after five quiet minutes, and throws away "meetings" with almost no speech. Pause, resume and turn off from the bar at the top. Windows and macOS.
- Audio is not kept by default: it is deleted once the transcript is ready (Settings > Audio: or keep it 7 days, 30 days or for good). Meetings recorded before the update keep their audio.
- Settings > Features and Settings > Permissions list the new listening switch.
- The README explains how to open the unsigned macOS app without administrator rights.
- Models can be downloaded when Hugging Face is blocked: a different download address, a proxy, the system's certificates, a connection test with plain-language reasons, and downloading the files by hand with a checksum check.

## 0.1.0 (2026-12-02, first release)

[Download](https://github.com/nareshipme/Meetesh/releases/tag/v0.1.0)

- Record a meeting with live transcription and a full pass afterwards; crash-safe audio.
- Your microphone and the other participants (what the computer plays) as two tracks, You and Others, on Windows and macOS.
- Speech models: Whisper Tiny, Base and Small, and NVIDIA Parakeet (European languages), chosen per job.
- Live hints from an on-device language model, by request or by themselves, remembering earlier meetings; a live list of what is being discussed.
- Meeting notes and titles written in the background; optionally by an online model (OpenRouter, Sarvam, any OpenAI-compatible address) with your own key, kept in the system keychain.
- Search across meetings, Markdown export, readable default titles.
- Settings: Features (a switch per feature), Permissions (what each needs, required or optional), Models, About.
- A first-run setup card; app icon and logo.
- Installers for macOS (Apple silicon and Intel), Windows and Linux. The Parakeet speech engine is left out on Intel Macs (no ONNX Runtime library exists for them). **Not code-signed**: see docs/INSTALL.md for the one-time steps.
