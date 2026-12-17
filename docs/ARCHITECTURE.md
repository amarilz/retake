# Retake Studio architecture

This is the target design for the [MVP](SPECIFICATION.md). The [roadmap](ROADMAP.md) defines when each part becomes operational. Dependency versions and device behavior need validation during implementation.

## Ownership

Use a Cargo workspace with two crates and a separately built frontend.

| Location | Responsibility |
| --- | --- |
| `crates/retake-core` | Rust library for device capture, frame accounting, session transitions, WAV I/O, export, playback and recovery. No Tauri or UI dependencies. |
| `src-tauri` | `retake-desktop` binary. Own the core service, Tauri 2 commands and events, native dialogs, permissions and window lifecycle. |
| `src` | React and TypeScript built with Vite. Tailwind CSS and Lucide for controls, Canvas for audio displays, local keyboard events for shortcuts. |

Rust owns recording state. The frontend submits intents and renders acknowledged snapshots. Use the same command path for keyboard and button events. Keep platform-specific device and filesystem behavior behind narrow interfaces. Bundle assets locally.

## Capture and ordering

```text
CPAL callback -> preallocated ringbuf -> audio worker -> RAW WAV (hound)
                                             |       -> meter and min/max envelopes
Local controls -> ordered frame-stamped commands      -> session state -> session.json
                                                              |
                                                        Tauri events -> UI
```

1. Enumerate inputs and negotiate a supported stream. Prefer the requested configuration. Record the effective WAV format separately from the input sample representation. Validate channel routing with the actual lavalier.
2. Transfer complete interleaved frames into a bounded buffer. Publish the captured frame cursor after each successful enqueue. Avoid blocking, allocations, disk access, logging, UI updates and expensive DSP in the callback.
3. At command receipt, snapshot the published cursor and assign a sequence number. Serialize control actions. Apply them at the captured frame boundary, even when the worker is behind. Use sequence order for equal positions. Never substitute UI elapsed time or the disk writer position.
4. Drain frames progressively to disk. Calculate RMS in short windows, convert to dBFS with a finite floor and track peaks for clipping. Aggregate min/max values for the scrolling display. Resolution and update frequency must be independent of callback frequency. Metering never decides take boundaries.
5. On pause, close the capture gate and drain accepted frames before acknowledging the final position. Resume only with a compatible stream. Record a pause boundary when capture resumes. Stop drains pending frames before finalization.
6. On overflow, writer failure or device loss, surface the problem and preserve the contiguous valid prefix. Never present missing frames as continuous audio. Pause on input loss. Verify device identity and format before manual resume.

Use bounded buffers for playback, capture and export. Keep recent waveform data in a fixed window. The overview needs interval metadata, not waveform samples for the entire recording.

## Session model

Use unsigned 64-bit frame indices and half-open ranges `[start, end)`. One frame contains one sample per channel. Convert durations to seconds only for presentation. For a stereo buffer, frame 10 starts at interleaved sample index 20.

Keep these fields in the session model, serialized with Serde and serde_json.

| Field | Role |
| --- | --- |
| Schema version, ID, title, created time | Stable identity and display metadata |
| Format, relative file paths, saved frame count | Storage and recovery |
| Confirmed blocks | Ordered stack of retained, nonempty RAW intervals |
| Attempt start | First frame of the open attempt |
| Rejected ranges | Canonical sorted union of discarded RAW intervals |
| Pause boundaries | Discontinuities in captured audio |
| Retake count | Successful discard commands, independent of merged range count |
| Session status, render settings, join map | Recovery, reproducible export and Clean review |

Rejected ranges alone determine what to exclude. The stack supports backward navigation. Do not maintain a second accepted/rejected flag per segment. Derive checkpoint markers from surviving confirmations. The initial boundary at zero cannot be popped.

### Transitions at frame n

Start with an empty stack, no exclusions and attempt start at zero.

| Command | Preconditions and effects |
| --- | --- |
| Checkpoint | If the attempt is nonempty, push `[attempt_start, n)` and advance the start to n. |
| Retake | If nonempty, reject `[attempt_start, n)`, advance the start to n and increment the count. |
| Extended Retake | If the stack is nonempty, pop the last block and reject `[popped.start, n)`. Advance the start to n and increment once. |
| Pause / Resume | Preserve the stack and attempt start. No frames accrue while paused. |
| Stop | Confirm any nonempty attempt, finalize RAW and persist the session before export. |

Merge adjacent and overlapping exclusions. Discarded frames equal the sum of merged lengths. Clean frames equal total minus discarded frames. Current block length equals n minus attempt start while active.

**Regression example.** Confirm at frames 100 and 200. Retake at 230 and 260. Extended Retake at 280 removes the second confirmed block. The union is now `[100, 280)`, the count is three and Clean contains 100 frames. Stop at 320 keeps a further 40 frames. The single join is at Clean frame 100.

## Export and review

Stream the complement of the rejected ranges in source order. Copy unchanged audio outside join windows. A discarded prefix or suffix alone creates no internal join. If no frames survive, skip the output and record the empty result.

For each internal cut, inspect a bounded neighborhood on the retained sides for a low-amplitude transition. Preserve retained duration and exclude rejected samples. Use short fades with shared boundaries across channels. Start with a configurable 5–10 ms fade and clamp it to available material. Validate the exact transition algorithm by listening to real recordings. Pause joins use fades without inserted silence. Never process ordinary checkpoint boundaries.

Translate each surviving boundary into Clean coordinates by counting emitted frames. Ignore pauses inside discarded material. Coalesce coincident joins into one preview and preserve the reason labels. Store the join map with the corresponding render. Review uses this map, never raw timestamps. Clamp every preview to the actual WAV length.

Write to a temporary file beside the destination, finalize and validate it, then publish it according to the conflict choice. Protect RAW and session metadata, including aliases to the same file. On failure retain the last valid output and allow explicit retry. Keep the canonical session export distinct from user-selected copies.

## Persistence and failure handling

- Create a unique directory before starting capture. Use relative paths inside the session so an archived directory can be restored. Keep application preferences separate from session data. No library database is required.
- Periodically flush audio, then write a versioned metadata snapshot via a temporary sibling and atomic replacement. Persist edits promptly. Never advertise more durable frames than the audio file can supply.
- On startup identify unfinalized sessions. Validate the format and payload, including stale WAV header lengths. Recover only complete frames. Preserve the interrupted source during repair. Reconcile metadata against the recovered frame count and report invalid or missing decisions. Keep recoverable trailing audio as an open take and finalize it. Never guess lost retakes.
- Estimate capacity from bytes per frame, sample rate, free space, pending Clean output and remaining WAV capacity. Reserve room for finalization and warn early. Check the destination volume separately on manual export.
- Keep capture state separate from export outcome. A failed export must never invalidate a finalized RAW. A failed close-time export returns control to the recovery dialog.

## Validation boundaries

Inject deterministic frame streams and control events into core tests. Use temporary session directories and compare RAW bytes before and after edits, review and export. Simulate lag, same-frame commands, storage failure, overflow and abrupt termination. Validate native permissions, jack removal, input routing and audible transitions on macOS separately. Hardware behavior cannot be established by synthetic tests alone.
