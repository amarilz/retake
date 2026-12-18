# Key click margin

## Intent

Pressing D, S, A or Space while recording is audible in the RAW. Measured on a real
session, the click starts 15–20 ms before the frame at which Retake receives the key
event, peaks between −20 and 0 dBFS and decays within about 10 ms. A release click can
follow 30 ms later. The Clean WAV therefore keeps clicks right before and after joins,
and in the middle of the audio at checkpoints without a cut.

## Goals

- Remove key clicks around joins and checkpoints in the rendered Clean WAV.
- Use fixed values, like the 10 ms join fade and the 3 s review radius. No settings.
- Keep the RAW unchanged and keep existing Clean files valid.

## Non-goals

- Detecting clicks automatically.
- Changing live recorder figures (Clean duration, discarded audio), which stay based on
  takes. They can differ from the rendered Clean by about 0.1 s per join.

## Approaches

| Approach | Trade-off |
| --- | --- |
| Fixed margin at cuts and attenuation at checkpoints | Deterministic and testable; drops up to 50 ms of speech if the reader talks up to the key press |
| Automatic transient detection | Removes less audio; heuristic, can confuse plosives with clicks |
| Latency compensation only | Smallest change; misses decay, release clicks and checkpoints without a cut |

The user chose the fixed margin with checkpoint attenuation.

## Design

- `KEY_MARGIN_MS = 50` in `render.rs`, persisted as `margin_ms` in the Clean render next to `fade_ms`.
- Every kept run loses 50 ms at each edge created by a key press: retake, previous, a
  checkpoint followed by a cut, pause and resume. The recording start and end stay. The
  join fade applies at the new edge. Runs shorter than both margins are dropped and
  their neighbours join.
- Checkpoints strictly inside a kept run are attenuated: gain 0 from 50 ms before to 50
  ms after the press, with 5 ms linear ramps inside the window. Duration is unchanged.
- A join's `retake` flag is set when a rejected span lies between the original runs and
  `pause` when a pause boundary does, as before.
- The join review shows the full removed RAW interval, margins included, for retake joins.
  Pause-only joins still show no skipped excerpt.
- Session list, Clean playback and review rebuild the plan from the saved `fade_ms` and
  `margin_ms` (missing means 0), so Clean files exported before this change stay valid.
- New exports, including a manual export of an older session, use the current margin.

## Left to the builder

Internal structure of the plan and helper names.
