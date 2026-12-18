# Linux support

## Intent

Retake has only been built and tested on macOS. Users on Ubuntu and other Linux
distributions should be able to install it from GitHub Releases and use every
feature that macOS offers.

## Goals

- Every feature that returns "requires macOS" today works on Linux: choosing the
  recording folder, saving the Clean WAV elsewhere and moving sessions to the Trash.
- The microphone list follows devices being connected and disconnected, so a paused
  session can resume after reconnecting the microphone.
- The Release workflow publishes x86_64 `.deb` and AppImage bundles with SHA-256
  checksums next to the macOS DMG.
- The README documents installing, running, testing and building on Linux.

## Non-goals

- ARM Linux, Flatpak, Snap and distribution repositories.
- Windows support.
- Changing the macOS behavior.

## Approaches

| Concern | Considered | Chosen |
| --- | --- | --- |
| Folder and save pickers | `tauri-plugin-dialog` (native GTK/portal dialog, new dependency); `zenity` subprocess (no dependency, not on every distribution) | `tauri-plugin-dialog` on Linux; macOS keeps `osascript` |
| Trash | `gio trash` subprocess (freedesktop Trash, no dependency); `trash` crate | `gio trash` |
| Device changes | Polling the cpal input list; udev or PulseAudio subscriptions | Polling every 2 s, emitting `audio-inputs-changed` only when the list changes |
| Packaging | `.deb` only; `.deb` and AppImage; Flatpak | `.deb` and AppImage built on `ubuntu-22.04` for an older glibc baseline |

The user approved these choices.

## Constraints

- Audio and session logic stays in `retake-core`, independent of Tauri.
- Each feature is committed separately with its tests, using Conventional Commits.
- Microphone routing and WebKitGTK playback need manual validation on Linux hardware.

## Left to the builder

Polling interval details, error messages and exact README wording.
