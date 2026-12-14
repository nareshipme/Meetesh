# Plan: week of 14 December 2026

Requested by the maintainer. More items will be added during the week; they go in "Added during the week" at the bottom.
Order is chosen so each day ends with something mergeable (draft PR, green CI, merge) and nothing depends on a later day.

## What the code does today (checked before planning)

- Tracks are found **automatically** after every meeting from the transcript (`crates/meetesh-core/src/tracks/`); names are
  cut short from the text. There is no way to create a track by hand and no way to pull in relevant meetings on request.
- Track **Remove** exists, but only inside a track's detail view on the Tracks page (`TracksView.tsx`), with an undo. It is
  not on the list, on Home, or in a meeting, and there is no selection. The maintainer could not find or use it, which counts as a bug.
- Meetings: rename and delete exist (one at a time). No star, no label, no category, no multi-select.
- Search (FTS5) exists and hints already use earlier meetings (`assist/memory.rs`), but there is no chat: nothing you can ask
  a free question, during or after a meeting.
- Actions: mark done exists; no edit text, no delete, no multi-select.

## Decisions needed (my recommendation first; I will build the recommendation unless told otherwise)

1. **Automatic tracks when a meeting ends**: recommend **off by default**, replaced by an **"Find tracks"** button (per meeting and
   on the Tracks page). Existing tracks stay. A setting turns the automatic pass back on.
2. **Chat answers come from the local notes model** (Gemma, offline) by default; the online notes provider only if the person
   already enabled it and picks it for chat. Chat never sends anything out unless that is already on.
3. **Categories**: a fixed starter list (Stand-up, 1:1, Planning, Review, Customer, Interview, Other) that you can add to and rename;
   one category per meeting. **Stars** and free **labels** (several per meeting) are separate things.

## Day 1 (Mon): removing things works everywhere. Fix first, because it is a bug

- Reproduce "cannot remove a track" in the mock UI and a real database; find out whether the button is hidden, failing, or undone
  by the next automatic pass (`clear_automatic_tracks` / `drop_empty_tracks` run again).
- Remove / rename on the **track list** and on the Home card (⋯ menu), with Undo toast (reuse `tracks_snapshot` / `tracks_restore`).
- A removed track must stay removed: remember it so the next pass does not recreate the same one (store the removed name and its segments).
- Action items: edit text, delete, owner and due date editable (core has `set_action_details`; add text edit and delete).
- Tests: core (delete stays deleted after a re-run), mock-UI check, TESTING/VERIFICATION entries.

## Day 2 (Tue): multi-select and bulk actions

- Selection mode on **Tracks** (select several: merge, remove, set priority/status), **Meetings** (remove, star, label, category)
  and **Action items** (mark done, delete, reassign track). One shared selection component, keyboard friendly.
- Bulk operations are one undo step. Confirmations name the count ("Remove 4 tracks?").
- Core: bulk functions in one transaction each, tested for all-or-nothing.

## Day 3 (Wed): meetings: stars, labels, categories

- Migration 18: `meetings.starred`, `meeting_labels`, `meetings.category`. Starter categories as in decision 3.
- Meetings list: star toggle, category chip, label chips, filter by star / category / label, "Starred" shortcut on Home. Set while
  recording or later. Search also matches labels and category.
- Optional later in the week, if the maintainer wants it: suggest a category from the title and first minutes (stand-up detection),
  always as a suggestion, never silently applied.
- Export and MCP show category, stars and labels.

## Day 4 (Thu): tracks on demand, made by hand, with real names

- **Find tracks** button replaces the automatic pass (decision 1). It runs the same extraction on one meeting or on all meetings
  without tracks, as a background job with progress, and can be cancelled.
- **Better names**: the notes model writes a title of 4 to 8 words and a one-line status for each track found (today's names are cut-off
  text). Measured with the track benchmark first; the old name is kept as fallback if the model is off or fails.
- **Add a track by hand**: a name, optional description. Then **Gather**: finds relevant meetings and passages (search plus the model
  reading the best passages), shows them as suggestions with the excerpt, and you accept or reject each. Nothing is attached
  without the click. Rejected passages are remembered so they are not offered again.
- Tests: core for gather (finds the right meeting in a scripted set, rejected stays rejected); naming checked on the benchmark transcripts.

## Day 5 (Fri): chat with Meetesh, live or later

- A **Chat** panel reachable everywhere (shortcut, and a tab inside a meeting). Question in, answer out with **source chips** that open
  the meeting at that moment (same chips as hints).
- It searches **all past meetings** (FTS5 plus tracks, notes and action items) and, **if a meeting is running, the live transcript so far**.
  Past-only, this-meeting-only, or both can be chosen; default both.
- Chat history is saved per meeting (or in one general thread) like the assist history, and can be cleared or deleted.
- Streaming answer, cancel, yields to live transcription like hints (existing background queue priority).
- Tests: core retrieval picks the right passages from a scripted set including a "live" meeting; a live latency check beside whisper
  as done for hints. Real quality with real meetings is **not** claimed until tried on the maintainer's data.

## Throughout

- Every PR: README, TESTING, CHANGELOG, docs/VERIFICATION updated; draft PR, green CI, merge. Screenshots when visual (real UI vs
  illustration stated). Never tag, release or change repo settings.
- Risks: shell (Tauri) code cannot be compiled here, so CI is the first compile; Day 1 may reveal that the removal bug is in the shell,
  not the UI; chat quality on a small local model may be weak, in which case the plan says so and offers the online provider as an option.
- Night shift continues in parallel on its own queue; it will not start any of the days above without them being merged in order.

## Added during the week

(empty: add items here)
