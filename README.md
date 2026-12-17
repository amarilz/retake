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

Milestone 3 adds real input monitoring and a temporary microphone test. **Start Recording** still runs the synthetic retake preview until durable recording lands in milestone 4. Sessions and Settings are placeholders.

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

### Check your microphone

1. Select the input in Recorder. Use the refresh button after connecting a device. Selecting a name alone does not open the microphone.
2. Choose **Monitor** to check the live waveform, RMS level in dBFS and peak clipping indicator. The display shows the negotiated sample rate, channel count and input format. The app prefers mono at 48 kHz. **Stop Monitoring** closes the input.
3. Choose **Test Microphone** and speak for five seconds. **Cancel** discards the test early. The input closes automatically before review.
4. Choose **Play Test** for one local playback or **Discard** to skip it. The clip is released when playback finishes or is stopped. Tests use an in-memory 16-bit PCM WAV at the negotiated rate and channel count. Neither mode creates files or adds a session to history.

macOS requests microphone access on first use. If access is denied, enable Retake Studio in System Settings → Privacy & Security → Microphone. Check the actual input name before testing an external microphone. The system may report a headset name for a jack input.

### Recorder preview shortcuts

| Key | Action |
| --- | --- |
| A | Discard the open take and the last confirmed block |
| S | Discard the open take |
| D | Confirm the open take |
| Space | Pause or resume |

Shortcuts only work in the focused Recorder during a preview, including while paused. Holding a key does not repeat the action. The clean timer includes the open take. Stop retains the final preview statistics until the next start.
