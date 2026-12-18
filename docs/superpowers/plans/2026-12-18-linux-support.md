# Linux Support Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Install and use Retake on Ubuntu and other x86_64 Linux distributions with the same features as macOS.

**Architecture:** Replace each `cfg(not(target_os = "macos"))` error stub with a Linux implementation, keep macOS code unchanged, poll inputs from `retake-core` to replace Core Audio notifications, and add `.deb` and AppImage bundles to the Release workflow.

**Tech Stack:** Rust 2024, Tauri 2, `tauri-plugin-dialog` (Linux only), cpal/ALSA, `gio`, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-18-linux-support-design.md`

## Global Constraints

- macOS behavior and code paths stay unchanged.
- Audio and session logic lives in `retake-core`; Tauri glue in `src-tauri`.
- One Conventional Commit per task, on `develop`, including its tests and docs.
- Before each commit: `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo test --locked --workspace`, plus `npm test`, `npm run lint` and `npm run build` when the frontend or scripts change.

## Review Focus

- `gio` missing or failing: Delete reports an error and the session folder stays intact (Task 2 test with a failing tool).
- Picker cancelled: returns `None`, no error and no state change (Task 3 test for the path mapping).
- Saved file name without `.wav`: the extension is added, as on macOS (Task 3 test).
- An input enumeration error during polling: no event and no crash; the next successful poll compares against the last good snapshot (Task 1 test).
- An unchanged input list: no event, so the UI does not rescan every 2 s (Task 1 test).

---

### Task 1: feat(audio): poll input devices on Linux

**Files:**
- Create: `crates/retake-core/src/input_watch.rs` (module registered in `lib.rs`)
- Modify: `crates/retake-core/src/input.rs`, `src-tauri/src/main.rs`

**Interfaces:**
- Produces: `pub fn input::snapshot() -> Result<Vec<(String, bool)>, String>` (device id and default flag, no format probing); `pub struct input_watch::Watch` with `pub fn start<T: PartialEq + Send + 'static>(interval: Duration, snapshot: impl FnMut() -> Result<T, String> + Send + 'static, notify: impl Fn() + Send + 'static) -> Watch`. Dropping the `Watch` stops and joins the thread.

- [ ] Write the tests in `input_watch.rs`: `notifies_only_when_the_snapshot_changes` (sequence `[a, a, b, b]` gives exactly 1 notification) and `ignores_errors_and_compares_with_the_last_good_snapshot` (`[a, Err, a, b]` gives 1). Use a 1 ms interval and a channel; the first snapshot is the baseline and never notifies.
- [ ] Run `cargo test -p retake-core input_watch` and confirm it fails.
- [ ] Implement `Watch` (thread + `mpsc` stop channel with `recv_timeout(interval)`) and `input::snapshot`.
- [ ] In `main.rs`, under `#[cfg(not(target_os = "macos"))]`, start a `Watch` with an interval of 2 s that emits `audio-inputs-changed`.
- [ ] Run the checks and commit `feat(audio): poll input devices on Linux`.

### Task 2: feat(sessions): move sessions to the freedesktop Trash on Linux

**Files:** Modify `src-tauri/src/audio.rs`

**Interfaces:** Produces `fn trash_with(tool: &str, dir: &Path) -> Result<(), String>`, which runs `<tool> trash <dir>`; on non-macOS, `move_to_trash(dir)` calls `trash_with("gio", dir)`.

- [ ] Tests (`#[cfg(not(target_os = "macos"))]`): `trash_with("false", dir)` returns `Err` containing "Cannot move session to Trash" and `dir` still exists; `trash_with("missing-tool-xyz", dir)` returns `Err`.
- [ ] Implement, run the checks, adjust the README text "macOS Trash" to "system Trash", and commit.

### Task 3: feat(settings): use native file dialogs on Linux

**Files:** Modify `src-tauri/Cargo.toml` (`tauri-plugin-dialog = "2"` under `cfg(not(target_os = "macos"))`), `src-tauri/src/main.rs`, `settings.rs`, `recovery.rs`, `audio.rs`

**Interfaces:**
- `Recovery::handle(&mut self, action: &str, pick: impl FnOnce(&Path) -> Result<Option<PathBuf>, String>)`. On macOS, callers pass the existing `osascript` `choose`; on Linux, a closure using `app.dialog().file().set_file_name(..).blocking_save_file()`.
- `pub(crate) fn with_wav_extension(path: PathBuf) -> PathBuf` in `recovery.rs`, shared by both pickers.
- `choose_recording_folder<R: Runtime>(app: AppHandle<R>)` uses `blocking_pick_folder()` on Linux.

- [ ] Tests: `with_wav_extension` adds `.wav` when it is missing and keeps `take.WAV`; the existing recovery tests pass a stub picker (cancelled → `(None, false)`).
- [ ] Implement, register `tauri_plugin_dialog::init()` only on non-macOS, run the checks and commit.

### Task 4: build(release): publish Linux deb and AppImage bundles

**Files:**
- Create: `scripts/build-linux.sh`
- Modify: `src-tauri/tauri.conf.json` (`bundle.linux.deb.depends` empty; Tauri adds WebKitGTK automatically), `.github/workflows/release.yaml`, `README.md`

**Details:**
- `build-linux.sh`: `CI=true npm run tauri -- build --bundles deb,appimage`, checks that `Retake_<version>_amd64.deb` and `Retake_<version>_amd64.AppImage` exist, checks the deb version with `dpkg-deb -f ... Version`, then writes `.sha256` files with `sha256sum`.
- Workflow: a `build-linux` job on `ubuntu-22.04` installs `libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libssl-dev libxdo-dev libasound2-dev patchelf`, runs the same checks as macOS and the script, then uploads the `linux` artifact. `publish` needs both builds, downloads both artifacts, checks all checksums and attaches all files.
- README: rename the intro to "offline recorder for macOS and Linux", add "Install on Linux" (deb via `sudo apt install ./Retake_*.deb`, AppImage via `chmod +x`), add Linux prerequisites to "Run locally" and a "Build on Linux" section; mark Core Audio-specific sentences as macOS behavior.

- [ ] Run `bash scripts/build-linux.sh` locally and confirm both bundles and their checksums exist.
- [ ] Validate the workflow YAML (`node -e` parse or `actionlint` if available) and commit.
