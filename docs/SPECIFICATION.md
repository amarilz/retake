# Retake Studio product specification

This document covers the remaining MVP requirements. The [README](../README.md) describes how to use the current app. See the [roadmap](ROADMAP.md) for acceptance checks.

## Settings

Save preferences across launches and provide **Restore Defaults**.

| Preference | Expected behavior |
| --- | --- |
| Input and format | Remember the microphone, sample rate and channel count. Prefer mono, 48 kHz, 24-bit PCM WAV. Show the effective format and flag unavailable devices. |
| Recording folder | Use the selected folder for new sessions and refresh **Sessions** without moving existing recordings. |
| Shortcuts | Allow individual character keys and Space. Reject duplicate bindings and update the hints on Recorder buttons. Keep shortcuts local to the focused Recorder. |
| Join fades | Set the fade duration for retake and pause joins. Default to 7 ms per side and shorten fades where necessary. |
| Review radius | Set the preview duration on each side of a join. Default to three seconds and clip previews to the file boundaries. |

Restore the [default shortcuts](../README.md#recorder-shortcuts) and the default recording folder when resetting preferences. Leave saved sessions intact.

## Recovery and storage

- **Unexpected exit.** Offer recovery on the next launch. Keep recoverable audio, including the open take, and honor saved discard decisions. Mark the session **Recovered** and allow export. A recovered or stopped session cannot resume recording.
- **Storage.** Show estimated remaining recording time accounting for RAW and Clean. Warn before disk space or WAV capacity runs out. Stop safely before the format limit. Never automatically delete sessions.
- **Input restoration.** After a disconnect, wait for the selected device to return and require manual resume. Never silently substitute the built-in microphone.

## Release scope

Target macOS first, with portable boundaries for Windows and Linux. Support offline sessions of 30 minutes to two hours with one RAW WAV. The reference setup uses a lavalier connected directly to the Mac audio jack.

Speech recognition, voice activity detection, machine learning, script alignment, teleprompters, global shortcuts, compact windows, always-on-top mode and timeline editing are outside the MVP.
