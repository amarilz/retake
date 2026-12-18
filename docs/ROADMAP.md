# Retake Studio delivery roadmap

The [specification](SPECIFICATION.md) covers the remaining MVP requirements. See the [architecture](ARCHITECTURE.md) for implementation constraints and [project conventions](../AGENTS.md) for testing and commits.

## 10. Recovery and release validation

### Automated results on macOS

- Controlled interruptions verified recovery of complete frames and saved decisions, preservation of the interrupted source and survival of the previous Clean during replacement. Tests also cover stale headers, damaged metadata, capacity thresholds and device compatibility.
- The scripted synthetic session produced eight seconds of RAW and four seconds of Clean. All three join previews were readable. macOS `afinfo` accepted both files. Reopening, renaming and exporting again produced an identical Clean without changing RAW.
- Accelerated 48 kHz mono capture with 120 retakes produced 345,600,000 RAW frames (2 hours) and 339,840,000 Clean frames (1 hour 58 minutes). Peak resident memory of the test process was about 9 MiB. This measures the recording worker and export, excluding desktop UI and hardware.

Run the long test separately with about 2.1 GB of temporary storage.

```sh
cargo test --release --offline --locked -p retake-core --lib two_hour_recording -- --ignored --nocapture
```

### Remaining checks on the reference Mac

Only the built-in microphone was detected during validation. Verify lavalier routing, jack removal, reconnection and manual resume. Check control responsiveness and memory during a real-time two-hour session. Calibrate fades by ear using the acceptance run below.

## MVP acceptance run

Record a scripted passage offline through the lavalier. Confirm a paragraph, reject two attempts, pause, resume and discard a mistakenly confirmed block with Extended Retake and reread it. Stop with an unconfirmed final line. Verify the RAW contains every captured attempt, Clean contains only the intended reading, and both files open in an external editor. Restart the app, listen to every retake and pause join for clicks or clipped speech, rename the session and export a second copy.

Record actual results and outstanding limitations before the maintainer opens a pull request. Windows and Linux release validation, additional export formats and timeline editing remain outside this MVP.
