# Retake Studio

An offline desktop recorder for scripted narration. See the [specification](docs/SPECIFICATION.md), [architecture](docs/ARCHITECTURE.md) and [roadmap](docs/ROADMAP.md).

## Rust workspace

Use Rust 2024 edition with Cargo. The recording domain lives in `crates/retake-core`. The desktop entry point lives in `src-tauri`. Run the following from the repository root.

```sh
cargo test --locked -p retake-core
cargo tree --locked -p retake-core
```

The core test target builds independently of Tauri, Node.js and microphone hardware.

## Frontend

Install the locked Node dependencies and check the React shell.

```sh
npm ci
npm run lint
npm test
npm run build
```

The Vite server binds to 127.0.0.1:1420. The status indicator requires the Tauri bridge. A browser-only preview reports “Recorder unavailable”.

## Desktop app on macOS

**Try Controls** simulates recording without opening the microphone. Open **Settings** to configure recording, shortcuts and review.

Verified on Apple Silicon with macOS 27.2.1, Xcode 27.3 (macOS SDK 27.3), Rust and Cargo 1.100.0, Node.js 26.13.1 and npm 12.2.3. Install Xcode with its command line tools, Rust, Node.js and npm before building. Run `npm ci` once after cloning. The local Tauri CLI and Rust crate are locked to 2.13.1.

```sh
# Start the development window and its Vite server
npm run tauri -- dev

# Build and launch the standalone macOS application
npm run tauri -- build --bundles app
open "target/release/bundle/macos/Retake Studio.app"
```

The bundle embeds the frontend. It runs without a browser, development server or internet connection. The microphone purpose string is supplied by `src-tauri/Info.plist`.

### Rust checks

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

The desktop test exercises the registered IPC handler using Tauri's mock runtime. For a full smoke test, close the development server and launch the bundled app offline. Confirm that the status settles on **Ready** instead of **Connecting…** or **Recorder unavailable**.

### Settings

Choose **Save Settings** to apply changes across launches. Leaving the page discards unsaved edits. **Restore Defaults** immediately saves the defaults and leaves session files untouched.

- **Microphone** selects the preferred input. The default follows the system input. Select a supported rate and channel count under **Preferred format**. The app records 24-bit PCM and shows the negotiated format during monitoring and recording. If a saved microphone is missing, reconnect it and refresh or select another input. Selecting an input directly in Recorder overrides the preference for the current run.
- **Choose Folder** sets the location for future recordings and the Sessions library. Existing recordings stay in place. **Use Default** selects `~/Music/Retake Studio` on macOS.
- **Recorder shortcuts** accepts one unmodified character or Space per action. Focus a field and press the desired key. Each binding must be unique. The hints update after saving.
- **Join fade** sets the maximum fade per side in milliseconds (0–100, default 7) for new recordings. Existing renders retain their own settings. **Preview radius** sets the number of seconds on either side of a join (1–30, default 3).

### Check your microphone

1. Select the input in Recorder. Use the refresh button after connecting a device. Selecting a name alone does not open the microphone.
2. Choose **Monitor** to check the live waveform, RMS level in dBFS and peak clipping indicator. The display shows the negotiated sample rate, channel count and input format. The default preference is mono at 48 kHz. **Stop Monitoring** closes the input.
3. Choose **Test Microphone** and speak for five seconds. **Cancel** discards the test early. The input closes automatically before review.
4. Choose **Play Test** for one local playback or **Discard** to skip it. The clip is released when playback finishes or is stopped. Tests use an in-memory 16-bit PCM WAV at the negotiated rate and channel count. Neither mode creates files or adds a session to history.

macOS requests microphone access on first use. If access is denied, enable Retake Studio in System Settings → Privacy & Security → Microphone. Check the actual input name before testing an external microphone. The system may report a headset name for a jack input.

### Record a RAW session

Select a microphone, stop any input monitoring and enter an optional session name. **Start Recording** opens the selected device and creates a new session directory in the selected recording folder (by default `~/Music/Retake Studio` on macOS). Blank names use local date and time. The app adds a numeric suffix if the directory already exists.

- **Pause** or **Space** releases the microphone and drains accepted frames. **Resume** or **Space** reopens the same device with the original format. Time spent paused adds no silence.
- Input loss, a stalled input or buffer overflow pauses the session with a warning. Reconnect the original input, wait for the device and format check and resume manually, or choose **Stop** to keep the captured audio.
- **Stop** confirms the final open take, finalizes the interleaved 24-bit PCM WAV and displays its path. The RAW file retains every captured frame, including discarded takes.
- Closing the window or quitting while recording or paused asks for confirmation. **Continue Recording** leaves the current state unchanged. **Stop and Save** waits for export before quitting. If export fails, the app stays open.

The worker updates the WAV header and syncs audio before atomically replacing `session.json` approximately once a second and at state changes. Frame counts refer to complete multichannel frames.

### Recovery and recording limits

After an unexpected exit, choose **Review Recovery** at startup or open **Sessions**, then choose **Recover Session**. The app preserves the interrupted WAV, copies complete frames into a separate file and applies saved discard decisions. It keeps the unfinished take and marks the session **Recovered**. Buffered audio and decisions made since the last save may be lost. The app cannot reconstruct corrupt metadata. Recovery ends recording and starts Clean export. If export fails, retry from **Sessions**.

The time estimate accounts for the WAV limit, pending Clean output and a 16 MiB reserve. It assumes all future audio will be kept. The app checks roughly once a second, warns at five minutes remaining and stops at two seconds remaining. Sudden disk exhaustion can still interrupt writing.

### Recorder shortcuts

| Default key | Action |
| --- | --- |
| A | Discard the open take and the last confirmed block |
| S | Discard the open take |
| D | Confirm the open take |
| Space | Pause or resume |

These shortcuts work during recording and in **Try Controls** while the Recorder has focus, including while paused. Holding a key does not repeat the action. Press **A** repeatedly to discard one more confirmed block per press. **D** and **S** require at least one new frame. There is no undo.

**Clean Audio** includes the open attempt and excludes discarded ranges. The timeline shows kept audio in green, discarded audio in red and checkpoints in amber. Stop retains the final statistics. The clean duration matches the retained frame count.

Each accepted edit updates `session.json`. Schema version 2 stores confirmed blocks, merged rejected ranges, the open attempt start and the retake count under `takes`. Ranges use RAW frame offsets with an exclusive end.

### Automatic Clean export

**Stop** writes `<name>-clean.wav` alongside `<name>-raw.wav` and displays both paths. Clean preserves the sample rate, channel count and 24-bit PCM format. When all frames have been discarded, **No clean audio** appears and the app keeps RAW and metadata only.

- Checkpoints leave the samples unchanged. Retake and pause joins use short fades (7 ms per side by default), clamped to the available audio. Retake fades adapt to nearby quiet frames. No silence is inserted. The join map in `session.json` uses Clean frame positions and records both reasons when a pause and retake coincide.
- An existing destination offers **Cancel**, **Keep Both** (a numbered filename) and **Replace**. The app renders to a temporary file in the destination folder and checks the format and duration before publishing.
- On **Export Failed**, use **Open Folder** to inspect the session, **Choose Destination** to save a separate WAV on macOS, or **Retry** to try the current destination again. The app never retries automatically. A successful retry after **Stop and Save** completes the quit request. **Cancel** abandons that request.

### Session history and manual export

Open **Sessions** to scan the selected recording folder. Sessions appear newest first with their recording date, RAW and Clean durations, retake count and status. **Refresh** scans again. Restore an archive by copying its whole session directory directly under the recording root, including `session.json` and the original RAW file. The directory itself can have a different name.

- **Open Folder** reveals the session directory. **Rename** updates the display title and the suggested filename for future exports. Existing files and folder names stay unchanged.
- **Export Clean** rebuilds a WAV from the original RAW and saved edits. Choose a filename and destination in the macOS save panel. Existing files offer **Cancel**, **Keep Both** or **Replace**. A separate copy leaves the session's original Clean reference intact.
- **RAW only** and **Clean unavailable** can still be exported if retained audio exists. **No clean audio**, **Interrupted** and **Damaged** entries cannot be exported. A damaged entry shows its own error without hiding the other sessions.

### Playback and join review

Choose **Player** on a finalized session. The player opens Clean when available and otherwise opens RAW. Press Play to start, drag the seek bar to reposition and use the volume slider to adjust playback. Switching tracks or sessions stops the previous track. Playback reads the WAV in bounded chunks and never modifies a recording.

On Clean, **Play Join** previews the selected transition. **Previous** and **Next** immediately play the adjacent preview and stop. By default, each preview includes up to three seconds on either side of the join. Retake and Pause labels appear together when the boundaries coincide.

**Review All** starts at the first join and plays every preview in order. Pause and resume preserve the current review. **Stop Review** ends the sequence. Seeking switches back to regular playback. Sessions without joins still support full playback.
