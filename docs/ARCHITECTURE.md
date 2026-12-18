# Retake Studio architecture

These constraints apply to the remaining work in the [roadmap](ROADMAP.md). See the [specification](SPECIFICATION.md) for user-facing behavior.

## Preferences

Keep application preferences separate from session metadata. Use the same recording root for capture and library scans. Resolve session files relative to their directory so archives remain portable.

Keep device negotiation and format validation in `retake-core`. Store the effective WAV format separately from the input sample representation. Verify device identity and format compatibility before resuming capture.

Use one set of bindings for keyboard dispatch and button hints. Keep the fade settings and join map associated with each render so later preference changes do not alter the interpretation of saved edits.

## Interrupted sessions

1. On startup, identify unfinished sessions and inspect the WAV format and payload. Header lengths can be stale. Preserve the interrupted source during repair.
2. Recover only complete interleaved frames. Use unsigned 64-bit frame positions and half-open RAW ranges `[start, end)`. Reconcile saved decisions against the recovered frame count and report invalid or missing decisions. Never infer lost retakes.
3. Treat recoverable trailing audio as an open take and finalize it. Persist the recovered session atomically before export. An export failure must leave the recovered RAW usable.

## Capacity and validation

Estimate remaining time from bytes per frame, sample rate, free disk space, pending Clean output and remaining WAV capacity. Reserve space for finalization and check the destination volume separately on manual export.

Keep capture, playback and export buffers bounded during the two-hour run. Test abrupt termination and storage failures with synthetic streams and temporary directories. Validate microphone routing, jack removal, reconnection and audible transitions separately on the reference Mac.
