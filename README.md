# Retake

Retake is an offline narration recorder for macOS and Linux. It saves the full recording as a RAW WAV and exports a Clean WAV without discarded takes.

![Retake while recording, with checkpoints and discarded retakes on the session timeline](assets/screenshot.png)

## Install on macOS

1. Download the universal `.dmg` for Apple Silicon and Intel from [Retake releases](https://github.com/amarilz/retake/releases).
2. Open the DMG, drag **Retake** into **Applications**, then open Retake from there.

Retake uses an ad hoc signature and has no Apple notarization. If macOS says Apple cannot verify Retake and you trust the download, go to **System Settings → Privacy & Security**, scroll down, click **Open Anyway** next to Retake and confirm. If macOS reports malware or a damaged app, stop and [check Apple’s guidance](https://support.apple.com/en-us/102445).

## Install on Linux

Retake provides x86_64 Linux builds on [Retake releases](https://github.com/amarilz/retake/releases). They need WebKitGTK 4.1, which Ubuntu 22.04 and later provide.

- **Ubuntu and Debian:** download `Retake_<version>_amd64.deb` and run `sudo apt install ./Retake_<version>_amd64.deb`. Open Retake from the application menu.
- **Other distributions:** download `Retake_<version>_amd64.AppImage`, run `chmod +x Retake_<version>_amd64.AppImage`, then start the AppImage. AppImages need FUSE 2: if it does not start, install `libfuse2` (`libfuse2t64` on Ubuntu 24.04 and later).

To verify a download, run `sha256sum --check` on the matching `.sha256` file from the same release.

## Run locally

Install stable Rust with Cargo, Node.js and npm. Run commands from the repository root.

- **macOS:** install Xcode and its command line tools.
- **Ubuntu and Debian:** install the Tauri and ALSA development libraries.

  ```sh
  sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
    libssl-dev libxdo-dev libasound2-dev patchelf file
  ```

```sh
npm ci
npm run tauri -- dev
```

Choose a microphone in **Recorder**. On macOS, Core Audio notifies Retake when devices connect or disconnect or the default input changes. On Linux, Retake checks the input list every two seconds. It lists **Input selected in system sound settings**, which records through PipeWire or PulseAudio and also reaches Bluetooth microphones, plus one entry per sound card. Choose the microphone in your system sound settings, make sure it is not muted, then select that entry in Retake. Retake remembers the selection across launches. Choose **System default** to follow the current system input. Retake prefers 48 kHz mono. It uses the closest mono rate available, or the closest rate across other channel layouts if mono is unavailable. At the same rate it prefers fewer channels. The recorder displays the WAV format and marks any fallback. RAW and Clean use 24-bit PCM regardless of the input sample type.

**Test Microphone** shows live levels for three seconds, then automatically plays the recording without saving a file. Choose **Start Recording** to begin a session. While paused, Retake waits for input device changes. Reconnect the original microphone and press **Resume** to continue.

| Default key | Action |
| --- | --- |
| D | Confirm the current take and set a checkpoint |
| S | Discard audio since the last checkpoint |
| A | Previous — discard the current block and the last confirmed block |
| Space | Pause or resume |

The strip above the controls shows the last four confirmed blocks in green and the current block in amber. Hover over **Previous** or **Retake** to preview which blocks you will discard. Each button shows how much audio will be removed from the Clean WAV. Press **Previous** again to go back one more checkpoint.

There is no undo. **Stop** keeps the final take. To keep key clicks out of the Clean WAV, Retake drops 50 ms of audio on each side of every cut or pause made with a key and silences 50 ms on each side of a checkpoint that does not cut. The RAW WAV keeps everything, and the durations shown while recording do not include these margins. Recordings default to `~/Music/Retake`. Open **Sessions** to check the saved WAV format, review joins or export again.

Select **Clean → Review** to hear up to three seconds on each side of every join in order. Click a segment to replay a join or use **Previous** and **Next**. Green segments mark completed previews, amber marks the current join and gray marks unreviewed joins. The white playhead moves through green Clean audio and jumps over the compressed red RAW excerpt at the yellow marker. The excerpt includes the key margins. A pause alone discards only its key margins, which the review does not show. **Stop Review** returns to the player. The speed slider adjusts RAW and Clean playback from 0.1× to 2× in 0.1× steps. It starts at 1×. Playback preserves voice pitch and leaves the WAV files unchanged.

In **Sessions**, choose **Delete** and confirm **Move to Trash** to move the entire session folder to the system Trash. Copies exported elsewhere stay in place. To restore a session, put its folder back in the recording directory and select **Refresh**.

## Tests

After `npm ci`, run the automated suite, including the accelerated two-hour recording test. Allow at least 2.1 GB of temporary space for audio.

```sh
npm run test:all
```

Run individual suites as needed.

```sh
npm test                        # React UI
cargo test --locked --workspace  # Rust core and desktop, excluding stress tests
npm run test:long               # Two hours of synthetic audio with 120 retakes
cargo test --release --locked -p retake-core --lib paced_recording -- --ignored  # Eight seconds at real-time speed
```

The tests use synthetic audio. To check microphone routing and sound quality, record a short passage with a retake, stop and listen to the Clean WAV on the intended output device.

### Formatting, lint and type checks

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
npm run lint
npm run build
```

## Build and open the macOS app

To change the release version, edit only [VERSION](VERSION) using `major.minor.patch`. The npm build and Tauri commands sync the manifests and lockfiles automatically. Run `npm run sync-version` before using Cargo directly after a version change.

```sh
npm run tauri -- build --bundles app
open target/release/bundle/macos/Retake.app
```

## Build on Linux

On Ubuntu or Debian x86_64, after `npm ci`, build and verify the Debian package and AppImage.

```sh
./scripts/build-linux.sh
```

The packages and their checksums are in `target/release/linux/`.

## Releases

A push to `main` runs the [Release workflow](.github/workflows/release.yaml). You can also run it manually on `main` from GitHub Actions. For a new release, update [VERSION](VERSION), run `npm run sync-version` and commit the changes before merging.

The workflow skips existing releases. For a new version it runs the checks and tests, then publishes a GitHub Release tagged `v<version>` with Conventional Commit notes, a universal macOS DMG, an x86_64 Debian package and AppImage built on Ubuntu 22.04, and a SHA-256 checksum for each.

To build and verify the same DMG locally on macOS after `npm ci`, run

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build-dmg.sh
```

The DMG and checksum are in `target/universal-apple-darwin/release/bundle/dmg/`.
