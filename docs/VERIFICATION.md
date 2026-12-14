# What has been verified by hand

Automated tests and CI say the code compiles and its logic works. This page tracks what a person has actually **tried on real hardware**, because that is what the tests cannot show. The steps for each row are in [TESTING.md](../TESTING.md).

How to read it:
- **Verified** = a person did it on the named OS/hardware and it worked. Add the date and who.
- **Failed** = tried and it did not work; link the issue.
- **Not yet** = only automated checks exist.

Rule: when someone reports a manual result, update this table in the same change (see the definition of done in [CONTRIBUTING.md](../CONTRIBUTING.md)). Never mark a row verified from CI alone.

| Area | What to check | Automated evidence | Manual status |
|---|---|---|---|
| App opens | `npm run tauri dev` starts and shows the UI | CI builds on Linux, macOS, Windows | **Verified** on macOS and Windows (maintainer) |
| Live assist hint quality | Hints are short, relevant, useful | Real Gemma 4 E2B test on scripted dialogue | **Verified** "good enough" on macOS/Windows (maintainer, first version) |
| Microphone recording, crash recovery, export | TESTING.md: Recording, Stopping, Crash recovery | e2e test with synthetic audio | Not yet (beyond the app opening) |
| Live transcription | Text appears a few seconds after speech | Fake and real-Whisper tests on synthetic speech | Not yet |
| Quiet and distant voices ([#4](https://github.com/nareshipme/Meetesh/issues/4)) | "Quiet and distant voices" in TESTING.md | WER bench on synthetic speech | Not yet |
| Model download, pause, resume, retry | TESTING.md: Model downloads | Local test server | Not yet |
| Model loading at startup, loading bar | TESTING.md: Model loading | Unit tests | Not yet |
| GPU on Mac ([#3](https://github.com/nareshipme/Meetesh/issues/3)) | `gpu_probe` output, row says GPU | Metal build compiles in CI | **Failed** on at least one Mac (Decode Error -3); waiting for `gpu_probe` output |
| GPU on Windows/Linux (Vulkan) | Row says GPU, hints faster | Software Vulkan device on Linux | Not yet |
| Hints do not slow live text | "Live assist" last items in TESTING.md | Measured with both real models on a 4-core CPU | Not yet |
| One-click recording | Ctrl/Cmd+N then Enter | Mock-backend UI checks | Not yet |
| **System audio, Windows** | TESTING.md: System audio | Compiles in CI; synthetic two-track tests | Not yet |
| **System audio, macOS** (permission prompt, ScreenCaptureKit) | TESTING.md: System audio | Compiles in CI | Not yet |
| **System audio, macOS, Core Audio tap** (macOS 14.4+, "System Audio Recording Only", for Macs where the screen recording permission is locked by a profile or needs an administrator) | TESTING.md: System audio (macOS tap) | Compiles in CI; the buffer conversion is unit-tested; written from Apple's API without a Mac to run it on | **Verified** on an Apple silicon Mac (maintainer, 2026-12-03): the microphone and a playing video are both recorded after enabling "System Audio Recording Only". Not yet checked: a standard (non-admin) account without a profile, macOS 14.4 to 15 versus later |
| Silence gap keeps real time (loopback) | Play nothing for 30 s, then speech: timestamp near 0:30 | `GapFiller` unit tests | Not yet |
| You / Others labels | Transcript shows both sides | Unit and UI mock tests | Not yet |
| **Meeting notes** | TESTING.md: Meeting notes | Real Gemma on scripted dialogue (29 s short call, 222 s for 26 min on 4-core CPU) | Not yet |
| **Auto titles** | TESTING.md: Automatic titles | Real Gemma title in 6.4 s | Not yet |
| **Auto hints** (questions, pauses) | TESTING.md: Automatic hints | Detector unit tests; mock UI | Not yet. Thresholds are untuned guesses |
| **Search** | TESTING.md: Search and export | 500 meetings / 200,000 lines: index 0.3 s, search 80 ms | Not yet |
| **Markdown export** | Copy / Export Markdown | Unit tests | Not yet |
| **Live screen / review page / Settings dialog** (the redesign) | TESTING.md: "Where things are" | Mock-backend UI checks (tabs, menu, dialog, narrow width) | Not yet |
| **Model choice per job** (speech, hints, notes) | TESTING.md: Choosing models | Selection rules unit-tested; real downloads and runs of the added models in a Linux sandbox | Not yet |
| Transcript follows the newest line | TESTING.md: Live transcription | Mock-backend checks | Not yet (the maintainer reported it not following in the real app; the fix is a hardening and could not be reproduced here) |
| "CPU (no GPU support in this build)" label on a normal Windows build | TESTING.md: GPU | Mock | Not yet; the maintainer saw plain "CPU" on a Windows machine with a GPU, which this label now explains |
| Readable default titles | New meeting is "Meeting on Sun 22 Nov, 3:45 PM" | Unit tests including the upgrade | Not yet |
| **Notes in the background**: line of jobs, paused (not cancelled) for hints and for a recording on a CPU | TESTING.md: Meeting notes | Unit tests of the rules; a real Gemma 3 1B run (hint 4 s into notes took 6.0 s, same as idle; notes finished) | Not yet |
| **Hints that remember earlier meetings** | TESTING.md: Hints that remember earlier meetings | Unit tests (keywords, related search, prompt); one scripted real-model case (generic hint became "revisit the $40,000 limit from the budget review") | Not yet |
| **Live points ("Now discussing")** | TESTING.md: Live points | Unit tests (parse, prompt, scheduler, gate); one scripted real-model case (16 to 20 s per update on a CPU) | Not yet. CPU cost on a slow machine is the open question |
| **Parakeet speech engine** (download of a 3-file model, loading, live and re-transcribe) | TESTING.md: Choosing models | Real model on a Linux CPU: edge cases (empty, silence, 0.25 s, 26 s chunks), accuracy bench and speed; downloader tests for folder models; CI links ONNX Runtime on Linux, macOS and Windows | Not yet. Not verified on Windows/macOS with the real model, with real voices, or with an accent |
| **Online meeting notes** (OpenRouter, Sarvam, custom address; key in keychain) | TESTING.md: Online meeting notes | Core client against a local mock server (format, both key styles, retries, errors, cancel, model list); mock-backend UI checks | Not yet. Not tried against any real provider, nor with the real macOS or Windows keychain |
| **Tiny hint model** (Qwen2.5 0.5B) | TESTING.md: Choosing models | Scripted comparison of five sub-1 GB models (docs/DEVELOPING.md, "Tiny models for hints"); download checksum | Not yet. Needs a real call: is a plainer, faster hint better or worse for you than Gemma 3 1B? |
| **Permissions screen**: states, Allow, Open system settings, internet and other-participants switches | TESTING.md: Permissions | Core rules unit-tested; mock-backend UI checks; Linux build; macOS code compiled in CI | Not yet. The macOS microphone and Screen & System Audio Recording checks and the Windows registry check have not run on a real machine |
| **Listening for meetings by itself** (starts on speech, stops on silence, pre-roll, pause, skipped counter), Windows and macOS | TESTING.md: Listening for meetings by itself | 11 core rule tests (start, end, pre-roll, too short, too long, pause); shell compiles on Linux and in CI for macOS/Windows; mock-backend UI checks (11) | Not yet. Thresholds (4 s to start, 5 min to stop, 20 s minimum) are untuned guesses |
| **Audio not kept by default** (deleted when the transcript is complete; keep 7/30 days or forever) | TESTING.md: Audio is not kept | 8 core tests (default, crash, older meetings, days sweep); mock-backend UI checks | Not yet |
| **People: remembered voices** (WeSpeaker ResNet34 fingerprints, suggest-and-confirm) | TESTING.md: Speaker labels (People items) | 80 synthetic clips, 10 voices: EER about 1.1 %, 30 of 30 remembered voices matched, strangers never named from threshold 0.50 up (shipped 0.60 with a margin); real model through the app's code; database and matching unit-tested; mock-backend UI checks (settings, consent, suggestions, remember, forget) | Not yet. Synthetic voices only; real voices, phone/Bluetooth audio and similar voices are unknown |
| **Speaker labels** (Speaker 1, 2, ...; Sortformer v3 on ONNX Runtime) | TESTING.md: Speaker labels | Scripted meetings with neural voices, 2 to 4 speakers, overlap and noise: right speaker for 91 to 95 % of speech, 1 hour in 68 s ([docs/bench/diarization](bench/diarization/README.md)); real model through the app's code on a 3-voice meeting (10 of 10 lines); rules, database and export unit-tested; mock-backend UI checks | Not yet. Text-to-speech voices are far cleaner than people in a room, so the real accuracy is unknown. Naming a speaker (click the name): unit-tested (database, per meeting, cleared on re-labelling) and checked in the mock-backend UI (10 checks) |
| **Features list** (switches that stop each feature where it is used) | TESTING.md: Features | Rules unit-tested; mock-backend UI checks (21) | Not yet |
| **Installers** (macOS Apple silicon and Intel, Windows, Linux) | Install each and run it: README "Install" | CI builds all four from the v0.1.0 tag (Apple silicon is cross-built on an Intel runner, ad-hoc signed; Intel Mac builds without Parakeet); sizes and file types checked | **Not yet run on any real machine.** The Apple silicon app has never been started; the Intel build was proven to compile on a real Intel Mac runner |
| **Downloads on a blocked network** (mirror address, proxy, system certificates, connection test, download by hand) | TESTING.md: Downloads on a blocked network | Unit tests with a local server (mirror, checksum still enforced, connection check, file check, wording of failures); mock-backend UI checks | Not yet. Not tried on a real blocked or TLS-inspecting network; the maintainer reported Hugging Face unreachable |
| Packaged macOS build (macOS 13+, Info.plist microphone text) | Build a bundle and run it | Config only | Not yet |

## Log

Newest first. One line per report: date, who, what, result.

- 2026-12-06: Claude (night shift): Home Now/Next/Later lanes checked in the mock UI (lanes by priority, empty "Blocked on" hidden, opens the track, no page errors). Real app not tried.

- 2026-12-06: Claude (night shift): the "tracks this meeting touched" panel checked in the mock UI (shown, names the track, "Not this track" removes it, no page errors). Real app not tried.

- 2026-12-06: Claude (night shift): Home page checked in the mock UI with Playwright (resume card, 3 actions, tick removes one, track chips, opens a meeting, no page errors). Real app not tried.
- 2026-12-06: Claude (night shift): decoding one hour of 44.1 kHz stereo WAV took 2.05 s (release build, cloud container); other formats, the speech-model half of PC-1 and headset quality are not measured (docs/bench/phone/README.md).
- 2026-12-06: Claude (night shift): audio import dialog, error for a non-audio path and the progress/listing flow checked in the mock UI with Playwright. The shell command, real decoding of m4a/mp3/flac/ogg and drag-and-drop are not tried in the real app.
- 2026-12-06: Claude (night shift): hints from tracks: 9/9 right, 0 wrong, 4/4 silent on a synthetic set by the same author as the rules. Not tried with a real hint model or real tracks.

- 2026-12-02: maintainer: models could not be downloaded (Hugging Face blocked on their network). Added a download address (mirror), a proxy, system certificates, a connection test and a download-by-hand path with checksum check. Not yet tried on that network.

- 2026-12-02: v0.1.0 tagged by the maintainer; installers built for macOS (Apple silicon, Intel), Windows and Linux and attached to the draft release. Not yet installed or run by anyone.
- 2026-12-01: maintainer on an Intel Mac: `npm run tauri dev` failed (`no prebuilt binaries available for target x86_64-apple-darwin`, from the Parakeet engine's ONNX Runtime). Fixed in #33 (Parakeet is left out on Intel Macs); confirmed to build on an Intel Mac CI runner. Not yet re-run by the maintainer.

- 2026-12-04: maintainer on Windows and an Intel Mac, v0.1.2: Meetesh stopped responding when a recording started (cause: the menu bar icon re-took a lock that starting a recording held; fixed in 0.1.3); a downloaded speaker model showed "starting to load" forever (the row never expected a model that is loaded only when used; fixed). Lesson: the release now has a hand smoke test (start, speak, stop) in TESTING.md.
- 2026-11-22: maintainer on Windows: a machine with a GPU showed "CPU" for live assist (cause: a normal build contains no GPU backend; label added, see PR #19); the transcript did not seem to follow new lines; the interface felt too bulky (redesign); asked for per-job model choice, speaker recognition, hints that use earlier meetings, readable default titles.
- 2026-11-22: five features merged to `main` (#13 to #17). None of them has been run on real hardware yet.

- Settings groups, search and automatic model list: mock UI checked by script with a screenshot. Real OpenRouter listing with a real key: **not yet tried**.
- Continue recording: mock UI flow checked by script (button, consent, recording, stop, again). Real microphone and real audio append: **not yet tried on hardware**.

- Tracks of work: core measured on a synthetic benchmark (docs/bench/tracks); Tracks page checked in the mock-backend UI by script with a screenshot (open, tick action, rename, split, undo, not this track, open meeting). Real meetings, real quality of the filing and summaries: **not yet tried**.

- Status on demand (owner, asker, due date, five-line status, priority): rules unit-tested and measured on 25 hand-written action items (all owners and dates found, none invented; written by the same author as the rules, so optimistic); Tracks page checked in the mock-backend UI with a screenshot. Real meetings: **not yet tried**.

- New sidebar: mock-UI checked by script (10 checks) with a screenshot; keyboard shortcut Ctrl+K, nav, pinned tracks. Real app on Windows/macOS: **not yet looked at**.
- MCP track tools (`list_tracks`, `get_track`, `open_actions`, track-limited search): unit-tested against a real database file (7 MCP tests). Used from a real AI app with real tracks: **not yet tried**.
- Read skill (`meetesh-read`, no MCP): the helper uses the MCP tools on a read-only connection. Tested: reads never change the database file (byte-compared), a newer schema is refused, the switch off refuses it, and a track/word question is answered from a copy (4 tests). Used from a real assistant with a real database: **not yet tried**.

- Audio import, step 1 (decoder in the core): unit-tested with generated WAV files (44.1 kHz stereo, 48 kHz, 8 kHz, 24-bit), an empty file, a text file, a cut-off file, cancel and progress. **MP3, M4A/AAC, FLAC and Ogg decoding has not been tried with real files**: no encoder was available to make test files.
- `recording_e2e` (10 s of stereo through the recorder): failed with 218 dropped chunks on the Windows CI runner because the test pushes audio much faster than real time into a 256-chunk queue. The queue is now sized for the whole run, so the result no longer depends on runner speed. Drop counting is tested separately in `pipeline.rs`. Real recordings on Windows: unchanged by this.
- Recording bar (C4 part): checked in the mock-backend UI with Playwright (bar present, Stop present, no page errors, screenshot reviewed). Not tried in a real recording on a real machine.
- Track count script (`track_stats`): run on a made-up database of 2 meetings and 2 tracks and printed the expected numbers; **not run on real meetings yet**, so there is no baseline.

- README GIF `docs/gifs/home-tracks.gif` (Home, then the Tracks page): recorded with Playwright from the mock-backend UI (sample text) on the branch that has Home and the lanes, with the model-loading banner hidden for the recording. Real use: not applicable, it is an illustration.
- Voice (Chatterbox, CPU, one machine, 3 sentences): real-time factor 4.0-6.9, peak 6.9 GB. Speech quality not listened to; cloning and GPU not tried. Numbers in docs/bench/voice/README.md.
- Scrolling and tab fix: measured in the mock-backend UI with Playwright at 600 px window height (Home and Tracks scroll to the bottom; the tab area keeps one height on all three tabs; no page errors). Not tried on a real machine or with a long real transcript.
- Assist history (hints and discussion points saved with the meeting, Assist tab): core tested against a real database (3 tests: order, no duplicates or empty entries, removed with the meeting; the migration test counts 17). The tab was looked at in the mock-backend UI with made-up entries. **The Tauri shell code that writes the entries (saving at the end of a hint, after each points update) could not be compiled here; CI compiles it. Not tried in a real recording.**
- Your part first (Home and track page): ordering and grouping checked in the mock-backend UI with 3 made-up actions (one yours, one waiting on someone, one other). Whether real recordings give the right owner ("You" only appears when the words or the microphone say so) is **not measured on real meetings**.
- Notes follow speaker names: the check (`notes_with_old_speaker_names`) is unit-tested against a real database, including "Speaker 20" not counting as "Speaker 2" and the notes never being changed. The banner **was not looked at in the mock UI** (the mock meetings have no speaker names in their notes) and not tried with a real meeting.
- Owners from requests ("Priya, can you ..." -> Priya; "Can you ..." from someone else with nobody named -> You): unit-tested with a scripted 5-line transcript including the traps (your own request, put to everyone, put to two people) and added to the owner benchmark (14 of 14 named owners, 0 wrong). **Not measured on real meetings**; in a call with several people on the other side, "Can you ..." with no name could really be for someone else, which this rule cannot know.
- Voice fingerprint model section in Settings > Models: looked at in the mock-backend UI (section and Download button present, no page errors). The real download of the model (25 MB) through this button is the same downloader as the other models; **not tried by hand on a real machine**.
- Voice (Kokoro-82M, ONNX, CPU, one machine, 3 sentences twice): real-time factor 0.24 to 0.31, peak 0.43 to 0.69 GB; output checked by script for length and level only. **Quality not listened to; own-voice cloning is not possible with this model; streaming not built.** Numbers in docs/bench/voice/README.md.
- Live speaker labels (bench, not a feature): scripted meetings of 3 and 4 voices fed in 1 s and 5 s pieces; low-latency label lag 0.3 to 1.7 s, 91.8 to 92.9 % right, about one CPU core used for the whole run. **Not run beside live transcription, not on a real recording, not in real time from a microphone.** Numbers in docs/bench/diarization/README.md.
- Live speaker labels beside live transcription (bench, not a feature): whisper base.en live test alone 1.3 to 1.4 s worst delay; with the speaker model at microphone pace on 2 threads 2.0 to 2.8 s, on 1 thread 2.1 s but the labels cannot keep up (0.8 times real time), flat out 7 to 12 s. 4-core Linux CPU, three runs each, scripted voices. **Not on a real recording, not on a Mac or Windows machine, no language model running at the same time.**
- Export with assist history: unit-tested in core (section present with times, hints and points; absent when nothing saved) and the MCP tests still pass. **The Tauri shell call (`markdown_of`) could not be compiled here; CI compiles it. Not tried with a real recording.**
- Track Remove / Split: in the mock-backend UI with native dialogs dismissed (as in the app) Remove from the list asked in the page and the track went (2 to 1), no page errors. Core test that a removed track stays removed. **Not tried in the real app window; the reason it failed (no native confirm/prompt there) is inferred from the code and from Delete meeting already working with an in-page bar.**
- Action items edit/remove: core tested against a real database (empty text refused, edit and removal survive filing the meeting again, no duplicate of the old wording, removed item not counted, undo restores). Looked at in the mock-backend UI (edit with Enter, Remove, Undo; no page errors). **The Tauri commands (`track_edit_action`, `track_delete_action`) could not be compiled here; CI compiles them. Not tried in the real app.**
- Select several tracks / action items: core tested against a real database (priority, merge, remove, done, remove actions; a bad value changes nothing; merging into itself refused). Looked at in the mock-backend UI with Playwright (select all, set priority, merge 2 to 1, undo, remove 2 with confirmation, undo, select actions and mark done; no page errors). **The five Tauri commands could not be compiled here; CI compiles them. Not tried in the real app.**
- Select several meetings and delete: core tested (all or none). Looked at in the mock-backend UI (tick two, confirm, both gone, no page errors). **The shell command `delete_meetings` (refuses the meeting being recorded) could not be compiled here; CI compiles it. Not tried with real audio folders in the real app: the removal of audio folders reuses the single delete's code path.**
- Meeting stars, categories, labels, grouping by date: core tested against a real database (clean text, duplicates, alphabetical labels, all-or-none bulk, labels go with the meeting; export header). Looked at in the mock-backend UI with Playwright (date headings and fold, group by category, starred filter, star/category/label on a meeting and removing a label, bulk category and label, label filter; no page errors; screenshot reviewed). **The nine Tauri commands could not be compiled here; CI compiles them. Date sections use the computer's local midnight and week start of Monday; checked only against the current date in the mock, not around a change of week or time zone.**
