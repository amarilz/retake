# Retake Studio architecture

The [roadmap](ROADMAP.md) tracks validation of these constraints. See the [specification](SPECIFICATION.md) for user-facing behavior.

## Interrupted sessions

1. On startup, identify unfinished sessions. During recovery, inspect the WAV format and payload. Header lengths can be stale. Preserve the interrupted source during repair.
2. Recover only complete interleaved frames. Use unsigned 64-bit frame positions and half-open RAW ranges `[start, end)`. Reconcile saved decisions against the recovered frame count and report invalid or missing decisions. Never infer lost retakes.
3. Treat recoverable trailing audio as an open take and finalize it. Persist the recovered session atomically before export. An export failure must leave the recovered RAW usable.

## Device restoration

Verify device identity and format compatibility in `retake-core` before resuming an interrupted input stream. Require an explicit resume action.

## Capacity and validation

Estimate remaining time from bytes per frame, sample rate, free disk space, pending Clean output and remaining WAV capacity. Reserve space for finalization and check the destination volume separately on manual export.

Keep capture, playback and export buffers bounded during the two-hour run. Test abrupt termination and storage failures with synthetic streams and temporary directories. Validate microphone routing, jack removal, reconnection and audible transitions separately on the reference Mac.
