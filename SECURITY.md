# Security

## Reporting a problem

Please report a security problem **privately**: use GitHub's "Report a vulnerability" (Security tab of this
repository), not a public issue. Include what you did, what happened and what version you used. You will get
an answer; this is a small project, so please allow a few days.

## What matters most here

Meetesh handles recordings of conversations, so the things that count are:

- **Audio and transcripts must not leave the device** unless the user turned on online meeting notes (then only
  transcript text goes to the provider they chose, never audio).
- **The API key** for online notes lives in the operating system's keychain only and is sent only to the
  configured provider over `https://` (plain `http://` is accepted for this computer only).
- **Logs** must never contain audio, transcripts or notes.
- **Downloads** (models) are checked against fixed checksums.
- **No elevated privileges.** The app never asks for administrator rights and never runs with them; it installs nothing system-wide. Any such prompt comes from the operating system (see docs/INSTALL.md, "Administrator rights"). A change that needs elevation would need a very good reason and a prominent explanation.

If you find a way around any of these, that is a security problem.

## Supported versions

Only the latest release.

## Voice fingerprints (People)

People (Settings > People) is on by default but inert until you install the voice fingerprint model and name a speaker; you can turn it off at any time. When it is active, Meetesh stores a numeric voice fingerprint for each person you choose to remember, and per-meeting fingerprints so later meetings can be matched after the audio is deleted. This is biometric data. It is made and kept on this computer in the meetings database, never sent anywhere, and never used to name someone without your click. Deleting a meeting removes that meeting's own fingerprints, but a fingerprint already added to a remembered person stays with that person until you forget them; Settings > People deletes one person or everything.

## Letting other apps read meetings (MCP)

Off by default. When you turn it on (Settings > Other apps), `Meetesh --mcp` answers read-only requests from any program on this computer that runs it, for your meeting list, notes, transcripts, search and the meeting being recorded. It opens the database read-only, checks the switch on every request, and has no tools that record, stop, change or delete. Meetesh itself sends nothing anywhere; the AI app you connect decides what happens to what it reads. Other users of the same computer cannot read it unless they can read your files.

The `meetesh` command (`meetesh meetings`, ...) gives the same answers under the same switch.

The local web API has a second switch, off by default. While on, and while Meetesh is open, it listens on `127.0.0.1:47891` (not on the network) and answers only GET requests that carry the access key. Requests whose `Host` is not this computer are refused, so a web page cannot reach it through a DNS trick, and no CORS headers are sent. The connection is plain HTTP, which does not leave the computer. The key is kept in Meetesh's database, next to the meetings it protects; "Make a new key" replaces it.
