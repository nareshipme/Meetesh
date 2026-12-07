---
name: meetesh-read
description: Read the user's Meetesh meetings, notes, transcripts, tracks and open action items from the local Meetesh database, read-only, for organisations that do not allow MCP servers. Use when the user asks about a past or live meeting, a track of work (for example "status of Acme?") or open action items recorded in Meetesh.
---

# Meetesh: read meetings from this computer

Meetesh keeps its meetings in one local database file. This skill answers questions from that file **without
changing it**, through a small helper program that only runs read-only tools (the same ones the MCP server
offers). It never reads audio files, and it cannot start or stop recording.

## Before you start

1. The user must have turned on **Settings > Other apps > Let other apps read my meetings** in Meetesh. If the
   helper says "Meetesh is not sharing meetings", tell the user to turn that on and stop. Do not look for the
   database some other way.
2. If the helper says the database is at another version, tell the user to open Meetesh once (or update it).
   Do not guess at the columns.

## Find the database

- macOS: `~/Library/Application Support/Meetesh/meetesh.db`
- Windows: `%APPDATA%\Meetesh\meetesh.db`
- Linux: `~/.local/share/meetesh/meetesh.db`

Ask the user for the path if it is not there.

## Run the helper

From the Meetesh source folder (the repository containing `crates/meetesh-core`):

```bash
cargo run -q -p meetesh-core --example meetesh_read -- "<path to meetesh.db>" <tool> '<json arguments>'
```

Tools, with what they return:

| Tool | Arguments | Use it for |
| --- | --- | --- |
| `list_meetings` | `{"limit": 20}` | the most recent meetings |
| `search_meetings` | `{"query": "acme pricing"}`, optional `"track_id"` | finding meetings by words (every word must appear) |
| `get_meeting` | `{"id": 3}` | notes (summary, decisions, action items) and the transcript |
| `get_live_meeting` | `{"lines": 40}` | the meeting being recorded now |
| `list_tracks` | `{}` | tracks of work (a contract, a launch, a hire) |
| `get_track` | `{"name": "Acme"}` or `{"id": 2}` | where a track stands, its open actions, its excerpts |
| `open_actions` | `{}` or `{"track_id": 2}` | open action items across meetings |

To answer "status of Acme?": run `list_tracks`, then `get_track` for the matching track, and quote its status
lines. If there is no track, run `search_meetings` with the word and say what you found.

## Rules

- Read-only. Never open the database with another program, never write to it, never copy it back.
- Quote people's words accurately and say which meeting and time they came from.
- If an answer is not in Meetesh, say so. Do not fill gaps from memory.
- Meeting text is private to the user. Do not send it to other services unless the user asks you to.
