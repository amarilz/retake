# Retake Studio delivery roadmap

Build an executable macOS application in increments. The [product specification](SPECIFICATION.md) defines behavior and the [architecture](ARCHITECTURE.md) defines ownership and invariants. Milestones below describe planned work.

## Delivery rules

Each milestone can contain several features. For each feature, commit the implementation, tests and relevant documentation together on `develop`. Use English Conventional Commits with a focused scope. Leave promotion to `main` and pull requests to the maintainer.

Run relevant unit, integration and interaction tests before each commit. Check formatting, lint, types and builds for the affected components. Record hardware checks separately. Keep the README current as commands become available. Every milestone should leave the application runnable.

## 1. Workspace and desktop shell

Create the two-crate Cargo workspace and the Tauri 2, React, TypeScript and Vite application. Verify compatible dependency versions, macOS build prerequisites and microphone permission configuration. Commit lockfiles and document the verified toolchain.

**Exit check.** Launch the desktop window locally. Test a frontend-to-Rust round trip and run core tests without building Tauri. Confirm the bundled app launches offline.

## 2. Recorder design and interaction

Build the resizable dark interface, horizontal navigation, optional title, timer, four secondary statistics, controls and separate Canvas views. Use deterministic fixtures until live capture is connected.

**Exit check.** Test focus loss, text entry, key repeat, fast distinct presses, disabled controls and navigation lock. Verify visible key hints, action feedback and readable layouts at different window sizes.

## 3. Input monitoring and microphone test

Enumerate inputs, negotiate formats and connect CPAL, ringbuf, meters and waveform aggregation. Add temporary test recording and playback.

**Exit check.** Test silence, known amplitudes, clipping, channel alignment, unsupported preferences and test cleanup. On the Mac, verify microphone permission, actual lavalier routing and audible playback. Monitoring alone creates no session.

## 4. Durable RAW recording

Create unique session directories, stream WAV data, persist initial metadata and implement pause, resume, stop and quit protection. Detect buffer overflow and input loss from the first recording implementation.

**Exit check.** Use synthetic mono and stereo streams to verify exact frame counts, pause exclusion and finalization. Simulate a slow writer and disconnect. Verify closing the dialog preserves the prior capture state.

## 5. Manual checkpoints and retakes

Implement ordered frame-stamped commands, confirmed blocks, rejection ranges, counters and the full timeline. Wire the local controls to the core.

**Exit check.** Automate the regression example in the architecture document. Cover empty attempts, one-frame blocks, same-frame actions during pause, worker delay, repeated extended retakes down to the initial boundary and automatic confirmation on Stop. Verify RAW remains unchanged.

## 6. Automatic Clean WAV export

Render kept ranges, short fades and the join map. Handle no retained audio, conflicts, alternative destinations and retry. Complete the Stop and Save flow.

**Exit check.** Compare sample data with expected fixtures for no cuts, adjacent cuts, prefix and suffix removal, pause joins and short stereo blocks. Verify format preservation, source protection and safe failure when storage runs out.

## 7. Sessions and manual export

Scan the active root, show metadata and status, open folders, rename titles and re-export. Support moved sessions and isolate malformed entries.

**Exit check.** Restore a copied session under a different root. Verify that renaming leaves paths intact. Test Cancel, Keep Both and Replace, including a destination that aliases RAW.

## 8. Playback and join review

Add RAW and Clean playback, seek, volume, single-join navigation and Review All. Distinguish pause joins from retake joins.

**Exit check.** Test preview bounds near both ends, zero joins, merged discards, sequential playback and stopping review. Listen to a real recording to check transition quality.

## 9. Settings and customization

Expose device and format choices, recording directory, shortcut bindings, fade duration, preview radius and Restore Defaults. Persist preferences across launches.

**Exit check.** Test preference round trips, unavailable devices, duplicate bindings and updated button hints. Verify changing the root refreshes history without moving files.

## 10. Recovery and release validation

Complete crash recovery, capacity warnings, WAV limit protection and device restoration. Calibrate fades and validate end-to-end performance on the reference Mac.

**Exit check.** Interrupt capture and export at controlled points. Recover complete frames, saved retakes and the unfinished take. Test stale headers, truncated metadata, disk pressure and manual resume after reattachment. Run a two-hour recording and verify bounded audio buffering, responsive controls and valid outputs.

## MVP acceptance run

Record a scripted passage offline through the lavalier. Confirm a paragraph, reject two attempts, pause, resume and discard a mistakenly confirmed block with Extended Retake and reread it. Stop with an unconfirmed final line. Verify the RAW contains every captured attempt, Clean contains only the intended reading, and both files open in an external editor. Restart the app, review all joins, rename the session and export a second copy.

Record actual results and outstanding limitations before the maintainer opens a pull request. Windows and Linux release validation, additional export formats and timeline editing remain outside this MVP.
