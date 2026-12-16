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

### B2. Notes follow speaker names: done

Done in the PR that added `notes_with_old_speaker_names` (see CHANGELOG). Not done: noticing that a name was changed from one name to another, and using names inside action items only.

## Later

- B3. Connect Teams, Outlook and Confluence inside Meetesh (decide with the maintainer; Graph needs admin consent in many companies).
- B4. Phone companion, slices P4 to P9 (waiting for the decisions in `docs/design/phone-companion.md`).
- B5. Qwen3-ASR as a speech engine (task #54).
- B6. Voice agent spike, measurement (task #58; see `docs/bench/voice/README.md`).
- B7. Floating live-transcript widget: a small always-on-top window, popped out from the live screen, that shows the last few transcript lines over any app. Needs no new OS permission; needs a capability entry for the new window in `src-tauri/capabilities/default.json`. Off by default (Settings > Features), opacity and pin toggle, a hide button because it would show in a shared screen. To check on real machines: macOS full-screen apps and Spaces, Wayland (always-on-top is often ignored).
- B8. Filler sounds and speech disfluencies in transcripts (uh, um, hmm, false starts, repeated words, stutters, "you know"). Checked on 2026-12-16: the code does nothing about them today (nothing in `crates/` handles disfluencies; `GapFiller` in the audio pipeline is about silence, not speech). Whisper tends to drop fillers by itself and Parakeet keeps more of them, so the first step is to measure what each engine does with fillers on real or recorded speech (a small set of clips with the fillers marked by hand, counting kept, dropped and invented words). Then decide, per Settings choice: keep the verbatim transcript as it is and make a clean read-through view (fillers and repeats removed on display only, never in the stored text), and make sure notes, hints and search ignore fillers (they waste words and can match "um"). Possible extras: pauses shown as "..." when long, hesitation in "unsure" phrases kept for notes ("I think maybe"). Not started.
- B9. User profile / persona, written and edited by the user in Settings, stored locally, never inferred. Holds: name and nicknames (and how a transcript may spell them), role, company, team; current projects, customers, people, jargon and acronyms; how output should read (language, length, tone of hints, what to leave out). Uses, in order of payoff: (1) "Yours" on Home and action owner matching by name and nicknames (cheapest, testable with scripted meetings, no model risk); (2) hints (a short profile, about 100 tokens, so the small live model is not slowed); (3) notes and track summaries from the user's point of view with jargon spelled right; (4) names and acronyms passed to the speech model as hint words (measure per engine first); (5) Chat and Ask ("what did I commit to?"). Tracks: rank and show tracks by relevance to the profile (projects, customers, people and role words matching a track's name, description, excerpts and actions), so important ones come first on Home and the Tracks page and can be suggested for Now / Next. The user's own Now / Next / Later marks always win; relevance only orders and suggests, it never changes a priority. Risks to test: a profile pushing a model toward the wrong angle (compare with and without it), and what is sent to an online provider (only with online notes on; show it in Settings). Start with name, nicknames and "Yours"; then relevance of tracks; then notes and hints. Not started.
