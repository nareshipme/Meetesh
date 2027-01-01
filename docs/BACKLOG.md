# Backlog

Work that is agreed but not started. Items move to a PR and then to [CHANGELOG.md](../CHANGELOG.md) when done.

## Next

### B1. Meetesh skill: read meetings without MCP (night shift)

Why: many organisations do not allow MCP servers, but Claude can still be given a skill (a folder of instructions and
scripts) that reads local files. Meetesh already keeps everything on the computer, so a skill can read it directly.

What to build:
- A skill (`meetesh-read`) that lists meetings, reads a meeting's notes, transcript and action items, lists tracks and
  their status lines, and searches meetings. Same read-only scope as the MCP server (`docs/MCP.md`): it cannot start,
  stop, edit or delete anything.
- Reads the database `meetesh.db` in the app's data folder (the path is shown in Settings > About), opened read-only
  (the existing `Db::open_read_only` the MCP server uses), so it cannot change data or hold the app's write lock for long.
- Off unless the person turns it on, the same as MCP (Settings > Other apps). The skill checks that setting first and
  says so if it is off.
- Uses the existing database schema; no new tables. If the schema version is newer than the skill knows, it says so
  instead of guessing.
- Audio is never read; only text that is already stored.

Open questions (decide before building):
- Path discovery on each OS (macOS, Windows, Linux) and what to do if the database is locked by a running recording.
- Whether the skill ships as files in the repo (`skills/meetesh-read/`) or is published separately.
- Privacy: the skill returns meeting text to the model in the person's own session. Say so in the docs; the same
  caution as the MCP page applies.

Done when: the skill answers "status of Acme?" and "what did my manager ask for this week?" from a copy of the database,
with a test that the database is never written, and the docs say what it can and cannot read.

### B2. Notes follow speaker names: done (and thread action items and excerpts, 2026-12-17)

Done in the PR that added `notes_with_old_speaker_names` (see CHANGELOG). Not done: noticing that a name was changed from one name to another, and using names inside action items only.

## Done (night shift, 2026-12-17)

- N1 Chat actions that change things: star, category, add an action to a thread; confirm first, undo (see CHANGELOG). Rename a thread is done (2026-12-19). Not done: more actions (priority), requests in other languages, and proposing an action from a Chat answer with one click.
- N4 Suggested Now: threads relevant to the profile are offered on Home and in the Threads list, with the reason; suggest only (Set to Now / Not this one). Not done: reordering lists by relevance (left alone on purpose, nothing moves silently), using it in hints and notes (that is N5, with a measurement first).
- N5 Profile in the notes: measured first (docs/bench/profile); the name line is on for the on-device notes model, role and work are not used. Not done: live hints with the profile (not measured), longer meetings, nicknames the speech engine spells differently.
- N6 Fillers: measurement harness and first numbers (docs/bench/fillers); nothing filtered in the product. Not done: Parakeet and large models, real recordings, other languages, notes quality with and without fillers.
- N8 README GIFs for Threads, chat and grouping (mock UI); speakers GIF skipped (sample data has no named speakers).
- N7 (part) Nudges on Home: quiet thread and my action due soon / overdue, suggestions only. Done 2026-12-20: the Actions tab in the finished meeting (decision: tabs, no right panel). Done 2026-12-19: "someone senior asked" (Settings > Profile > Senior people) and drag to reorder Now / Next / Later (between columns and inside a column).
- N3 Optional category suggestion after each meeting: a Features switch (off by default) keeps a suggestion on the meeting to accept or dismiss; never applied by itself. Not done: suggestions from the model, non-English titles.
- B21 (from the maintainer, 2026-12-18) Speaker detection on the microphone too (done, unmeasured on real audio) and a per-meeting keep-audio so Re-transcribe still works later (done). Done 2026-12-19: choosing another speech model or language just for one Re-transcribe. Not done: keeping the numbered speakers' names across a re-transcribe (the name of "Others" is kept, 2026-12-18; numbered ones cannot be matched after a new numbering).
- N9 Version 0.1.5 prepared (package.json, lock files, tauri.conf.json, Cargo) with docs/releases/v0.1.5.md; not tagged or published. The nightly macOS artifact for this version was not checked yet.
- N10 Voice spike night 5: Kokoro timing repeated and a consent design written as a proposal (docs/bench/voice); nothing cloned or built.

## Later

- B20. Languages, next steps: measure on real recordings (Hindi, Telugu, Chinese, French, and Hindi-English / Telugu-English mixing); IndicConformer measured on FLEURS (Hindi 14.6%, Telugu 23.2% word error rate vs Whisper Large v3 Turbo 34% / 74%, see docs/bench/languages): the engine is in (Settings > Models, one model per language, no per-segment detection); the English translation view is in (the notes model translates on request, original kept); next: try both on real recordings and mixed speech, consider IndicTrans2 for Telugu; Sarvam online speech-to-text not tried; a with/without baseline for the English-notes instruction; Chat keyword search for Chinese questions; English-only parts (Hide ums, thread suggestions, name matching in other scripts); a per-meeting language override.

- B3. Connect Teams, Outlook and Confluence inside Meetesh (decide with the maintainer; Graph needs admin consent in many companies).
- B4. Phone companion, slices P4 to P14 (decisions recorded 2026-12-18 in `docs/design/phone-companion.md`; being built, P4 laptop receiver first; core pairing, device table and message formats done 2026-12-19; the `meetesh-sync` listener and test client done 2026-12-20; the Settings > Phone switch with the QR code and the paired-phones list done 2026-12-20; the phone-side session (`PhoneSession`: pair, stream, pause, reconnect, buffer) done 2026-12-20; a connected phone is offered as a microphone for a recording (done 2026-12-20, untried); the phone screen and a first `phone-app/` project (listens by itself, one-tap pause) done 2026-12-20 but never run; Actions tab in a finished meeting done 2026-12-20; missing: QR scanning with the camera, microphone permission and background listening on Android/iOS, the Android and iOS-simulator builds exist as manual workflows (`phone-android.yml`, `phone-ios.yml`, both build in CI, never run); the iOS permission texts (`Info.ios.plist`) are merged into the generated project (seen in CI 2026-12-20), decisions and chat from the laptop). Phase 2 (live streaming from the phone, hints, decisions and chat sent back to it, P10 to P14) is designed there too (2026-12-18). Built so far (all untried on a phone): the receiver, pairing, the audio hand-over into a recording, points and hints going out, the phone's session and screen. Chat from the phone (questions answered, no proposed changes) done 2026-12-20, untried on a phone. Finding the laptop again after an address change (search of the phone's own /24, certificate-checked) added 2026-12-20, untried on a real network. Android foreground service for screen-off listening added 2026-12-20 (CI-built, untried). QR scanning with the camera added 2026-12-20 (untried). Not built: decisions to the phone, proposed changes with Confirm, Android/iOS microphone permission and background listening, running the iOS build, resumable upload of the phone's own copy of the audio.
- B5. Qwen3-ASR as a speech engine (task #54).
- B6. Voice agent spike, measurement (task #58; see `docs/bench/voice/README.md`).
- B7 (built, off by default; real-window check pending). Floating live-transcript widget: a small always-on-top window, popped out from the live screen, that shows the last few transcript lines over any app. Needs no new OS permission; needs a capability entry for the new window in `src-tauri/capabilities/default.json`. Off by default (Settings > Features), opacity and pin toggle, a hide button because it would show in a shared screen. To check on real machines: macOS full-screen apps and Spaces, Wayland (always-on-top is often ignored).
- B8. Filler sounds and speech disfluencies in transcripts (uh, um, hmm, false starts, repeated words, stutters, "you know"). Checked on 2026-12-16: the code does nothing about them today (nothing in `crates/` handles disfluencies; `GapFiller` in the audio pipeline is about silence, not speech). Whisper tends to drop fillers by itself and Parakeet keeps more of them, so the first step is to measure what each engine does with fillers on real or recorded speech (a small set of clips with the fillers marked by hand, counting kept, dropped and invented words). Then decide, per Settings choice: keep the verbatim transcript as it is and make a clean read-through view (fillers and repeats removed on display only, never in the stored text), and make sure notes, hints and search ignore fillers (they waste words and can match "um"). Possible extras: pauses shown as "..." when long, hesitation in "unsure" phrases kept for notes ("I think maybe"). Not started.
- B9. User profile / persona, written and edited by the user in Settings, stored locally, never inferred. Holds: name and nicknames (and how a transcript may spell them), role, company, team; current projects, customers, people, jargon and acronyms; how output should read (language, length, tone of hints, what to leave out). Uses, in order of payoff: (1) "Yours" on Home and action owner matching by name and nicknames (cheapest, testable with scripted meetings, no model risk); (2) hints (a short profile, about 100 tokens, so the small live model is not slowed); (3) notes and track summaries from the user's point of view with jargon spelled right; (4) names and acronyms passed to the speech model as hint words (measure per engine first); (5) Chat and Ask ("what did I commit to?"). Tracks: rank and show tracks by relevance to the profile (projects, customers, people and role words matching a track's name, description, excerpts and actions), so important ones come first on Home and the Tracks page and can be suggested for Now / Next. The user's own Now / Next / Later marks always win; relevance only orders and suggests, it never changes a priority. Risks to test: a profile pushing a model toward the wrong angle (compare with and without it), and what is sent to an online provider (only with online notes on; show it in Settings). Start with name, nicknames and "Yours"; then relevance of tracks; then notes and hints. Done (round 2): Settings > Profile, "Yours" and Chat know the names. Not done: relevance ranking of threads, hints and notes (needs a with/without measurement), speech-model hint words.

## Round 2 (from the first test of 0.1.4 on a Mac, 2026-12-16)

Order of work: B10, B11, B12, B13, B14, B15, B16, B17, B18, B19, then the older items above.

- B10. **Chat gets stuck and answers badly.** Seen on a Mac: "Can you tell me what Xiu asked about New Relic dashboard?" shows "I could not find information ... in the provided excerpts" while a spinner stays and **Stop** stays on. Fix: always finish the turn (done event even on error or an empty answer, timeout), show what was searched, and retrieve better (names and spellings, the question's nouns, looser matching, more excerpts). Measure with scripted meetings.
- B11. **Speakers: a list of all speakers, and speakers per meeting.** One page for every speaker across meetings (name, meetings, minutes), and a speakers list on each meeting. A rename can be done from either place.
- B12. **Renaming a speaker updates the notes.** Today the Notes tab only says the notes use an old name and offers Write again. Change: replace "Speaker N" by the name in the notes and the tracks text straight away (plain text replacement, no model, one Undo), and keep **Write again** for a full rewrite.
- B13. **"Others" can be renamed when it is one person.** With one other speaker the label "Others" is shown and cannot be edited. Allow naming it (it becomes that person's name for the meeting).
- B14. **Categories for existing meetings.** Grouping by category shows nothing for old meetings because the app never guesses a category. Add **Suggest categories** (on request, for uncategorised meetings; plain rules from the title, length, number of speakers and opening words first, model optional), shown as suggestions to accept, never applied silently. Optional switch to suggest automatically after each meeting.
- B15. **Dynamic grouping.** Group the meeting list by any of: date, category, label, track, speaker, starred, chosen on the fly (and one level inside another), instead of the fixed date / category / off choices.
- B16. **Tracks screen redesign, and the name.** The Tracks page is hard to read and the word "track" is unclear. Rename candidates: Threads, Topics, Workstreams (decide with the maintainer; default "Threads" unless told otherwise). Clearer cards, the priority (Now / Next / Later) visible and settable on every card and page, one obvious primary action.
- B17. **Tracks tab in a meeting.** "Tracks this touched" leaves the Notes tab and gets its own tab next to Notes, Transcript and Goals.
- B18. **Chat: output types and actions.** Ask for a table, a list, an email draft, a summary, a status report; copy / save as a note / export; actions from chat such as "add this as an action to track X", "star this meeting", "set a category". Every action asks first and can be undone.
- B19. **A new DMG with all of the above**, built from `main` through the Release workflow (macos-cross), with the notes saying what was and was not tried on a real Mac.

- B21. Phone companion phase 3 (the phone's own copy and catching up after a long outage): designed in docs/design/phone-companion.md (slices P15-P18). In: P15 (frame sets, ledger), P16 (protocol, phone store, laptop receiver), P17 (the phone keeps its copy in five-minute files; a byte budget and, since 2026-12-31, a free-space check (the copy never leaves less than 1 GB free; the check uses the fs4 crate and built by the Android (with emulator) and iOS workflows on 2026-12-31, never run on a real phone); default behaviour is already "delete once the laptop confirmed", there is no switch to keep copies; the screen shows how much sound is kept, and confirmed frames are released every minute while connected), P18a (the laptop saves late frames to phone-audio/ before confirming them), P18b (a saved stretch of 10 s or more becomes a "Recovered from phone" meeting). Phase 3b (put a late stretch back into its meeting) is built, slices M1-M4 in docs/design/phone-companion.md, but never tried with a real phone; the "N minutes were added from the phone" line is in the notes panel since 2027-01-02 (mock UI only); a real kill-the-Wi-Fi test on a phone (nothing here has run on a real phone or network).
