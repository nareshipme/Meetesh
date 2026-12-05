# Using Meetesh from Claude and other AI apps

Meetesh can let an AI app on the same computer read your meetings and tracks of work (Settings > Other apps, off until you turn it on). It is **read-only**: it cannot start or stop recording, change a note or delete anything. The other app reads Meetesh **only when you ask it something**; nothing is sent anywhere on its own.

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

## Privacy

- Off by default; checked on every request, so turning it off takes effect at once.
- The text the other app reads is handled by that app and its provider under their own terms. Read what it does with it before turning this on for sensitive meetings.
- Meetesh itself sends nothing out because of this switch.

## Limits

- Tracks only exist once Meetesh has filed meetings (it needs a topic that comes up in two meetings, or a long stretch with action items). Quality on real meetings has not been verified yet; see [VERIFICATION.md](VERIFICATION.md).
- Owner, asker and due date on action items are planned, not built.
