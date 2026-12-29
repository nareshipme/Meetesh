# Using Meetesh from Claude and other AI apps

Meetesh can let an AI app on the same computer read your meetings and tracks of work (Settings > Other apps, off until you turn it on). There are three ways in: MCP, [a command](#without-mcp-the-meetesh-command) and [a local web address](#without-mcp-the-local-web-address). It is **read-only**: it cannot start or stop recording, change a note or delete anything. The other app reads Meetesh **only when you ask it something**; nothing is sent anywhere on its own.

## What it can read

| Tool | Gives |
|------|-------|
| `list_meetings`, `search_meetings`, `get_meeting` | meetings, search (optionally limited to one track), notes and transcript |
| `get_live_meeting` | the meeting being recorded now, with its latest lines |
| `list_tracks` | your tracks of work, with meeting and open-action counts and a one-line summary |
| `get_track` | one track by id or part of its name: where it stands, open actions, and excerpts from the meetings that touched it, newest first |
| `open_actions` | every open action item, grouped by track, with the meeting each came from |

## Prompts to try

- "What is the status of the Acme contract? Check my Meetesh tracks."
- "What is still open across my tracks? What looks most urgent?"
- "What did we agree about the signing date in the last meeting on Acme?"
- "Draft a short status update for my manager from my Meetesh tracks."

## Together with Teams, Outlook and Confluence

If the AI app is also connected to Teams, Outlook or Confluence, one question can use all of them: "Combine my Meetesh notes on Acme with the latest Outlook thread with Priya and the Confluence page, and tell me where we are." Meetesh only provides the meeting side. What the other connectors can see is decided by those connectors and your company, not by Meetesh.

## Without MCP: the `meetesh` command

The app's own program answers commands, so any AI agent that can run commands on your computer can use it. Copy the
text under Settings > Other apps > Command and paste it into the agent; it contains the right path. Meetesh does not
have to be open.

```
$ meetesh search pricing
12 | Acme renewal call
    we can hold the pricing until March

$ meetesh show 12
```

`meetesh help` lists the commands: `meetings`, `search`, `show`, `live`, `threads`, `thread`, `actions`. The Linux
package puts `meetesh` on your path. On a Mac, use the full path
(`/Applications/Meetesh.app/Contents/MacOS/meetesh meetings`) or make a short one:
`sudo ln -s /Applications/Meetesh.app/Contents/MacOS/meetesh /usr/local/bin/meetesh`. On Windows, in PowerShell:
`& "<path>\meetesh.exe" meetings | Out-String`.

## Without MCP: the local web address

For scripts and agents that can make web requests. It has its own switch (Settings > Other apps > Turn on web
address), and works while Meetesh is open.

```
curl -H "Authorization: Bearer <key>" "http://127.0.0.1:47891/v1/search?q=pricing"
```

| Address | Gives |
|---------|-------|
| `/v1/meetings?limit=20`, `/v1/meetings/<id>` | meetings, and one with notes and transcript |
| `/v1/search?q=<words>` (`&thread=<id>`) | search |
| `/v1/live?lines=40` | the meeting being recorded now |
| `/v1/threads`, `/v1/threads/<id>`, `/v1/thread?name=<part>` | threads of work, and one of them |
| `/v1/actions` (`?thread=<id>`) | open action items |

Answers are plain text. 401 means a missing or wrong key, 403 that reading is switched off, 404 not found. It listens
on this computer only, so an AI agent that runs in the cloud cannot reach it. "Make a new key" stops the old one.

## Privacy

- Off by default; checked on every request, so turning it off takes effect at once.
- The text the other app reads is handled by that app and its provider under their own terms. Read what it does with it before turning this on for sensitive meetings.
- Meetesh itself sends nothing out because of this switch.

## Limits

- Tracks only exist once Meetesh has filed meetings (it needs a topic that comes up in two meetings, or a long stretch with action items). Quality on real meetings has not been verified yet; see [VERIFICATION.md](VERIFICATION.md).
- Owner, asker and due date on action items are planned, not built.
