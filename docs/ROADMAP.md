# Retake Studio delivery roadmap

The [specification](SPECIFICATION.md) covers the remaining MVP requirements. See the [architecture](ARCHITECTURE.md) for implementation constraints and [project conventions](../AGENTS.md) for testing and commits.

## 9. Settings and customization

Expose device and format choices, recording directory, shortcut bindings, fade duration, preview radius and Restore Defaults. Persist preferences across launches.

**Exit check.** Test preference round trips, unavailable devices, duplicate bindings and updated button hints. Verify changing the root refreshes history without moving files.

## 10. Recovery and release validation

Complete crash recovery, capacity warnings, WAV limit protection and device restoration. Calibrate fades and validate end-to-end performance on the reference Mac.

**Exit check.** Interrupt capture and export at controlled points. Recover complete frames, saved retakes and the unfinished take. Test stale headers, truncated metadata, disk pressure and manual resume after reattachment. Run a two-hour recording and verify bounded audio buffering, responsive controls and valid outputs.

## MVP acceptance run

Record a scripted passage offline through the lavalier. Confirm a paragraph, reject two attempts, pause, resume and discard a mistakenly confirmed block with Extended Retake and reread it. Stop with an unconfirmed final line. Verify the RAW contains every captured attempt, Clean contains only the intended reading, and both files open in an external editor. Restart the app, listen to every retake and pause join for clicks or clipped speech, rename the session and export a second copy.

Record actual results and outstanding limitations before the maintainer opens a pull request. Windows and Linux release validation, additional export formats and timeline editing remain outside this MVP.
