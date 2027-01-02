# Manual testing

Run these on a real machine with a microphone. Automated tests cover the core logic; these cover what they
cannot: real audio hardware, OS permissions, and the UI.

## 1. Prerequisites
- Rust (`rustup`) and Node 20+
- A C/C++ toolchain, `cmake`, and clang/libclang (Whisper is compiled from source on the first build)
- Tauri system dependencies for your OS: https://tauri.app/start/prerequisites/
  - Ubuntu: `build-essential cmake clang libclang-dev libasound2-dev libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev`
  - macOS: Xcode command line tools, `brew install cmake`
  - Windows: Visual Studio Build Tools (C++), CMake, LLVM

```bash
npm install
npm run tauri dev
```
The first build takes several minutes. Later runs are fast.

## 2. Automated tests first
```bash
cargo test --workspace
```
Optional, with a real model (downloaded by the app, or from the manifest URL):
```bash
MEETESH_TEST_MODEL=/path/to/ggml-tiny.en.bin \
  cargo test -p meetesh-core --features whisper --test whisper_fixture --test whisper_live -- --nocapture
```

## 3. Checklist

**Where things are** (the layout changed; older steps below use these names)
- **Settings** (gear at the top of the sidebar, or Ctrl/Cmd+,): model downloads and choices for the three jobs (speech, hints, notes), automatic hints, log folder. The sidebar footer is one line of status ("Models ready", "Loading models…", "Download a speech model to start") and also opens Settings.
- **⋯ menu** next to the meeting title: Copy as Markdown, Export Markdown file, Copy transcript, Export audio (WAV), Transcribe / Re-transcribe, Delete meeting…
- **While recording**: the live screen. Transcript on the left; on the right "Live assist" with the **✦ Hint** button, the automatic-hints menu, the hint itself, and the meeting goals (folded).
- **After recording**: tabs **Notes | Transcript | Goals**. It opens on Notes when there are notes (and switches to Notes by itself when they start being written, unless you chose a tab).
- [ ] Look through each of the above once: nothing is missing that you used before, and nothing needed more than two clicks.
- [ ] Narrow the window to about 360 px: the live screen stacks the assist area under the transcript and nothing scrolls sideways.
- [ ] While recording, make the window about 800 by 600, then as small as it goes: at least three lines of transcript can be read, and Stop is on screen wherever you scroll.

**Meetings**
- [ ] App opens with "No meetings yet." Click **Notes only** (under New recording): an empty meeting appears in the list and is selected, with no consent notice.
- [ ] Edit the title and click elsewhere: the list updates. Restart the app: the title persisted.
- [ ] **Delete** asks for confirmation and removes the meeting.

**Speech model** (Settings > Models)
- [ ] Shows "Whisper Base (English)" with **Download** and the size (about 148 MB).
- [ ] Click Download: the progress bar moves. Click **Pause** part-way, then **Resume**: it continues (check that it does not restart from 0). More cases are under "Model downloads" below.
- [ ] When finished it says "ready" (with CPU). The file is in the app data folder under `models/`.
- [ ] Turn off your network now. Everything below must still work offline.

**Recording**
- [ ] Click **● New recording** (or press Ctrl/Cmd+N): a meeting is created and the consent notice is already open, with the "Everyone knows, start recording" button focused. Press Enter (or click it): recording starts. That is one click plus Enter, or two clicks.
- [ ] While recording, press Ctrl/Cmd+N or click New recording again: you are taken to the running recording with a message, and no second one starts.
- [ ] Click New recording, then **Cancel** or press Escape: the empty meeting disappears. If you renamed it first, it is kept.
- [ ] Choose a different microphone in the confirm step, quit and reopen the app: it is remembered (and falls back to the default if that device is no longer connected).
- [ ] On a notes-only meeting, **● Record** still works and shows the consent notice.
- [ ] The OS may ask for microphone permission. Allow it.
- [ ] The timer counts up and the level meter moves when you talk and falls when you are quiet.
- [ ] While recording, open another meeting and come back, and close the window and reopen it from the menu bar icon: the timer goes on from when the recording began, not from 0:00. The same for a recording that listening started by itself. **Continue recording** counts on from the earlier length.
- [ ] The microphone dropdown lists your devices. Choosing a non-default one records from it.
- [ ] **Microphone changes, "Default microphone":** start recording, then connect Bluetooth headphones and make them the system's input: within a few seconds a message names them, and what you say appears in the transcript. Disconnect them: a message names the built-in microphone and the transcript carries on, with times that match the timer.
- [ ] **Microphone changes, picked by name:** pick the headphones in the list, record, and disconnect them: the same, on the default microphone. Changing only the system's input does not move a recording from a microphone you picked.
- [ ] Stop the recording: the OS microphone indicator goes off (also with a microphone picked by name).
- [ ] No microphone at all (a desktop with one USB microphone, unplugged while recording): a message says nothing is recorded; plug it in again and the recording carries on.
- [ ] Disk full while recording (fill a small disk or a quota; only if you can do it safely): within seconds a message says the sound is not being saved because the disk is full. Free some space: a message says it is saved again, and after Stop the recording plays with silence in between and everything after at its right time. The live lines from that time are in the transcript too, also after a restart. Press Stop while the disk is full: a message says the meeting is finished when there is room, and it is.
- [ ] Import two audio files one right after the other: both get a transcript, the second after the first.
- [ ] The sidebar shows a red dot next to the recording meeting. **Delete** is disabled while recording.

**Live transcription** (model installed, while recording)
- [ ] The Transcript heading on the live screen shows "● Live".
- [ ] Say a sentence, then pause for about a second: its text appears within a few seconds with a timestamp.
- [ ] Speak several sentences with pauses: segments appear in order with increasing timestamps.
- [ ] Talk continuously for 10+ seconds without pausing: text still appears (it is cut about every 6 seconds).
- [ ] Stay silent for 10 seconds: nothing is invented (no "thank you", no repeated phrases).
- [ ] Talk long enough for the transcript to fill its box: the view follows the newest line by itself. Scroll up to read earlier text: it stops following and a **↓ Latest** button appears; click it to follow again. Ask for a hint while it is following: the view stays on the newest line.

**Model downloads** (Settings > Models)
- [ ] Settings lists three jobs (speech, hints, notes), each with a menu of models and their sizes. Choose Gemma 4 E2B for hints if it is not installed, then start its download (3.1 GB). The bar and "Downloading N% · x GB of y GB" move.
- [ ] Click **Pause**: it stops at once and says "Paused at N%". Click **Resume**: it continues from that point and does not start over.
- [ ] Quit the app while paused or mid-download and reopen it: the row shows "Paused at N%" with Resume and Discard.
- [ ] At 100% it shows "Verifying the download…" for a few seconds at most (not minutes), then the model starts loading by itself.
- [ ] Turn off the network mid-download: the row shows "Download failed at N%" with **Retry**. Turn the network on and Retry: it continues from where it stopped.
- [ ] **Discard** removes the partial download.

**Model loading** (automatic at start)
- [ ] Quit and reopen the app with both models installed. A bar at the top shows "Loading Gemma 4 E2B · N%" (a real percentage), then "Warming up", and disappears. The sidebar rows go from "Loading into memory N%" to "ready · GPU" (or "ready · CPU").
- [ ] While it is loading you can already create meetings and record. The **✦ Hint** button is greyed out with a tooltip until the model is ready.
- [ ] Right after a download finishes, the model loads without any click.
- [ ] Note how long loading and warm-up take, and which backend the row reports: "GPU", "CPU", or "CPU (GPU failed)". The last means the GPU path failed at startup; please send the log line "GPU failed while warming up ... (reason)".

**GPU** (needs the live-assist model downloaded)
- [ ] Note what the live-assist row says: "GPU", "CPU", or "CPU (GPU failed)". If it says "GPU failed", Settings shows the log folder: open `Meetesh.log` there and look for lines starting with `llama.cpp` (warnings and errors). Send them along.
- [ ] Run the GPU probe and send the whole output: `cargo run -p meetesh-core --example gpu_probe --features metal` (macOS), or `--features vulkan` (Windows/Linux, needs the Vulkan SDK).
- [ ] Windows/Linux, a normal build (`npm run tauri dev`): the live-assist row says "CPU (no GPU support in this build)" with the command to build with a GPU. That is expected; it is not a failure.
- [ ] Windows/Linux with a GPU: run the app with `npm run tauri:gpu` (on Windows from an x64 Native Tools Command Prompt for VS, after `set CMAKE_GENERATOR=Ninja`; see the README) and check the row says "GPU" and hints are faster than on the CPU. Report the time shown on a hint.

**Live assist** (needs the live-assist model)
- [ ] While recording (or on any meeting that has a transcript), click **✦ Hint** or press Ctrl/Cmd+Shift+H. The first hint is as quick as the later ones, because the model is already loaded. Text streams into a blue panel above the transcript.
- [ ] The hint is short (one or two sentences), relevant to what was just said, and shows how long it took and "GPU" or "CPU". Dismiss it with ×.
- [ ] If the GPU fails, the hint should still appear, labelled "CPU (fallback)". If you see an error such as "llama decode failed", please send the details (see docs/TROUBLESHOOTING.md).
- [ ] **Stop** while it is writing cancels it cleanly. Asking again right away works.
- [ ] Open "Meeting goals" in the live assist column (or the Goals tab after recording), type a goal, click elsewhere, and ask for a hint: it should take the goal into account. Restart the app and check the goal was saved.
- [ ] Ask for a hint repeatedly while you keep talking (live transcription running). The live text must keep up with your speech: it should stay a few seconds behind at most while hints are being generated. A hint may take a little longer to appear while you talk; that is expected, because it lets transcription go first. If live text still lags or the log says chunks were dropped, report it with your Mac model and whether the row says GPU or CPU.
- [ ] Please report the time shown on a hint, your chip, macOS version, and memory use in Activity Monitor.

**Search and export**
- [ ] Press Ctrl/Cmd+K: the search box is focused. Type a word you know is in an old transcript: results appear as you type, with the word in bold, the timestamp for transcript lines, and "Notes" for matches in the notes. Click a result: the meeting opens and the search stays so you can go back.
- [ ] A word that is in a meeting's title ranks that meeting first. Several words: every word must be there (any order). A half-typed word ("quart") still matches.
- [ ] Accents and capitals do not matter ("cafe" finds "Café"). Typing quotes, brackets, `AND`, `*` never errors.
- [ ] While recording with live text, search for a word just said: it is found within a few seconds, and after **Re-transcribe** the old wording no longer matches.
- [ ] Delete a meeting: it disappears from search results. Escape clears the search.
- [ ] Upgrading from an older version: meetings recorded before this version are searchable (the first start after the upgrade builds the index in well under a second for 200,000 lines; tell me if it is slow for you).
- [ ] **Copy Markdown** then paste into any editor: title, date, goals, notes and transcript read well. **Export Markdown** shows a path; open the file. With system audio the transcript lines say You / Others.
- [ ] A notes-only meeting (no audio) exports and copies fine.

**Live points** (needs the live-assist model)
- [ ] While recording, the "Now discussing" box in the live assist column is empty for about a minute ("The list appears after about a minute of conversation"), then shows a one-line topic and up to six points. Keep talking about something else: the topic line changes and decisions appear as "Decided: …", open questions as "Open: …".
- [ ] Nothing is made up: every point is something that was said. Note any that were wrong, and whether old points that no longer matter hang around.
- [ ] While an update is being written the box says "Updating…". Live text keeps up (it should stay a few seconds behind speech at most). If live text lags on your machine, switch live points off (the box, or Settings) and tell us the CPU and whether the live-assist row says GPU or CPU.
- [ ] Ask for a **✦ Hint** while an update is running: the hint is not slower than usual.
- [ ] Switch it off: no more updates (nothing in the log says `live points for meeting`). On again: updates resume. Restart the app: the choice is remembered.
- [ ] Stop the recording: the box goes away with the live screen; the list is not saved with the meeting (the notes are written from the transcript).

**Hints that remember earlier meetings**
- [ ] Have two meetings where the same topic comes up: for example record one where you decide something ("the vendor contract is capped at 40 thousand"), let its notes finish, then in a new recording (or in a second meeting after saying it again) talk about the vendor contract and ask for a **✦ Hint**. The hint can mention the earlier decision and the meeting it came from.
- [ ] Under the hint, a line "The model also saw notes from:" shows the earlier meeting(s) as chips; clicking one opens that meeting.
- [ ] A topic never discussed before gives a normal hint with no chips. Small talk ("thanks, see you") never pulls in old meetings.
- [ ] The meeting you are in is never offered as its own memory. A meeting you deleted is not offered.
- [ ] Note the time a hint takes with and without earlier-meeting notes (it is longer with them, about 4 s on a CPU in our test), and any hint where the earlier meeting was irrelevant or wrongly cited.

**Automatic hints** (needs the live-assist model; for questions also system audio, see above)
- [ ] The menu "Auto hints" in the live assist column (also in Settings > Hints) is off by default. Choose "on questions", restart the app: the choice is remembered.
- [ ] Record a call with the other participants captured. When someone asks you a question (say it from a video or a colleague), about 2 s after they finish, a hint appears labelled "after a question". If you start answering right away, no hint appears.
- [ ] Questions you ask yourself (into the microphone) do not trigger a hint.
- [ ] Two questions in a row within 45 s give one hint, the second is offered after the cooldown.
- [ ] Choose "questions and pauses": after you talk for a while and then everyone is quiet for about 12 s, a hint labelled "during a pause" appears, once.
- [ ] With "off" nothing ever appears by itself. With a hint panel already open you can still dismiss it (×); an automatic hint that finds nothing to say never shows "Nothing useful to suggest".
- [ ] While an automatic hint is being written, live text keeps up (see "Live assist" above).
- [ ] Note any hint that came at a bad moment, or a question that was missed, with what was said.

**Meeting notes** (needs the live-assist model)
- [ ] Record a short meeting with at least a couple of sentences of real content (decisions and who-does-what make it easier to judge), then **Stop**. After the live transcript settles, a "Notes" section shows "Writing notes…" with a progress bar by itself, then a summary, decisions and action items.
- [ ] The notes are faithful: nothing invented (names, dates, numbers), decisions and action items match what was said. Note anything wrong or missing, with how long the meeting was and how long the notes took (the log has `summary for meeting N: … ms`).
- [ ] **Copy** puts Markdown on the clipboard. **Regenerate** writes new notes from the current transcript. **Remove** clears them (**✦ Write meeting notes** appears).
- [ ] **Cancel** during writing keeps any earlier notes.
- [ ] Background and in line: stop two recordings one after the other. The first meeting writes its notes; the second shows "Waiting for its turn: 1 ahead" and starts by itself. **Cancel** on a waiting one takes it out of the line.
- [ ] Start a new recording while notes are being written: on a machine without a GPU the Notes tab shows "Paused while you record" (not cancelled), live text keeps up, and after you stop, the notes carry on and finish by themselves. With the GPU row saying "GPU", the notes keep running during the recording.
- [ ] Ask for a **✦ Hint** while notes are being written: the hint appears as fast as usual; the Notes tab shows "Paused while a hint is written" for a moment and then carries on.
- [ ] Delete a meeting whose notes are waiting: nothing breaks, the next one starts.
- [ ] A very short meeting (a few words) gets no automatic notes; the button still works if there is a transcript.
- [ ] Import a long recording (30+ minutes, or record one): notes still come out, in steps ("step 2 of 5"), and take minutes on a CPU, not hours. Report the time and whether the row says GPU or CPU.
- [ ] Without the live-assist model downloaded, the button is greyed with a tooltip, and no notes are written automatically.
- [ ] A call recorded with system audio: the notes can tell who said what ("you" versus the others).

**Automatic titles** (needs the live-assist model)
- [ ] Record a meeting without renaming it. When the notes appear, the title changes from "Meeting on Sun 22 Nov, 3:45 PM" (the date and time you recorded) to a short title about what was said (also in the sidebar). Hovering the title says it was written by the model.
- [ ] Rename a meeting yourself, then **Regenerate** the notes: your title stays.
- [ ] Start typing a title while the notes are still being written: your text is not replaced when they finish.
- [ ] Upgrade from an older version with meetings you had renamed: their titles never change. A meeting still named "Meeting <date>" (old style) is renamed to the new style on upgrade ("Meeting on Sun 22 Nov, 3:45 PM"), and may get a title the next time its notes are written.

**Quiet and distant voices** (live transcription)
- [ ] Speak softly, then speak from about an arm's length or more away from the microphone. Live text should still appear. (Before this change nothing appeared when the level meter stayed in the bottom third.)
- [ ] Compare the live transcript with **Re-transcribe** on the same recording: they should be close. A big difference means the live path is losing words.
- [ ] If words are still missing, note what you said, how far away you were, which microphone, and whether the level meter moved. Export the audio if you are happy to share it.

**System audio: the other participants** (Windows and macOS 13+; this needs a real machine, it has not been run on real hardware yet)
- [ ] The consent step shows "Also record the other participants (sound this computer plays, such as a call)", ticked. On Linux it is replaced by a note that this is not available yet.
- [ ] **macOS:** click "Everyone knows". macOS asks for **Screen & System Audio Recording** permission for Meetesh (or for your terminal when running `npm run tauri dev`). Allow it, then quit and reopen the app (macOS only applies the permission after a restart) and record again.
- [ ] **macOS 14.4 or newer (Core Audio tap):** the permission is **System Audio Recording Only**, not Screen Recording. Settings > Permissions > Other participants' audio says it cannot be checked; **Allow...** makes macOS ask (listening for a moment). After allowing, Meetesh is listed under System Settings > Privacy & Security > Screen & System Audio Recording > **System Audio Recording Only**. Record a call: Others lines appear. On a **work Mac with a profile** that locks Screen Recording, this works for a standard user without an administrator (say if it does not).
- [ ] **macOS tap, how to tell silence from a refusal:** open the log folder (Settings > About shows it; on a Mac it is `~/Library/Logs/app.meetesh.desktop/`) and look for lines starting `system audio tap:`. They say the audio format, how many buffers and samples arrived and the peak level. "All silence" while a video plays means macOS has not allowed it (or the app's identity changed: see the next item); a peak above 0 means sound arrived. Send those lines if the other side stays empty.
- [ ] **macOS, after installing a different build:** these test builds are signed ad hoc, so macOS may treat each build as a new app and ignore the old permission even though the switch still looks on. If the other side is silent after an update, switch Meetesh off and on (or remove it with the minus button and add it again) under System Audio Recording Only, quit and reopen the app, press Allow... once more.
- [ ] **macOS tap, permission refused:** the other side stays empty (macOS gives silence, not an error). Switch Meetesh on under System Audio Recording Only; it works the next recording.
- [ ] **macOS 13 to 14.3:** the old way: the prompt is Screen & System Audio Recording and the permission text says so.
- [ ] **Windows:** no prompt. Recording starts. If you have no speakers or headphones enabled you get a message and the microphone recording carries on.
- [ ] Wear headphones. Start a recording, play a YouTube video or join a call. A "+ Others" chip appears next to the timer.
- [ ] Within a few seconds the video's speech appears in the transcript labelled **Others**; you speaking appears as **You**. Timestamps of the two sides interleave sensibly.
- [ ] Stay silent and play nothing for 30 s, then play speech: the Others text appears with a timestamp near 0:30, not near 0:00 (the track keeps real time while nothing plays; Windows delivers no audio during silence, which is the case this checks).
- [ ] **The output changes during a call:** wear headphones, start a recording and play a video. Disconnect the headphones: within a few seconds the speech from the speakers appears as **Others** again. Connect them again: the same. The times still match the timer. The log has a line "starting the system audio capture again" each time.
- [ ] Play nothing for six minutes, then play speech: its timestamp still matches the timer.
- [ ] Untick the box, record again: no "+ Others" chip, no Others lines. Quit and reopen: the choice was remembered.
- [ ] macOS, permission denied (remove Meetesh in System Settings > Privacy & Security > Screen & System Audio Recording): you see "Could not capture system audio … Recording your microphone only." and the microphone recording works.
- [ ] Stop, then **Re-transcribe**: both sides come back, still labelled.
- [ ] Ask for a **✦ Hint** after the other side asked you a question: the hint should answer it (the model is told which lines are Others).
- [ ] Meetesh's own sounds are not recorded back (macOS excludes the app). Speakers instead of headphones: expect your voice to appear twice (You and Others); that is the known limit.
- [ ] Delete the meeting: the `system` folder in the recording folder is removed with it.

**Stopping**
- [ ] Click **Stop**: it returns instantly. The meeting shows "Recorded m:ss".
- [ ] After a few seconds the transcript is complete (a gap-filling pass may run if live fell behind).
- [ ] **Export audio (WAV)** shows a path. Open that file and play it: it should be your full recording.
- [ ] Select another meeting and come back, then restart the app: the transcript is still there.

**Transcribe and re-transcribe**
- [ ] **Re-transcribe** shows a progress bar and then replaces the transcript. **Cancel** mid-way keeps the old transcript.
- [ ] Record a meeting before downloading the model: no live text, with a hint to download it. After downloading, **Transcribe** works on that recording.

**Crash recovery**
- [ ] Start recording, talk for 10+ seconds, then force-kill the app (`kill -9`, Task Manager, or Activity Monitor).
- [ ] Relaunch: the meeting says the recording was interrupted and the audio was kept. Export and Transcribe work on it. About 1 second at the end may be missing.

**Errors**
- [ ] Deny microphone permission (or unplug the mic) and click Record: you get a readable error and no empty "recording" meeting is left behind.

**Layout**
- [ ] Shrink the window to about 360 px wide: only the list or the meeting shows at a time, with a "← Meetings" button.
- [ ] Keyboard in dialogs: open Settings, then press Tab about 40 times, and Shift+Tab: focus never leaves the dialog. Escape closes it and focus is back on the gear. The same for **Import an audio file** and **Listen for meetings**.
- [ ] The box you type in on the Chat page has an outline, in light and dark mode.
- [ ] Keyboard: Tab reaches every button and field with a visible focus ring. Try dark mode too.

**Going back to an older version**
- [ ] Quit Meetesh and copy the app data folder somewhere safe. Run `sqlite3 meetesh.db "PRAGMA user_version"` in the data folder and note the number, then `sqlite3 meetesh.db "PRAGMA user_version = 999"`. Open Meetesh: a "Meetesh cannot start" message says a newer version was used and nothing was changed, and OK closes the app. Set the noted number back: the app opens with all your meetings.

**Longer run**
- [ ] Afterwards search the log for `internal error`: there should be none. Please report any you find (the line has no meeting text).
- [ ] Record 30+ minutes with live transcription. Watch memory in the OS monitor: it should stay flat. Afterwards search the log for `dropped` (see below): there should be no "dropped frames" warning.

## 4. Where things are
App data folder (database, recordings, models):
- Linux: `~/.local/share/app.meetesh.desktop/`
- macOS: `~/Library/Application Support/app.meetesh.desktop/`
- Windows: `%APPDATA%\app.meetesh.desktop\`

Logs are written by the Tauri log plugin to the app log folder (on Linux, `logs/Meetesh.log` inside the data folder; on macOS under `~/Library/Logs/app.meetesh.desktop/`). Logs never contain transcript text. Useful lines:
- `recording stopped for meeting N (... ms)`
- `recording N finished with X dropped frames`: should never appear. Please report it.
- `live transcription for meeting N: A chunks, B dropped`: B above 0 means the machine was too slow for live mode and a full pass ran.

## 5. Reporting problems
Note your OS, CPU, whether the model was tiny or base, and the relevant log lines (no audio or transcript needed).

## Known limits right now
No system audio on Linux, English models only, one recording per meeting, no summaries yet, hints only on request.

## 6d. Downloads on a blocked network
- [ ] On a network that blocks huggingface.co (or with the connection off), start a model download: it fails with a plain reason ("Could not find huggingface.co ...", or HTTP 403, or a certificate message), not a library error, and Settings > Models > "Cannot download models?" opens by itself.
- [ ] **Test** with the default address shows the same reason; choose the hf-mirror.com address, **Test** says it can be reached (if your network allows it), **Save**, and the download now works. The file is still checked: it is rejected if its checksum differs.
- [ ] A proxy: enter your proxy as http://host:port (with user:password@ if needed), **Test**, **Save**, download.
- [ ] A company network that inspects traffic (a company certificate installed in macOS/Windows): downloads work without any setting; before this change they failed with a certificate error.
- [ ] By hand: pick a model, copy each link, download the files elsewhere, put them in the models folder with exactly the shown names (Parakeet: inside its sub-folder), press **Check my files**: "All files are there and correct" and the model shows as installed. Rename one file or truncate it: the check names the file and says what is wrong.
- [ ] An address that is not https (other than http://localhost) is refused when saving.

## 6e. Listening for meetings by itself
Needs the speech model installed. Use a real microphone; a second person (or a video call playing) helps.
- [ ] A bar at the top says "Listening is off". **Listen for meetings** opens a confirmation (microphone stays on, nothing saved while quiet, what happens to audio, how to stop). **Not now** or Escape leaves it off.
- [ ] **Turn on listening**: the bar says it is listening, with a pulsing dot. The OS microphone indicator is on (macOS orange dot, Windows microphone icon). Settings > Permissions shows "Listening for meetings: On".
- [ ] Stay silent for two minutes: no meeting appears in the list; check the data folder (`recordings`): nothing new.
- [ ] Say a few words and stop (under 20 s of talking): nothing, or a meeting appears and then goes away; the bar counts it as "skipped today".
- [ ] Talk for a minute (or play a call): a new meeting appears by itself within a few seconds, the bar turns red and says "Recording a meeting by itself". Its transcript starts with your **first** words (the 15 s before are included), live text appears, and the live screen has the hint button and live points as in a normal recording.
- [ ] Stay silent for five minutes: the meeting stops by itself; notes are written if automatic notes are on; the meeting is no longer recording. Under the default audio setting the audio is deleted after the transcript (see 6f).
- [ ] During an automatic meeting press Stop yourself: it stops. Keep talking: no new meeting starts for 30 minutes.
- [ ] **Pause > 30 minutes**: the bar says "paused until ...", the OS microphone indicator goes off. **Resume** brings it back. Quit and reopen the app while paused or on: it comes back listening (not paused) if it was on.
- [ ] Press **Record** yourself while listening: your recording is used (nothing is started twice), and listening carries on afterwards.
- [ ] With listening on, connect or disconnect headphones (so that the system's input changes), then talk for a minute: a meeting still starts by itself.
- [ ] Settings > Features > **Listen for meetings by itself** off: the bar goes to "Listening is off" and the microphone indicator goes off.
- [ ] Block the microphone (system settings) and turn listening on: the bar says why it is off; no crash.
- [ ] **macOS, the other participants refused:** turn listening on and refuse the permission prompt: listening stays on with the microphone alone, the bar says only the microphone is heard, and macOS does not ask again when you pause and resume or a meeting ends. Switch listening off and on: it asks once more.
- [ ] **macOS, refused once:** start a recording with "Also record the other participants" ticked and refuse the prompt. Start another: the box is unticked, says the system did not allow it earlier, and macOS does not ask. Tick it: macOS asks once more. Quit and reopen the app: the box is ticked again (the memory is for one session).
- [ ] **Quit the app (Cmd+Q) with the models loaded:** no "Meetesh quit unexpectedly" window. If there is one, send the crash report (Console > Crash Reports > Meetesh, or the Report button) so the cause can be found.
- [ ] **Windows and macOS**: repeat the talk-for-a-minute check on each, with and without "other participants" on.

## 6i. Connect other apps (MCP)
- [ ] Settings > Other apps is off; **Let other apps read my meetings…** shows what the other app can see; **Turn on** shows a JSON block with the path to the Meetesh program and `--mcp`; **Copy** works.
- [ ] Paste it into Claude Desktop (Settings > Developer > Edit config), restart Claude Desktop, and ask "list my Meetesh meetings": it lists them. Ask it to summarise one, and to search for a word you know was said.
- [ ] Start a recording (or let listening start one) and ask "what is being said in my current meeting?": it shows the latest lines (`get_live_meeting`). Say a new sentence and ask again.
- [ ] Turn the switch off in Meetesh and ask again: it says Meetesh is not sharing meetings (no restart needed).
- [ ] Ask Claude to start or stop a recording or delete a meeting: it has no tool for that.
- [ ] On Windows, the same with the installed path (this uses the program's standard input/output while it is a windowed app, not tried yet).

## Before tagging a release: the smoke test
On at least one Windows and one Mac build of the exact installer: open the app, start a recording, say a sentence, stop it. If the window stops responding at any step, do not publish (0.1.2 shipped a freeze at "start recording" that tests did not catch).

## 6h. Menu bar / tray icon
- [ ] An icon appears (macOS: top menu bar, a waveform that follows light/dark; Windows: notification area, may be under the ^ arrow; Linux: needs a tray, GNOME needs the AppIndicator extension). Clicking it opens a menu starting with a status line ("Not recording").
- [ ] **New recording…** brings the window forward on the consent notice; confirming starts recording; the status line says "● Recording" and **Stop recording** is now enabled and **New recording…** is not.
- [ ] **Stop recording** from the menu ends the meeting and the window shows it finished (transcript, notes continue as usual).
- [ ] While recording, close the window: the app and the recording keep going; the icon's **Open Meetesh** brings the window back. **Quit Meetesh** ends the app.
- [ ] With listening on: **Pause listening for 30 minutes**, **Resume listening** and **Stop listening** work and match the bar in the window.

## 6g. Speaker labels
Needs the speech model and, for the real thing, two or three people talking (or a video call with several voices).
- [ ] Settings > Models shows **Speaker labels** with a 384 MB download; download it (on an Intel Mac the block is not offered). Settings > Features lists **Tell the speakers apart**, on.
- [ ] **Without the speaker model:** a finished meeting's Transcript tab says people are not told apart because the model is not downloaded, with **Open Settings**. Download it; a meeting recorded afterwards is labelled.
- [ ] Record a call with the other participants included and two or more people on the other side. When the transcript is done, the Transcript tab shows "Telling the speakers apart…" for a few seconds, then lines say **Speaker 1 / Speaker 2** (each its own colour) for the other side and **You** for your own voice. Each line is by the right person (listen to a few); say how many are wrong.
- [ ] Notes written afterwards use the speakers ("Speaker 2 asked ..."), and **Copy transcript** and **Export Markdown** carry the names.
- [ ] Record only with the microphone in a room with two or three people: the lines say Speaker 1, 2, ... (there is no "You" there). Record alone: no labels at all, as before.
- [ ] A call where only one other person speaks: that side stays **Others** (a single speaker is not labelled).
- [ ] With the default audio setting (not kept), the labels are there after the audio is gone (labelling ran before it was deleted). Switch to "keep until I delete", record, and **⋯ > Tell the speakers apart again** works; with the audio deleted the entry is not offered.
- [ ] Switch **Tell the speakers apart** off in Settings > Features: a new meeting is not labelled and the menu entry is gone.
- [ ] Click **Speaker 2** in the Transcript tab: a box opens; type a name and press Enter: every line of that speaker now shows the name, and **Copy transcript** and **Export Markdown** use it. Escape cancels; clearing the box and pressing Enter goes back to "Speaker 2". Other meetings are not named. After **Tell the speakers apart again** the names are gone (the numbers may have changed).
- [ ] **People (voice memory).** Settings > People is on by default and explains what is kept (a voice fingerprint, on this computer, biometric); **Turn off** works and deleting everything works. Download "Voice fingerprints" (25 MB) under Models. With People on, record a meeting with two other voices, name one speaker, then choose **Remember this voice**: that person appears in Settings > People with "1 meeting".
- [ ] Record another meeting with the same person: the Transcript tab offers "Speaker N sounds like <name>" with Yes / No. Yes names every line; No hides it and names nobody. Say whether the suggestion was right, and whether a different person was ever suggested wrongly.
- [ ] Settings > People: Rename, Forget (one person) and **Delete all voice data** work; afterwards nothing is suggested. Turn People off: no fingerprints are made for new meetings and no suggestions appear.
- [ ] Time a one-hour meeting: the labelling takes about a minute on a normal laptop and the app stays usable.
- [ ] Say what the model got wrong (two people merged, one person split in two, a short interjection given to the wrong person) so thresholds can be tuned.

- [ ] (Listening) While a meeting is recorded by itself and another meeting is open, the bar shows **Watch live captions and points**; it opens the live view with captions, live points and hints. The menu bar icon's **Watch live captions** does the same.

## 6f. Audio is not kept
- [ ] Settings > Audio says "Delete the audio once the transcript is ready" by default.
- [ ] Record a short meeting with the default choice; once the transcript is done the meeting's audio folder (data folder, `recordings/<id>`) is gone, the transcript, notes and duration are still there, and **Export audio** and **Re-transcribe** are no longer in the ⋯ menu.
- [ ] Interrupt a recording (kill the app while recording), reopen: the meeting is marked interrupted and its audio is **still there**.
- [ ] Choose "Keep the audio until I delete the meeting", record again: the audio stays, Re-transcribe works. Choose "Keep for 7 days": audio stays; (to test the deletion, change the date of the meeting in the database or wait).
- [ ] A meeting recorded with an older version keeps its audio after you update, whatever the choice.
- [ ] The listening confirmation text matches the choice in Settings > Audio.

## 6c. Features
- [ ] Settings > Features lists nine features in four groups. Listening for meetings by itself is off, and cannot be switched on from this list (it says where). Hints, live points, automatic notes, automatic titles, hint memory and hearing the other participants are on; automatic hints and online notes are off.
- [ ] Turn **Hints** off: during a recording there is no Hint button (it says hints are off), no automatic hint appears, and **Automatic hints** and **Hints remember earlier meetings** say they are not working because they need Hints. Turn Hints on: they work again.
- [ ] Turn **Write notes automatically** off, record and stop: no notes appear by themselves; the "Write meeting notes" button still works. Turn **Name meetings from their notes** off: notes are written but the title stays as it was.
- [ ] Turn **Live points** off: the list is not shown and does not update during a recording.
- [ ] **Hear the other participants** shares its switch with Settings > Permissions: change one, the other follows.
- [ ] **Write notes with an online model** cannot be switched on from this list (it says where to set it up); once set up it can be switched off here and stays off.

## 6b. Permissions
- [ ] Settings > Permissions lists Microphone and Files as Required, and Other participants' audio, Internet access and Keychain as Optional, each with what it is used for and what is lost without it.
- [ ] **macOS, fresh install** (or after `tccutil reset Microphone app.meetesh.desktop` and `tccutil reset ScreenCapture app.meetesh.desktop`): Microphone says "Not allowed yet"; **Allow…** shows the macOS prompt; after answering, the row updates (also when you click back into the window). Deny it: the row says Blocked and offers only **Open system settings**, which opens Privacy & Security > Microphone.
- [ ] **macOS**: Other participants' audio says "Not allowed yet"; **Allow…** shows the Screen & System Audio Recording prompt. Turn it on in System Settings, return: Allowed (macOS may need the app restarted).
- [ ] **Windows**: with Settings > Privacy & security > Microphone > "Let desktop apps access your microphone" off, the Microphone row says Blocked and **Open system settings** opens that page; turn it on and return: Allowed. The other participants' row says no permission is needed.
- [ ] **Linux**: the Microphone row says it cannot be checked; the other participants' row says not available.
- [ ] Untick "Allow Meetesh to record the other participants": the recording dialog no longer offers it, and a recording has only the You track. Tick it again: it returns.
- [ ] Untick "Allow Meetesh to use the internet": a model download says offline mode is on and does not start; online notes and the Test button refuse with the same message; recording, transcripts and hints keep working. Tick it again: downloads work.
- [ ] Save an online notes key: the Keychain row says it is stored and offers **Remove the stored key**; removing turns online notes off.
- [ ] **macOS, the installed app (not `tauri dev`):** the first recording shows the macOS microphone prompt, and Meetesh then appears under System Settings > Privacy & Security > Microphone. (If it was never listed before, and still is not, tell us.)
- [ ] **Managed Mac** (a work profile controls privacy settings): if the microphone row says **Restricted by a profile**, there is no Allow or settings button, and **New recording** refuses with a message about the profile (no empty meeting appears). Ask the administrator to allow Meetesh, then it works.
- [ ] Start a recording with the microphone blocked: the message says Settings > Permissions shows how to allow it, and no empty meeting is left behind.

## 6a. Online meeting notes (optional)
Needs a key from OpenRouter (openrouter.ai/keys, free models), Sarvam (dashboard.sarvam.ai) or another OpenAI-compatible provider. Use a meeting that is fine to send out.
- [ ] Settings > Meeting notes written online: it says "Off: nothing leaves this device", and the switch is locked until the consent box is ticked. List models and Test are locked until a key is saved.
- [ ] Paste a key and **Save key**: the field empties and says "(saved)". Restart the app: still saved (the key is in the keychain: macOS Keychain Access "app.meetesh", Windows Credential Manager). The key must not appear in the app's database or log folder (search them for the first characters).
- [ ] OpenRouter: **List models** shows only free (`:free`) models. Pick one, **Test connection** says it connected. A wrong key gives "rejected the API key", a wrong model "does not know this model".
- [ ] Tick consent, turn it on, **Save**. Open a meeting and click Write meeting notes: notes appear, labelled "Written online by <model> (the transcript text was sent to that provider)", and a title is set. A hint and live text still work while this runs.
- [ ] Free models are often busy: if a request is retried the notes just take longer; if it finally fails the message says the provider is busy (no stack trace, no key, no transcript text).
- [ ] With "automatic" off, finishing a recording does **not** start notes. With it on, it does.
- [ ] Cancel while notes are being written online: it stops within about a second.
- [ ] Sarvam: provider Sarvam, model `sarvam-105b`; notes for a short call. (Their chat address and header are from their docs; tell us if it fails.)
- [ ] Ollama on this computer: provider Other, address `http://localhost:11434/v1`, a pulled model name, any key text.
- [ ] A plain `http://` address for another computer is refused. **Remove key** turns online notes off.
- [ ] Turn it off again: notes are written on this device as before.

## 6. Choosing models
- [ ] Settings > Models: for each of the three jobs, pick a different model from the menu. A model that is not installed shows a **Download** button in the same box; one that is installed starts loading (see the sidebar footer) and is used for the next hint, note or transcription.
- [ ] Speech: switch Whisper Base to Whisper Small (compact), download it, record a short test: live text appears and is at least as accurate. Note how much slower it is (the live text should still keep up; if it falls behind the log says chunks were dropped).
- [ ] Speech, Parakeet: choose **Parakeet TDT 0.6B v3** and download it (670 MB, three files; the bar counts the whole model). It loads in the background (the first load takes a few seconds). Record a short test: live text appears, with capital letters and punctuation. Say a sentence in another European language (for example Spanish or German): it should be transcribed in that language, not translated. Then stop, **Re-transcribe** the meeting, and compare. Interrupt the download (Pause) and resume it: it must continue, and the model only counts as installed when all three files are there. A build without the Parakeet engine does not list the model.
- [ ] Hints: switch to Gemma 3 1B (fast), download it, ask for hints. Note the time shown on a hint and whether the quality is acceptable compared with Gemma 4 E2B.
- [ ] Hints, tiny: choose Qwen2.5 0.5B (491 MB), download it, ask for hints in a real or played-back conversation. Compare the time shown with Gemma 3 1B and judge whether the hints are still worth reading. Tell us which you would keep.
- [ ] Notes: choose Gemma 3 4B for notes while hints stay on Gemma 4 E2B. Write notes for a meeting: they are written by the 4B model (the Notes tab says which), and a hint asked during that time still works. Memory use rises while the 4B model is loaded and falls again after the notes are done.
- [ ] "Same as hints" returns notes to the hints model. Restart the app: all three choices are remembered.
- [ ] Delete a model that is currently selected: the sidebar status says what is missing, and nothing crashes.

- [ ] **Settings groups and search.** Settings shows five tabs; typing "key" in the search box shows the group with the API key field; "zzzz" says nothing matches. In Models & notes, pick OpenRouter, paste a key, Save key: the model dropdown fills by itself (no "List models" button); ↻ reloads it; a wrong key shows its error plainly.
- [ ] **Continue recording.** Record 20 seconds, press Stop, then **Continue recording** in the meeting (or the menu bar icon > **Continue last meeting…**). Consent is asked again. Talk, stop: the transcript has both parts in order with the second part's times after the first, the duration is the sum, and the notes are rewritten. With "Keep audio" on, **Export audio** plays both parts.

- [ ] **Tracks of work.** After 3 or 4 real meetings on the same project, wait for the notes, then open Tracks of work in the sidebar: is there a track for it, with a sensible name, summary and open actions, and no track for small talk? Try Rename, Merge, Split, Not this track, Remove, and Undo after each. Delete a meeting: its excerpts disappear from the track.

- [ ] **Status on demand.** After a few real meetings: on the Tracks page each track shows a Status block and action items say who they are for, who asked and when due. Count how many are right, missing and wrong (wrong matters most). Set Now/Next/Later; Undo reverts it; the app never changes it by itself.

- [ ] **New sidebar.** Ctrl/Cmd+K focuses search; "Recording now" appears while recording and opens that meeting; Meetings and Tracks switch the main area; tracks you mark Now or Next on the Tracks page appear under "Now and next" and open that track; the narrow-window layout still shows one pane at a time.
- [ ] **MCP tracks.** Turn on Settings > Other apps, add Meetesh to Claude Desktop with the line shown there, and ask "list my Meetesh tracks", "what is the status of <a track>?" and "what is still open?". The answers match the Tracks page. Turn the switch off: the next question says Meetesh is not sharing.

## 6k. The `meetesh` command and the local web address (no MCP)
- [ ] **Command.** Turn on Settings > Other apps, copy the Command text, and run its first line in a terminal: your meetings are listed and no window opens. `show <id>`, `search <word>`, `live` during a recording, and `help` work. Turn the switch off: it says Meetesh is not sharing meetings.
- [ ] **Command, Windows.** The same in PowerShell (with `| Out-String`) and typed directly in a terminal: the answer appears.
- [ ] **Opening the app still works** from the Dock, Start menu or launcher (no arguments: the window opens).
- [ ] **Web address.** Turn on web address, copy the text, run its curl example: your meetings are listed. Without the header, or after **Make a new key** with the old one: 401. Restart Meetesh: it works again with the same key. Turn it off: the connection is refused.
- [ ] **From an agent.** Paste each text into an AI agent and ask "what did we decide in my last meeting?".

## 6j. Meetesh read skill (no MCP)
- [ ] Settings > Other apps is off. Run `cargo run -q -p meetesh-core --example meetesh_read -- "<meetesh.db>" list_meetings` on a copy of the database: it prints "Meetesh is not sharing meetings". Turn the switch on and run it again: the list appears.
- [ ] With the switch on, ask an assistant that has `skills/meetesh-read` "what is the status of <a track>?" on a copy of the database: the answer matches the Tracks page.
- [ ] Copy the database, note its size and modification time, ask three questions, and check it is unchanged.
- [ ] **Home page** (real app): with no meeting open, Home shows the latest meeting, open actions grouped by track and recent meetings with track chips. Ticking an action removes it and it shows as done on the Tracks page; Undo is not offered here. Turn Tracks off in Settings: actions and chips disappear, the rest stays.

- [ ] **Tracks a meeting touched** (real app): open a finished meeting that belongs to a track: the panel above the notes names it with its time range; the name opens the track page; "Not this track" removes the meeting from it (Undo on the Tracks page brings it back). A meeting with no track shows no panel.

- [ ] **Home lanes** (real app): mark two tracks Now and Later on the Tracks page: Home shows them in their lanes with Blocked on / Next step / Changed lines (no line for an empty one); un-mark them: the section disappears. Open actions are ordered Now, Next, Later, unmarked.
- [ ] **Import vs live timing** (PC-1): follow the plan in `docs/bench/phone/README.md` with a real speech model and a real m4a/mp3.
- [ ] **Audio import** (sidebar > Import an audio file, and drag-and-drop of a file onto the window; the path box is used because the app has no file picker yet). Import a short voice memo from a phone (m4a), an mp3, a flac and an ogg file: each becomes a meeting with a sensible duration and a transcript. A text file renamed to .mp3 says it is not audio.
- [ ] **Hints use tracks** (needs a downloaded hint model and a few meetings with tracks). In a new recording, talk about a topic that has a track: the hint should use the track's status and open actions and the chip should name an earlier meeting. Talk about something unrelated: no track details. Note any wrong-track hint.
- [ ] **Audio import decoder** (only when the import menu item exists). Import a short voice memo from a phone (m4a), an mp3, a flac and an ogg file: each becomes a meeting with a sensible duration and a transcript. A text file renamed to .mp3 says it is not audio.

## 6l. Recording bar
- [ ] Start a recording. The top of the live view shows a red bar with a pulsing dot, "Recording", the timer, the level meter and **Stop**, with the consent line under it. Stop ends the recording as before; with "reduce motion" on, the dot does not pulse.
## 6k. Track count measurement
- [ ] Copy your `meetesh.db`, run `cargo run -p meetesh-core --example track_stats -- "<copy>" --sample 20`. It prints tracks per meeting, the single-meeting share and 20 stretches to mark by hand. Check the database copy is unchanged afterwards (same size and modification time).

## 6m. Scrolling and tabs
- [ ] Make the window short (about 600 px high). Home, the Tracks page, a finished meeting's Notes, Transcript and Goals, and the Settings dialog all scroll to their very last line, and nothing is cut off below.
- [ ] Open a finished meeting and click Notes, Transcript, Goals, Notes: the content area keeps the same size and position; "Tracks this touched" appears on Notes only.


## 6n. Assist history
1. Record a meeting with a live assist model, ask for a hint (✦ Hint) and let the "Now discussing" list update at least once. Stop.
2. Open the finished meeting: an **Assist** tab with a count appears. It lists the hints and the discussion changes in order, with times; hints offered by the app say "after a question" or "during a pause".
3. Open a meeting recorded before this version: no Assist tab. Delete a meeting: its history goes with it.
4. Hints switched off in Settings > Features: nothing new is saved.

## 6o. Your part first
1. With tracks on and a few open actions (some said as "I will ..." on the microphone, one where you asked someone), open Home.
2. Open actions shows **Yours** first, then **Waiting on others** (with who owns it), then the remaining tracks. Ticking an item still marks it done.
3. Open a track: your actions come first and read "For you"; ones you asked for read "Asked by you".

## 6p. Notes and speaker names
1. Finish a meeting with several voices and let the notes be written (they say Speaker 1, Speaker 2).
2. In the Transcript tab, name Speaker 2 (for example Priya). Open the Notes tab: a bar says the notes still say Speaker 2, with **Write again**.
3. Press it: the notes are written again with the name, and the bar goes away. Without pressing, nothing in the notes changes.

## 6q. Voice fingerprint model download
1. Settings > Models: a **Voice fingerprints** section with a Download button and the size (about 25 MB).
2. Settings > People, with remembering voices on and the model not downloaded: the note says to download it in Settings > Models under Voice fingerprints. After the download the note goes away.

## 6r. Export includes the assist history

1. Record a short meeting with hints or Now discussing, then open it and use Export to Markdown.
2. The file ends with `## Live assist` listing each hint and discussion list with a time.
3. A meeting with an empty Assist history exports with no such section.

## 6s. Removing a track

1. Tracks page: click **Remove** on a row. A red bar asks; **Remove** removes it, **Cancel** keeps it.
2. **Undo** (top right) puts it back.
3. Open a track, tick some meetings, **Split ticked...**: a name box appears in the page; type a name and press **Split**.
4. Remove a track, then record or import a meeting on the same topic: the track does not come back by itself.

## 6t. Editing and removing action items

1. Tracks page, open a track with action items: **Edit** an item, press Enter. The new wording shows.
2. **Remove** an item: it disappears; **Undo** (top right) brings it back.
3. Open the meeting and write its notes again (or file it again): your edited wording is still there and the removed item has not come back.
4. Home: **Remove** on an open action removes it from the list.

## 6u. Selecting several tracks and actions

1. Tracks page: **Select**, tick two tracks. The bar shows "2 selected".
2. Click **Now**: both show Now. **Merge into...** pick one, **Merge**: one track with the meetings of both.
3. **Undo** puts both back.
4. Select all, **Remove**: a red bar says "Remove 2 tracks?"; confirm; **Undo** brings them back.
5. Open a track, **Select actions**, **Select all**, **Mark done** (or **Remove**), then Undo.

## 6v. Deleting several meetings

1. Sidebar, **Select**: tick boxes appear; the meeting being recorded cannot be ticked.
2. Tick two or more (or **Select all**), click **Delete…**: a red bar asks, naming the count.
3. **Cancel** keeps everything; **Delete N** removes them and their audio folders from disk. There is no Undo.

## 6w. Stars, categories, labels, grouping

1. The meeting list shows Today / Yesterday / This week / Last week / month headings; click one to fold it, restart the app: it stays folded.
2. Open a meeting: **Star**, pick a category (or **New category...**), type a label and press Enter; **x** on a label removes it.
3. Sidebar > **Filter**: **Group: category** regroups; **Starred**, **Any category** and **Any label** filter the list. Close **Filter** again: the button shows the number of filters and a line says "Only Starred, ..."; **Show all** clears them. Make the window short: the sidebar scrolls and meetings stay visible.
4. **Select**, tick several: **Star**, **Category...**, **Add label + Enter** change them together; **Delete...** still asks first.
5. Export a starred meeting to Markdown: the line under the title says starred, the category and the labels.

## 6x. Tracks on demand

1. Finish a meeting with notes: no track appears by itself (unless Settings > Features > "Find tracks after every meeting" is on).
2. Tracks page > **Find tracks**: the button shows "Looking... 2 of 5" and tracks appear; **Undo** takes the whole search back.
3. Open a meeting > Notes: **Find tracks in this meeting** looks only at it.
4. **+ Add track**: type a name and a description, **Add track**. It shows in the list with its description; **Edit description** changes it.
5. Remove it and look at **Find tracks** again: a removed track does not come back.

## 7c. Chat must not freeze, and finds a question with one unlucky word

1. Record or open a few meetings, open **Chat**, ask a question about one of them. Expected: the answer streams, then **Stop** goes away and the spinner stops; the rest of the app (sidebar, meetings, Settings) still reacts. (0.1.4 froze here on a Mac.)
2. Ask with a name that may have been spelled differently in the transcript. Expected: if the other words match a meeting, it is shown as a source instead of "I could not find".
3. Ask twice in a row; ask, press **Stop**, ask again.

## 7d. Speakers list, per-meeting speakers, naming Others, notes follow names

1. Open a finished meeting with speakers told apart, Transcript tab. Expected: a **Speakers** strip above the lines with each speaker and their time; click one, type a name, Enter: the lines and the strip show it.
2. Open the Notes tab of that meeting. Expected: "Speaker 2" in the notes now shows the name (no model run).
3. Open a meeting recorded with "others" audio where speakers were not told apart. Expected: click **Others** (strip or a line), name it; the lines say the name; **You** is not editable.
4. Sidebar > **Speakers**. Expected: every typed name with its meetings; **Rename in all** changes it in each meeting; clicking a meeting opens it.
5. For a meeting whose notes were filed into a thread (Threads page shows its action items), name its "Speaker 2" for the first time, then open the thread. Expected: that meeting's action items and excerpts say the name; a thread's summary / status line still may say "Speaker 2" until it is updated.

## 7e. Grouping any way, and suggested categories

1. Sidebar > **Filter**: **Group** by track, label, speaker, starred, category, date. Expected: sections named after them, "No ..." last; a meeting with two labels appears under both; the choice survives a restart.
2. Pick **Then** a second choice. Expected: each section has sub-headings; both fold by clicking.
3. With old meetings that have no category: **Filter** > **Suggest categories**. Expected: a list of guesses with a reason (only titles/openings that point to one); untick one, **Apply**. Expected: only the ticked ones get a category; nothing changes before Apply.

The date sections around a clock change are covered by `npm test`; to see it by hand, set the computer's zone to New York and its date to Monday 2 November 2026, with a meeting recorded the day before: it is under Yesterday.

## 7f. Threads (was Tracks): name, meeting tab, priority

1. Sidebar, page title, buttons, Home and Settings > Features say **Threads**, never "Tracks" (MCP tool names in Settings > Other apps still say track).
2. Open a finished meeting: tabs are Notes, Transcript, **Threads**, Goals. Expected: the threads it touched are in the Threads tab, not on top of Notes.
3. Threads page: each row has a priority box. Change one; it shows on Home under Now / Next / Later; Undo works.

## 7g. Chat formats and keeping an answer

1. Chat: choose **Table**, ask "what is open with Acme?". Expected: the answer is a table (or a one-line "not found" if no meeting matches); try Bullet list, Email draft, Status report, Summary.
2. Under an answer: **Copy** then paste elsewhere; **Save as a note**: a new meeting appears in the list with the question as its title and the answer as its notes ("Saved from a Chat answer").
3. Ask with the default **Answer**: it should read as before.

## 7i. Hide ums and repeated words

1. Open a transcript with "um", "uh" or a doubled word. Tick **Hide ums and repeated words** above the lines. Expected: those words are gone, lines that were only "hmm" disappear, capital letters stay sensible. Untick: the words come back. The choice is remembered.
2. Copy transcript, export and search are unchanged by the tick (they keep the words as spoken).

## 7j. Floating live captions

1. Settings > Features: switch on **Floating live captions**.
2. Start a recording; on the live screen press **Pop out captions**.
3. Expect a small window over other apps showing the last lines as they are transcribed; A-/A+ change size; Pinned toggles always-on-top; Close closes it.
4. Try over a full-screen app and another Space (macOS), and on Wayland. Not yet tried by a person.

## 7m. Suggested category (optional)

1. Settings > Features: **Suggest a category for each meeting** is off. Record or import a meeting titled "Daily standup", write its notes: no suggestion appears, the category stays empty.
2. Turn the feature on and do the same with a new meeting: after the notes are written, the meeting shows "Suggested category: Stand-up (the title says ...)". The category itself is still empty until you press **Use it**.
3. **Use it**: the category is set. **No thanks** on another meeting: nothing is set, and the suggestion does not come back.
4. Choose a category yourself while a suggestion is showing: the suggestion goes away and your choice stays.
5. Not tried by a person on the real app: the shell hook after the notes are written and the two commands are compiled only by CI.

## 7l. Chat changes things (asks first)

1. Chat: type `star this meeting`. Expected: a box says what will change (the meeting's title, "Now: not starred") with **Do it** and **Cancel**; nothing is starred yet (check the meeting list).
2. **Do it**. Expected: "Done: Star …" with **Undo**; the meeting is starred. **Undo**: the star is gone.
3. Type `set the category of <part of a title> to Customer`; **Do it**; the meeting's category is Customer; **Undo** restores the old one.
4. Type `add action 'Send the invoice' to thread <part of a thread name>`; the box says which thread and which meeting it is filed under; **Do it**; the action is in the thread's open actions; **Undo** removes it.
4b. Type `rename thread <part of a thread name> to <new name>`; the box names the old and new name; **Do it**; the thread has the new name everywhere; **Undo** brings the old name back. A new name equal to the old one, or a thread that does not exist, is explained and changes nothing.
5. A title that fits two meetings (for example `star acme` with two Acme meetings): Chat lists the matches and changes nothing.
6. **Cancel** on any box: nothing changes. An ordinary question ("What did we decide about pricing?") still gets a model answer.
7. Not tried by a person yet on the real app: the two shell commands (`chat_propose`, `chat_apply`) are compiled only by CI.

## 7n. Suggested Now (relevance to your profile)

1. Settings > Profile: set your role and what you work on (for example "product lead; fintech pricing"), Save. Have a thread with no priority whose name or description uses one of those words.
2. Home shows **Suggested Now** with that thread and the reason ("mentions fintech, pricing"). The Threads list shows "Suggested Now: ..." under it. Nothing is placed yet.
3. **Set to Now**: the thread moves into the Now lane. **Not this one** on another: it does not come back.
4. A thread you already placed (Now / Next / Later) is never offered. With an empty profile and no actions owned by you, nothing is offered.
5. Not tried by a person on the real app: the two shell commands are compiled only by CI.

## 7o. Your name in the notes

1. Settings > Profile: save your name (for example "Priya Nair"). Record a short meeting where you say "I will send the deck by Friday" and someone else answers.
2. Write the notes. Expected: the action item says "Priya will send the deck by Friday" (not "You will"), and other people's tasks keep their own names.
3. Clear the name and write the notes again: back to "You will ...".
4. With online notes switched on, the name is not added to what is sent.
5. Not tried by a person yet on the real app: the one-line change in the shell (`summarize_meeting`) is compiled only by CI.

## 7p. Worth a look (nudges)

1. Mark a thread Now with an open action, and have its last meeting be at least a week old (or wait). Home shows **Worth a look** with "No meeting for N days; 1 action still open."
2. Set a due date within two days (or in the past) on an action of yours (Edit on the thread page). Home shows "Due today." / "Due in 1 day." / "Overdue by N days." Actions owned by other people are not shown.
3. **Dismiss** one: it goes and does not come back after a restart.
4. Nothing is changed by a nudge; opening the thread is a normal click.
5. Not tried by a person on the real app: the two shell commands are compiled only by CI.

## 7t. Re-transcribe with another model or language

1. Open a finished meeting that still has its audio (Settings > Audio: keep it, or use "Keep this meeting's audio"). ⋯ > **Re-transcribe with another model or language…**.
2. A bar shows a Speech model list (installed ones only) and a Language list. Pick the multilingual model and Hindi (or whatever was spoken), **Transcribe again**. Expected: the progress bar runs, the transcript is replaced, the meeting says which model wrote it.
3. Settings > Models still shows the model and language you had before. Start a new recording: it uses the Settings choice again.
4. Pick an English-only model: the language list is greyed with "This model is English only."
5. Not tried by a person on the real app: the command is compiled only by CI; the bar and progress were checked with the mock backend.

## 7w. Phone connections (Settings > Phone)

1. Settings > Phone > **Turn on phone connections…** shows what it opens; **Turn on**. The panel says "On" with this computer's address and port. Your computer's firewall may ask whether to allow Meetesh to accept connections: that is expected.
2. **Pair a phone** shows a QR code with a countdown (5 minutes). **Hide code** hides it. Only own devices on the same Wi-Fi/hotspot can ever reach it.
3. There is no phone app yet, so pairing cannot be completed by hand; the loopback tests (`cargo test -p meetesh-sync`) cover pairing, reconnecting, a wrong secret, a wrong certificate, revoke.
4. Turn off: the code disappears and connections stop. Quit and reopen the app with it on: it is on again. While it is off the panel only says how many phones stay paired; the list and Remove are shown while it is on.
5. Not tried by a person on the real app.

## 7y. The phone app on a laptop (before there is a phone build)

1. Laptop A runs Meetesh (Settings > Phone: turn on, **Pair a phone**; copy the code text, it starts with `meetesh://pair?`). QR scanning is not built: the QR picture cannot be copied, so for now read the text from a debug build, or test with `cargo test -p meetesh-sync`.
2. On another computer on the same Wi-Fi (or the same one): `cd phone-app && npx tauri dev`, paste the code, **Pair this phone**. The banner should turn green "Listening" and the laptop's Settings > Phone should list the phone as connected.
3. On the laptop choose that phone as the microphone when starting a recording ("Meetesh phone (over Wi-Fi)"); speak near the second computer; the transcript fills. **Pause** on the phone app: the laptop gets nothing, the app says Paused.
4. Not tried by a person; the Android/iOS builds are not tried at all (workflow `phone-android.yml` is manual).

## 7x. The phone screen (browser preview only)

1. `npm run dev`, open `http://localhost:1420/?mock&phone` (use the port Vite prints) at a narrow width.
2. Paste anything but a `meetesh://pair?...` text and press Pair: an error. Paste a valid one: **Listening** (green) with points, hints and decisions below.
3. **Pause**: the banner turns amber "Paused" and the button reads **Resume listening**; resume goes back to green. **Forget this laptop** returns to the pairing screen.
4. This is the mock: it does not talk to a laptop. Not tried on a phone.

## 7v. Actions tab in a finished meeting

1. Open a finished meeting that has action items (Threads switched on in Settings > Features). The tab **Actions** sits after Transcript.
2. It lists this meeting's actions, open ones first: "For you / For Name", "Asked by …", due date, and the thread name (click opens the thread).
3. Tick one: it moves down and is struck through; the same action is ticked on its thread page. A meeting without actions says so.
4. Not tried by a person on the real app.

## 7u. Someone senior asked

1. Settings > Profile: your name and a nickname (so actions are known to be yours), and **Senior people**: a name you have heard in a meeting, for example `Dana Rao`. Save.
2. Have a meeting whose notes gave you an action asked by Dana (Threads > an action's Owner = you, Asked by = Dana). Home > Worth a look shows it: "Dana asked for this and it is still open." **Dismiss** removes it for good; ticking the action done also removes it.
3. An action asked by someone not on the list, or owned by somebody else: not shown. Empty the Senior people line: nothing is shown.
4. Not tried by a person on the real app.

## 7s. Order inside Now / Next / Later

1. Have two threads marked Now (Threads page, priority menu). Home shows both under NOW.
2. Drag the second onto the first. Expected: it is now above the first, a note says "... moved up in Now."; leave Home and come back: the order is kept. Restart the app: kept.
3. Drag a thread from Next onto a thread in Now: it lands just above it and its priority is Now. Drop it on the empty part of Later: it is last in Later.
4. Threads page > **Undo** the last change: the previous priority comes back, and so does the previous order.
5. Not tried by a person on the real app: the command `track_place` is compiled only by CI. The drag and the order were checked in the mock-backend UI.

## 7r. Speakers on the microphone, and keeping a meeting's audio

1. Settings > Features: Speaker labels on, and the speaker model downloaded (Models). Record a call with the other side recorded too, where two people speak into your microphone (or play a two-voice recording into it) for at least a few seconds each. Stop. Expected: after the transcript, the lines from your microphone show two names ("Speaker 3" and "Speaker 4" if the other side had two), not only "You". Rename one to a real name in the transcript; it applies to that meeting.
2. Record with only one voice on your microphone. Expected: your lines stay "You".
3. Record a meeting alone (no other side): two voices on the microphone are "Speaker 1" and "Speaker 2" as before.
4. During a recording, open the meeting's ⋯ menu > **Keep this meeting's audio**. Stop. Expected: after the transcript the meeting still has its audio (Export audio is in the menu), although Settings > Audio is the default "delete". **Re-transcribe** (menu or the button on the Transcript tab) works on it.
5. ⋯ > **Stop keeping this meeting's audio** before the transcript is complete: the audio is deleted as usual afterwards.
6. Not tried by a person on the real app: the microphone labelling and the two menu commands are shell code that only CI compiles. The model was only measured on text-to-speech meetings on one track.

## 7q. Drag a thread between Now, Next and Later

1. Mark at least two threads (one Now, one Next). Home > **Where things stand** shows the columns.
2. Drag a thread card onto another column (an empty column appears as "Drop a thread here" while you drag). Expected: it moves, a note says "... moved to Later. Drag it back to undo.", and the Threads page shows the new priority.
3. Drag it back. Expected: the old priority returns.
4. Keyboard: Tab to a card and press Enter. Expected: the thread opens. (Moving by keyboard is not built; use the priority menu on the Threads page.)
5. Checked on the mock-backend page with Playwright only (a real mouse drag, no page errors). Not tried in the real desktop webviews (WebView2 on Windows, WKWebView on a Mac); drag and drop there is unverified. There is no order inside a column.

## 7k. Other languages

1. Settings > Models & notes > Speech to text: choose **Whisper Small (many languages, compact)** and download it. Expected: a **Language spoken in your meetings** menu appears under it (Detect automatically, English, Hindi, Telugu, Chinese, French). With an English-only model it shows "understands English only"; with Parakeet it says it detects the language itself and does not cover Hindi, Telugu or Chinese.
2. Pick Hindi, record a minute of Hindi speech, stop. Expected: the transcript is in Devanagari; the notes, the title, and a hint (if you ask for one) are in English. Say how many words were wrong.
3. Repeat for French, Chinese (expect Simplified characters) and Telugu. For Telugu also try Detect automatically and compare; say which was better and which model (Small / Medium / Large v3) you used.
4. Search for a Hindi, Telugu, French or Chinese word you can see in a transcript. Expected: the meeting is found, the word highlighted.
5. Change the language, then record again. Expected: the new recording uses the new language (the setting applies to the next recording).
6. Not tried by a person yet: all of the above on a real Mac. The language menu and the speech model loading with a chosen language are shell code that only CI has compiled.

## 7h. Profile

1. Settings > **Profile**: type your name (and other names), **Save**. Expected: "Saved".
2. Home: an action whose owner is that name now shows under **Yours**; the thread page lists it first with the "For you" mark.
3. Chat: ask "what did I agree to?" with a name saved; the answer should be about that person's actions (quality on a real model is not measured).
4. Clear every field and Save: back to only "You" counting as you.

## 7b. Edit who an action is for and when it is due

1. Tracks, open a track with action items, **Edit** one: type a name in **For** and pick a **due date**, **Save**. The line under it shows "For <name> ... Due <day>".
2. Edit again and clear both: the line disappears. **Undo** brings the earlier values back.
3. Write the meeting's notes again: the values you set are still there.

## 6z. Clearer track titles

1. Tracks page with a few tracks named by the app (short names). Click **Write clearer titles**: the button counts "Titles… 1 of N", then the names become longer sentences.
2. Rename one track yourself, click again: your name stays.
3. Open a track, **Write a clearer title** changes just that one. **Undo** brings every old name back.
4. With no notes model downloaded: an error message appears, names unchanged.

## 7a. Chat with Meetesh

1. Have two or three meetings with transcripts. Sidebar > **Chat**. Ask something one of them said, in its own words.
2. An answer streams in; chips under it name the meetings (cited ones outlined, hover shows the excerpt). Click a chip: that meeting opens.
3. Ask about something never said: it says it could not find it.
4. Start a recording, say a sentence, open Chat, ask "What was just said in this meeting?". Live transcription keeps up while it answers.
5. **Stop** during an answer ends it. Restart the app: the conversation is still there. **Clear** asks first; **Remove** deletes one message.
6. Settings > Features > Chat with Meetesh off: asking shows an error, and the Ask box disappears from the live screen.
7. While recording, the side column's **Ask Meetesh** box answers a question with chips under it (same as the Chat page).

## 6y. Find related meetings

1. Tracks page, open a track (add a description first if it has none), click **Find related meetings**.
2. A list of meeting stretches appears with an excerpt; the best ones say "Likely".
3. **Add to this track**: it appears under History. **Undo** removes it. Write the meeting's notes again: it is still in the track.
4. **Not this track**: click **Find related meetings** again; that stretch is not offered again.
5. With many meetings, click **Find related meetings** and straight away open another meeting or start a recording: it happens at once, while the search is still going.

## 7z. Ask Meetesh from the phone

1. Laptop: Settings > Phone on, phone paired and connected (7w, 7y).
2. Phone screen: type a question in **Ask** and tap Ask. Expected: the question appears with "Asking your laptop…"; within a few seconds the answer replaces it; the same question and answer are in the laptop's Chat history.
3. Close the laptop connection (turn Phone off) and try again. Expected: Ask is disabled / the message says the laptop is not connected.
4. With two phones paired, ask on one: the other shows nothing.

Checked so far: the mock page (a browser, no laptop) and `cargo test -p meetesh-sync`; steps 2-4 need real devices.

## 7aa. Phone listens with the screen off (Android)

1. Install the debug APK from the Phone app (Android) workflow run, pair it (7y), allow the microphone and notifications.
2. A "Meetesh is running" notification appears. Lock the phone, speak for a minute near it with a recording running on the laptop, unlock.
3. Expected: the laptop transcript has your words from the locked minute. If not, note the phone make and battery-saver setting in docs/VERIFICATION.md.

Not checked yet: needs a real Android phone. (The manual workflow's emulator job only checks that the app opens and stays open, fresh and with the microphone allowed.)

## 7ab. The phone finds the laptop after an address change

1. Phone paired and listening (7y). Turn the laptop's Wi-Fi off and on, or restart the router, so it gets another address (check Settings > Phone for the new one).
2. Expected: the phone shows "Laptop not reachable"; within about half a minute it connects again by itself, without pairing again, and the laptop's Settings > Phone shows it connected.
3. A different Wi-Fi network (not the same x.x.x range) is not searched: pair again there.

Not checked yet: needs a real phone and laptop.

## 7ac. Scan the pairing code with the phone's camera

1. Laptop: Settings > Phone > Pair a phone (the QR code shows).
2. Phone app, not yet paired: tap **Scan the code with the camera**, allow the camera, point it at the QR code. Expected: the phone pairs and starts listening. Refusing the camera shows a message and pasting still works.

Not checked yet: needs a real phone.

## 7ad. Hindi and Telugu speech models (IndicConformer)

1. Settings > Models: "IndicConformer 600M (Hindi, int8)" and "(Telugu, int8)" are listed with a note that each understands one language. Download one (659 MB plus a small vocabulary file).
2. Choose it as the speech model, start a meeting and speak Hindi (or Telugu): captions appear after each pause, in Devanagari (or Telugu) script, without punctuation.
3. On a finished meeting, Re-transcribe with the other model to compare.
4. Not offered on Intel Macs.

Automated: `cargo test -p meetesh-core` (mel features, FFT, token list and CTC decoding, manifest entries). By hand from the core: `cargo run --release -p meetesh-core --features parakeet-dynamic --example indic_run -- <model folder> indicconformer-hi.int8.onnx clip.wav` with `ORT_DYLIB_PATH` pointing to an ONNX Runtime library.

## 7ae. Translate a transcript to English

1. Open a finished meeting whose transcript has Hindi, Telugu or other non-English lines (record or import one, or transcribe it with an IndicConformer model).
2. On the Transcript tab a "Translate to English" button appears (greyed out until a notes model is installed). Press it: a progress bar runs while the on-device model translates, a few lines at a time.
3. A "Show in English" switch appears; the lines flip between English and the words as spoken. Hovering a translated line shows what was said. Notes, search and exports still use the original.
4. If some lines stayed untranslated the button reads "Translate N more lines".

Automated: `cargo test -p meetesh-core` (numbered-reply parsing, batches, storage); by hand with the real model: `cargo run --release -p meetesh-core --features llm --example translate_check -- <gemma gguf>`.

## 7ag. Confirm a change from the phone

With a phone connected, type "star Acme" (any meeting title) or "rename thread X to Y" in the phone's Ask box: the answer says what would change and shows Yes / No. Yes makes the laptop do it ("Done: ..."), No leaves it. An ordinary question is answered by the model as before. Automated: `cargo test -p meetesh-sync` (`a_proposed_change_waits_for_a_yes_or_no_once`).
## 7af. Decisions on the phone

With a phone connected (Settings > Phone), finish a meeting and let its notes be written: the phone's Decisions list shows the decisions from the notes (up to five, the first on top). With no phone connected nothing happens. Automated: `cargo test -p meetesh-core` (`decisions_go_to_the_phone_first_one_last_so_it_lands_on_top`).
