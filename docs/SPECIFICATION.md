# Retake Studio product specification

This document defines the reliability requirements and release scope. The [README](../README.md) describes how to use the current app. See the [roadmap](ROADMAP.md) for acceptance checks.

## Recovery and storage

- **Unexpected exit.** Offer recovery on the next launch. Keep recoverable audio, including the open take, and honor saved discard decisions. Mark the session **Recovered** and allow export. A recovered or stopped session cannot resume recording.
- **Storage.** Show estimated remaining recording time accounting for RAW and Clean. Warn before disk space or WAV capacity runs out. Stop safely before the format limit. Never automatically delete sessions.
- **Input restoration.** After a disconnect, wait for the selected device to return and require manual resume. Never silently substitute the built-in microphone.

## Release scope

Target macOS first, with portable boundaries for Windows and Linux. Support offline sessions of 30 minutes to two hours with one RAW WAV. The reference setup uses a lavalier connected directly to the Mac audio jack.

Speech recognition, voice activity detection, machine learning, script alignment, teleprompters, global shortcuts, compact windows, always-on-top mode and timeline editing are outside the MVP.
