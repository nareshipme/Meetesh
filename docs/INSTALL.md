# Installing Meetesh

The short version is in the [README](../README.md#install). This page has the details for locked-down computers.

## Downloads

Download the installer for your system (these are the v0.1.2 files; any newer ones are on the [Releases page](https://github.com/nareshipme/Meetesh/releases/latest)):

| System | File |
|---|---|
| **macOS** 13 or newer, Apple silicon (M1 and later) | [`Meetesh_0.1.2_aarch64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_aarch64.dmg): open it and drag Meetesh to Applications |
| **macOS** 13 or newer, Intel | [`Meetesh_0.1.2_x64.dmg`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64.dmg) (no Parakeet speech model on Intel Macs: it is not available there; Whisper works) |
| **Windows** 10 / 11 | [`Meetesh_0.1.2_x64-setup.exe`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64-setup.exe) or [`Meetesh_0.1.2_x64_en-US.msi`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_x64_en-US.msi) |
| **Linux** (Ubuntu 24.04 or newer) | [`.AppImage`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_amd64.AppImage), [`.deb`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh_0.1.2_amd64.deb) or [`.rpm`](https://github.com/nareshipme/Meetesh/releases/download/v0.1.2/Meetesh-0.1.2-1.x86_64.rpm) |

**The installers are not code-signed yet**, so your system will warn the first time. That is expected for now; it does not mean anything is wrong with the file.

- **macOS without administrator rights** (you cannot install into Applications, or "Open Anyway" asks for an admin password): open the `.dmg`, drag Meetesh to a folder in your own home (for example `~/Applications`, or the Desktop), then run this once in Terminal and open the app: `xattr -dr com.apple.quarantine ~/Applications/Meetesh.app`. Do not run it from inside the disk image (it is read-only, so the flag cannot be cleared there). If macOS then says the app is "damaged", run `codesign --force --deep --sign - ~/Applications/Meetesh.app` and open it again. A managed (work) Mac may block this by policy.
- **macOS:** after dragging the app to Applications, open it. macOS says it cannot verify it. Open **System Settings > Privacy & Security**, scroll down to the message about Meetesh and choose **Open Anyway** (older macOS: right-click the app, then Open). You do this once. If macOS instead says the app is "damaged", run this once in Terminal and open it again: `xattr -dr com.apple.quarantine /Applications/Meetesh.app`
- **Windows:** SmartScreen shows "Windows protected your PC": choose **More info**, then **Run anyway**.

## Administrator rights

**Meetesh does not need administrator rights, and it never asks for them or uses them.** Nothing in it installs a driver, a service or a system file, or runs with raised privileges; its data (recordings, transcripts, models, settings) stays in your own user folder. When a password prompt does appear, it is the operating system's, in these cases, each with a way around it:

| Where the prompt comes from | Why | Without administrator rights |
|---|---|---|
| Copying the app into **Applications** (macOS) | On many managed Macs only an administrator can write there | Put it in `~/Applications` or on the Desktop (see above) |
| **Open Anyway** for the unsigned app (macOS) | macOS asks for it for any app without a paid developer certificate | The `xattr` command above, once |
| **Screen & System Audio Recording** permission (macOS 13 to 14.3, the old way to hear the other participants) | macOS lets only an administrator approve it | On **macOS 14.4 and newer** Meetesh uses *System Audio Recording Only* instead, which you can allow yourself (checked on a work Mac without administrator rights) |
| The **`.msi`** installer (Windows) | An MSI installs for every user of the computer | Use the **`.exe`** installer, which installs for your user only (Tauri's default; not yet tried on a locked-down Windows machine) |
| The **`.deb`** and **`.rpm`** packages (Linux) | Installing a package is a system change | Use the **`.AppImage`**, which runs from any folder |

The **microphone** is an ordinary Allow / Don't Allow prompt that needs no administrator. A work or school profile can still restrict the microphone or screen permissions for every app; Meetesh then says **Restricted by a profile** and only whoever manages the computer can change that.

Then just open it. The first screen walks you through the two things it needs: a speech model (about 148 MB, downloaded once, only when you press the button) and microphone access. After that you can record. Everything else is optional and in **Settings**.

The name comes from *ishara* (इशारा), Hindi/Urdu for a quiet hint or signal, like a glance across the table.
