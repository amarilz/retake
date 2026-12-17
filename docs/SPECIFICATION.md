# Retake Studio product specification

Retake Studio is an offline desktop recorder for scripted podcasts, voice-overs and narration. A narrator decides where each reading block ends. The recorder keeps every captured sample and exports a second WAV containing the takes the narrator kept.

This document defines the MVP. See the [architecture](ARCHITECTURE.md) for implementation choices and the [roadmap](ROADMAP.md) for delivery milestones.

## A recording in practice

1. Select the lavalier microphone, check the meter and listen to a short test.
2. Optionally enter a session name and select **Start Recording**. The first block opens immediately.
3. Read the introduction. Press **D** to keep it and open the next block.
4. Misread a sentence and press **S**. Take a breath, check the script and press **S** again to discard that preparation time.
5. Read the sentence again. Press **Stop**. The last take is kept automatically.
6. Import the clean WAV into an editor or review the join in **Sessions**.

The original WAV contains the introduction, mistake, preparation and final take. The clean WAV contains the introduction and final take. The two consecutive discards produce one join to review.

## Recording contract

A checkpoint confirms a block of any length, from a word to a paragraph. Only the start of the session and Stop create implicit boundaries. Silence, volume and the content of speech never confirm a block.

| Control | Default key | Effect |
| --- | --- | --- |
| Start Recording | Button only | Start capture and establish the initial boundary. |
| Checkpoint | D | Confirm the current take and open an empty block. |
| Retake | S | Discard the current take. Keep all confirmed blocks. |
| Extended Retake | A | Discard the current take and the most recently confirmed surviving block. |
| Pause / Resume | Space | Suspend or resume capture without moving the checkpoint. |
| Stop | Button only | Keep the current take, finalize the session and start export. |

- Each retake starts a fresh attempt at the current recording position. Recording continues unless already paused. Repeated extended retakes each remove one more confirmed block.
- Disable Checkpoint and Retake when no frames have arrived since the last boundary. Even one frame is enough. Disable Extended Retake when no confirmed block remains. Ignore disabled commands without changing counters.
- While paused, all otherwise valid commands remain available. No audio or elapsed recording time accumulates. A retake after resuming can discard audio from both sides of the pause.
- There is no Undo or Redo. Reread an accidentally discarded block. The RAW file remains available for external editing.

### Example of an extended retake

With confirmed blocks A, B and C and an open take D, the first extended retake leaves A and B. A second leaves A, discarding any intervening audio too. A normal retake instead would have discarded only D. Previously rejected takes never become audible again.

## Recorder

Launch into a resizable, dark desktop window with horizontal navigation for **Recorder**, **Sessions** and **Settings**. Disable navigation away from Recorder throughout recording and pause. Use a neutral charcoal palette, subtle borders, a large monospaced timer and prominent controls. Pair colors with labels or markers.

### Before recording

Show the selected input, live scrolling waveform, dBFS meter and clipping indicator without saving the live monitor. **Test Microphone** records a short temporary sample for playback. Remove it when the test ends and exclude it from history. A blank session name defaults to the local date and time.

Prefer mono, 48 kHz, 24-bit PCM WAV. Show the actual configuration when device capabilities require a fallback. The reference setup is a lavalier connected directly to the Mac audio jack.

### During recording

Show Ready, Recording, Paused, Stopped, Exporting or Error as appropriate. Use a red recording indicator. Keep the recent waveform separate from the full, proportional session timeline. Mark kept audio in green, discarded audio in red and checkpoints in amber. Show the current position. The timeline is informational.

| Display | Meaning |
| --- | --- |
| **Clean Audio** | Primary timer. Includes the open take and moves backwards on discard. |
| Total Duration | All captured audio, excluding time paused. |
| Discarded Audio | Duration of the union of discarded intervals. |
| Retakes | Count of successful normal and extended retake commands combined. |
| Current Block | Duration of the open attempt since the last checkpoint or retake. |

Shortcuts are local to the focused Recorder. Show the configured key on each corresponding button. Ignore text input, key auto-repeat and disabled actions. Execute distinct presses immediately, without debounce or long presses. On focus loss, continue recording, dim key hints and show **Shortcuts inactive** until focus returns.

Flash the activated button, update the timeline and statistics immediately and show a message in a fixed area for about two seconds, for example “Retake applied — 4.2 seconds discarded”. Do not play sounds.

### Interruptions

- **Close or quit** during an active session asks for confirmation. Continue capturing while the dialog is open unless already paused. **Continue Recording** dismisses it without changing state. **Stop and Save** finishes export before closing. On failure, stay open for recovery.
- **Input loss** pauses capture on detection and displays a warning. Never silently substitute the built-in microphone. Require manual resume after the selected input is restored.
- **Storage** shows estimated remaining recording time accounting for RAW and Clean. Warn before disk space or the WAV size limit runs out. Stop safely before the format limit. Never automatically delete sessions.
- **Unexpected exit** offers recovery on next launch. Keep all recoverable audio, including the open take, and honor durable discard decisions. Mark the session **Recovered** and allow export. A recovered or stopped session cannot resume recording.

## Files and export

A session is a self-contained directory under the configured recording root.

```text
2026-12-17_23-45_Why-I-switched-to-Rust/
├── Why-I-switched-to-Rust-raw.wav
├── Why-I-switched-to-Rust-clean.wav
└── session.json
```

Generate portable filenames and resolve collisions without overwriting existing sessions. Renaming changes only the metadata title. Use the updated title for subsequent manual export suggestions.

- Stop automatically generates Clean beside RAW. Manual export lets the user choose a filename and destination. Preserve the RAW sample rate, channel count and bit depth.
- Preserve silence and breathing in kept takes. Checkpoints alone never change audio. At retake joins, optimize cut positions locally and apply short fades. At pause joins, apply configurable short fade-out and fade-in without inserting silence. No automatic silence trimming, loudness normalization or compression.
- If nothing remains, retain RAW and metadata, show **No clean audio**, allow RAW playback and disable clean export.
- For an existing destination offer **Cancel**, **Keep Both** (numbered suffix) or **Replace**. Never replace the original recording.
- On failure retain the source and metadata, show **Export Failed** and offer **Open Folder**, **Choose Destination** and **Retry**. Do not retry automatically.

## Sessions and review

Scan the active recording root for session directories on opening Sessions. Show title, date, original and clean durations, retake count and status. Report damaged entries individually. Changing the root changes the visible library without moving files.

Allow opening the directory, renaming, re-exporting and playing RAW or Clean with play/pause, seek and volume. On Clean, distinguish retake and pause joins. **Previous**, **Next** and **Play** review one join and stop. **Review All** plays each preview in order. Show progress such as “Join 12 of 30”. Default to three seconds on each side, clipped to file boundaries. Review is read-only. Corrections belong in an external editor.

## Settings and scope

Persist input device, supported sample rate and channels, recording root, shortcut bindings, join fade duration and preview radius. Provide **Restore Defaults**. Display updated bindings on Recorder.

Target macOS first, with portable boundaries for Windows and Linux. Support typical 30-minute to two-hour sessions with one RAW WAV. All functionality works offline without accounts or external services. Exclude speech recognition, VAD, machine learning, script alignment, teleprompters, global shortcuts, compact windows, always-on-top mode and timeline editing.
