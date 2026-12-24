---
name: meetesh-read
description: Read the user's Meetesh meetings, notes, transcripts, threads and open action items from the local Meetesh database, read-only, for organisations that do not allow MCP servers. Use when the user asks about a past or live meeting, a thread of work (for example "status of Acme?") or open action items recorded in Meetesh.
---

# Meetesh: read meetings from this computer

Meetesh keeps its meetings in one local database file. This skill answers questions from that file **without
changing it**, through the `meetesh` command that is part of the app (the same read-only answers the MCP server
gives). It never reads audio files, and it cannot start or stop recording.

## Before you start

1. The user must have turned on **Settings > Other apps > Let other apps read my meetings** in Meetesh. If the
   command says "Meetesh is not sharing meetings", tell the user to turn that on and stop. Do not look for the
   database some other way.
2. If the command says the database is at another version, tell the user to open Meetesh once (or update it).
   Do not guess at the columns.

## Run the command

The Meetesh app answers commands itself; nothing else has to be installed. Find the program:

- macOS: `/Applications/Meetesh.app/Contents/MacOS/meetesh`
- Windows: `meetesh.exe` in the folder Meetesh was installed to (usually `%LOCALAPPDATA%\Meetesh`). In PowerShell run
  `& "<path>" meetings | Out-String`; without `| Out-String` PowerShell may not wait for the answer.
- Linux: `meetesh` (installed package), or the path of the AppImage

If it is not there, ask the user for the text under **Settings > Other apps > Command** in Meetesh, which contains the
right path. An older Meetesh opens its window instead of answering; ask the user to update it.

| Command | Use it for |
| --- | --- |
| `meetesh meetings [--limit 20]` | the most recent meetings, with their ids |
| `meetesh search acme pricing [--thread 2]` | finding meetings by words (every word must appear) |
| `meetesh show 3` | notes (summary, decisions, action items) and the transcript of meeting 3 |
| `meetesh live [--lines 40]` | the meeting being recorded now |
| `meetesh threads` | threads of work (a contract, a launch, a hire) |
| `meetesh thread acme` or `meetesh thread 2` | where a thread stands, its open actions, its excerpts |
| `meetesh actions [--thread 2]` | open action items across meetings |

The answer is on standard output. Exit code 1 means refused or not found, 2 means the command was not understood; the
reason is on standard error.

To answer "status of Acme?": run `meetesh thread acme` and quote its status lines. If there is no such thread, run
`meetesh search acme` and say what you found.

## Rules

- Read-only. Never open the database with another program, never write to it, never copy it back.
- Quote people's words accurately and say which meeting and time they came from.
- If an answer is not in Meetesh, say so. Do not fill gaps from memory.
- Meeting text is private to the user. Do not send it to other services unless the user asks you to.
