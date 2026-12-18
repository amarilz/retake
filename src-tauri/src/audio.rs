use crate::recovery::{Recovery, complete};
use crate::settings;
use retake_core::export::Outcome;
use retake_core::recording::{Command, Editor, Recording, Snapshot};
use retake_core::takes::Edit;
use retake_core::{
    input::{self, Input},
    monitor::{Monitor, Reading},
};
use std::sync::{
    Mutex,
    atomic::{AtomicU8, Ordering},
};
use tauri::State;
use tauri::{Emitter, Manager};

#[derive(Default)]
pub struct Audio(Mutex<InputState>, ExitGuard, Mutex<Option<Editor>>);

// The native event loop must not block behind a device open or disk flush.
#[derive(Default)]
struct ExitGuard(AtomicU8);
const IDLE: u8 = 0;
const ACTIVE: u8 = 1;
const CONFIRM: u8 = 2;

impl ExitGuard {
    fn ask(&self) -> bool {
        self.0
            .try_update(Ordering::AcqRel, Ordering::Acquire, |phase| {
                (phase != IDLE).then_some(CONFIRM)
            })
            .is_ok()
    }
    fn pending(&self) -> bool {
        self.0.load(Ordering::Acquire) == CONFIRM
    }
    fn set(&self, value: u8) {
        self.0.store(value, Ordering::Release);
    }
}

#[derive(Default)]
struct InputState {
    generation: u64,
    monitor: Option<Monitor>,
    recording: Option<Recording>,
    recovery: Option<Recovery>,
}

impl Audio {
    pub fn reset(&self) -> Result<(), String> {
        let monitor = {
            let mut state = self.0.lock().map_err(|_| "Audio unavailable")?;
            state.generation = state.generation.wrapping_add(1);
            state.monitor.take()
        };
        drop(monitor);
        Ok(())
    }

    fn open(&self, generation: u64, id: String, format: input::InputFormat) -> Result<(), String> {
        let mut state = self.0.lock().map_err(|_| "Audio unavailable")?;
        if state.generation != generation {
            return Err("Microphone request cancelled".into());
        }
        if state.monitor.is_some() || state.recording.is_some() {
            return Err("Microphone already active".into());
        }
        state.monitor = Some(Monitor::start_with(id, format)?);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn permission() -> Result<(), String> {
    use objc2_av_foundation::{AVAuthorizationStatus as Status, AVCaptureDevice, AVMediaTypeAudio};
    // SAFETY: AVMediaTypeAudio is a valid media type. The copied completion
    // block only signals a thread-safe channel and never accesses the UI.
    unsafe {
        let audio = AVMediaTypeAudio.ok_or("Microphone access unavailable")?;
        if AVCaptureDevice::authorizationStatusForMediaType(audio) == Status::NotDetermined {
            let (send, recv) = std::sync::mpsc::channel();
            let callback = block2::RcBlock::new(move |_| {
                let _ = send.send(());
            });
            AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &callback);
            recv.recv_timeout(std::time::Duration::from_secs(90))
                .map_err(|_| "Microphone permission timed out")?;
        }
        if AVCaptureDevice::authorizationStatusForMediaType(audio) != Status::Authorized {
            return Err(
                "Allow Retake in System Settings → Privacy & Security → Microphone.".into(),
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn list_inputs() -> Result<Vec<Input>, String> {
    input::inputs()
}

#[tauri::command]
pub async fn start_monitor(audio: State<'_, Audio>, id: String) -> Result<(), String> {
    let generation = audio.0.lock().map_err(|_| "Audio unavailable")?.generation;
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn_blocking(permission)
        .await
        .map_err(|e| e.to_string())??;
    audio.open(generation, id, input::DEFAULT_INPUT)
}

#[tauri::command]
pub async fn read_monitor(audio: State<'_, Audio>) -> Result<Option<Reading>, String> {
    let slot = audio.0.lock().map_err(|_| "Audio unavailable")?;
    slot.monitor
        .as_ref()
        .ok_or("Microphone inactive")?
        .reading()
}

#[tauri::command]
pub async fn stop_monitor(audio: State<'_, Audio>) -> Result<(), String> {
    audio.reset()
}

#[tauri::command]
pub async fn finish_test(audio: State<'_, Audio>) -> Result<tauri::ipc::Response, String> {
    let monitor = audio
        .0
        .lock()
        .map_err(|_| "Audio unavailable")?
        .monitor
        .take()
        .ok_or("Microphone inactive")?;
    Ok(tauri::ipc::Response::new(monitor.take_clip()?))
}

impl Audio {
    pub fn confirm_close(&self) -> bool {
        self.1.ask()
    }

    fn command(&self, action: &str) -> Result<Option<(Snapshot, bool)>, String> {
        let mut state = self.0.lock().map_err(|_| "Audio unavailable")?;
        let Some(recording) = state.recording.as_mut() else {
            return Ok(None);
        };
        let command = match action {
            "status" => Command::Status,
            "check_input" => Command::CheckInput,
            "pause" => Command::Pause,
            "resume" => Command::Resume,
            "cancel_close" => {
                self.1.set(ACTIVE);
                Command::Status
            }
            "stop" | "save_and_quit" => Command::Stop,
            _ => return Err("Unknown recorder action".into()),
        };
        let mut response = recording.request(command);
        if !response
            .as_ref()
            .is_ok_and(|s| s.phase != retake_core::raw::Phase::Stopped)
        {
            *self.2.lock().map_err(|_| "Edit queue unavailable")? = None;
            state.recording = None;
            if let Ok(snapshot) = &mut response
                && let (Some(job), Some(outcome)) =
                    (snapshot.retry.take(), snapshot.export.as_ref())
            {
                state.recovery = Some(Recovery::new(job, outcome, action == "save_and_quit"));
            }
            self.1.set(IDLE);
        }
        Ok(Some((response?, self.1.pending())))
    }
}

#[tauri::command]
pub async fn start_recording<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: String,
    title: String,
) -> Result<Option<(Snapshot, bool)>, String> {
    let generation = app
        .state::<Audio>()
        .0
        .lock()
        .map_err(|_| "Audio unavailable")?
        .generation;
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn_blocking(permission)
        .await
        .map_err(|e| e.to_string())??;
    tauri::async_runtime::spawn_blocking(move || {
        let prefs = settings::load_preferences(app.clone())?;
        let root = settings::root(&app, &prefs)?;
        let audio = app.state::<Audio>();
        let updates;
        {
            let mut state = audio.0.lock().map_err(|_| "Audio unavailable")?;
            if generation != state.generation {
                return Err("Recording request cancelled".into());
            }
            if state.monitor.is_some() || state.recording.is_some() {
                return Err("Microphone already active".into());
            }
            audio.1.set(ACTIVE);
            match Recording::start(root, title, id) {
                Ok(worker) => {
                    updates = worker.updates();
                    *audio.2.lock().map_err(|_| "Edit queue unavailable")? =
                        Some(worker.editor.clone());
                    state.recovery = None;
                    state.recording = Some(worker);
                }
                Err(e) => {
                    audio.1.set(IDLE);
                    return Err(e);
                }
            }
        }
        let result = audio.command("status")?;
        if let Some((snapshot, _)) = &result {
            let path = snapshot.path.clone();
            tauri::async_runtime::spawn_blocking(move || {
                for update in updates {
                    let _ = app.emit("recording-progress", &update);
                }
                // Final status owns the export retry job. Fetch it once through
                // the normal command path on automatic stops or worker errors.
                let _ = app.emit("recording-ended", path);
            });
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

// Separate from the transport lock: a slow status read or disk sync must
// never delay the moment a key press is stamped.
#[tauri::command]
pub fn edit_recording(audio: State<'_, Audio>, action: String) -> Result<u64, String> {
    let edit = match action.as_str() {
        "checkpoint" => Edit::Checkpoint,
        "retake" => Edit::Retake,
        "extended" => Edit::Extended,
        _ => return Err("Unknown edit".into()),
    };
    audio
        .2
        .lock()
        .map_err(|_| "Edit queue unavailable")?
        .as_ref()
        .ok_or("Recording inactive")?
        .submit(edit)
}

#[tauri::command]
pub async fn recording_command<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    action: String,
) -> Result<Option<(Snapshot, bool)>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = app.state::<Audio>().command(&action)?;
        if action == "save_and_quit"
            && result
                .as_ref()
                .and_then(|(s, _)| s.export.as_ref())
                .is_some_and(complete)
        {
            app.exit(0);
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_command<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    action: String,
) -> Result<Option<Outcome>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let audio = app.state::<Audio>();
        let mut state = audio.0.lock().map_err(|_| "Audio unavailable")?;
        let recovery = state.recovery.as_mut().ok_or("No stopped session")?;
        audio.1.set(ACTIVE);
        let result = recovery.handle(&action, &crate::recovery::save_picker(&app));
        audio.1.set(IDLE);
        let (outcome, exit) = result?;
        drop(state);
        if exit {
            app.exit(0);
        }
        Ok(outcome)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn recording_root<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> Result<std::path::PathBuf, String> {
    settings::root(app, &settings::load_preferences(app.clone())?)
}

#[tauri::command]
pub async fn list_sessions<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Vec<retake_core::library::Entry>, String> {
    let root = recording_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || retake_core::library::scan(&root))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
fn move_to_trash(dir: &std::path::Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::from_directory_path(dir).ok_or("Invalid folder path")?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| format!("Cannot move session to Trash: {e}"))
}

/// Use the freedesktop Trash through GIO, which desktop file managers share.
#[cfg(not(target_os = "macos"))]
fn move_to_trash(dir: &std::path::Path) -> Result<(), String> {
    trash_with("gio", dir)
}

#[cfg(not(target_os = "macos"))]
fn trash_with(tool: &str, dir: &std::path::Path) -> Result<(), String> {
    let output = std::process::Command::new(tool)
        .arg("trash")
        .arg("--")
        .arg(dir)
        .output()
        .map_err(|e| format!("Cannot move session to Trash: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Cannot move session to Trash: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

#[tauri::command]
pub async fn delete_session<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    folder: String,
    id: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = recording_root(&app)?;
        let audio = app.state::<Audio>();
        let mut state = audio.0.lock().map_err(|_| "Audio unavailable")?;
        if state.recording.is_some() {
            return Err("Recording in progress".into());
        }
        retake_core::library::trash_session(&root, &folder, &id, move_to_trash)?;
        if state
            .recovery
            .as_ref()
            .is_some_and(|job| job.belongs_to(&root.join(folder)))
        {
            state.recovery = None;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn session_command<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    folder: String,
    action: String,
    title: Option<String>,
) -> Result<Option<Outcome>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = recording_root(&app)?;
        let audio = app.state::<Audio>();
        audio.library_action(
            &root,
            &folder,
            &action,
            title.as_deref(),
            &crate::recovery::save_picker(&app),
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

impl Audio {
    fn library_action(
        &self,
        root: &std::path::Path,
        folder: &str,
        action: &str,
        title: Option<&str>,
        pick: crate::recovery::Pick,
    ) -> Result<Option<Outcome>, String> {
        use retake_core::library;
        let mut state = self.0.lock().map_err(|_| "Audio unavailable")?;
        if state.recording.is_some() {
            return Err("Recording in progress".into());
        }
        match action {
            "open" => crate::recovery::open_folder(&library::folder(root, folder)?)?,
            "rename" => library::rename(root, folder, title.ok_or("Missing title")?)?,
            "recover" => {
                self.1.set(ACTIVE);
                let result = retake_core::repair::recover(root, folder).map(|job| {
                    let outcome = job.save(None, retake_core::export::Conflict::Ask);
                    state.recovery = Some(Recovery::new(job, &outcome, false));
                    Some(outcome)
                });
                self.1.set(IDLE);
                return result;
            }
            "export" => {
                let (job, suggested) = library::manual_export(root, folder)?;
                let mut recovery = Recovery::manual(job, suggested);
                self.1.set(ACTIVE);
                let result = recovery.handle("choose", pick);
                self.1.set(IDLE);
                let (outcome, _) = result?;
                if outcome.is_some() {
                    state.recovery = Some(recovery);
                }
                return Ok(outcome);
            }
            _ => return Err("Unknown session action".into()),
        }
        Ok(None)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn no_pick(_: &std::path::Path) -> Result<Option<std::path::PathBuf>, String> {
        panic!("unexpected picker")
    }
    fn session(dir: &std::path::Path) -> String {
        let mut raw = retake_core::raw::Raw::create(dir, "Test", 48000, 1).unwrap();
        raw.append(&[0.3; 300]).unwrap();
        raw.finish().unwrap();
        retake_core::library::scan(dir).unwrap()[0].folder.clone()
    }
    #[test]
    fn cancelled_export_picker_saves_nothing() {
        let audio = Audio::default();
        let dir = tempfile::tempdir().unwrap();
        let folder = session(dir.path());
        let result = audio.library_action(dir.path(), &folder, "export", None, &|_| Ok(None));
        assert!(matches!(result, Ok(None)));
        assert!(audio.0.lock().unwrap().recovery.is_none());
        assert!(!audio.confirm_close());
    }
    #[test]
    fn export_saves_the_clean_wav_where_the_picker_chose() {
        let audio = Audio::default();
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let target = out.path().join("chosen.wav");
        let folder = session(dir.path());
        let result = audio.library_action(dir.path(), &folder, "export", None, &|_| {
            Ok(Some(target.clone()))
        });
        assert!(
            matches!(result, Ok(Some(Outcome::Saved { .. }))),
            "{result:?}"
        );
        assert!(target.is_file());
    }
    #[test]
    fn recovery_finalizes_before_export_and_cannot_run_twice() {
        let audio = Audio::default();
        let dir = tempfile::tempdir().unwrap();
        let mut raw = retake_core::raw::Raw::create(dir.path(), "Test", 48000, 1).unwrap();
        raw.append(&[0.3; 300]).unwrap();
        raw.flush().unwrap();
        drop(raw);
        let entry = &retake_core::library::scan(dir.path()).unwrap()[0];
        let recover = || audio.library_action(dir.path(), &entry.folder, "recover", None, &no_pick);
        assert!(matches!(recover(), Ok(Some(Outcome::Saved { .. }))));
        assert!(recover().is_err());
        assert!(!audio.confirm_close());
        let saved = &retake_core::library::scan(dir.path()).unwrap()[0];
        assert!(saved.recovered && saved.status == "Ready");
    }
    #[test]
    fn library_rejects_unscoped_actions_and_missing_titles() {
        let audio = Audio::default();
        let root = std::path::Path::new("/unused");
        for action in ["open", "export", "rename", "replace", "recover"] {
            assert!(
                audio
                    .library_action(root, "../outside", action, Some("Title"), &no_pick)
                    .is_err()
            );
        }
        assert_eq!(
            audio
                .library_action(root, "session", "rename", None, &no_pick)
                .unwrap_err(),
            "Missing title"
        );
        assert!(!audio.confirm_close());
    }
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn trash_failures_report_an_error_and_keep_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        for tool in ["false", "retake-missing-trash-tool"] {
            let error = super::trash_with(tool, dir.path()).unwrap_err();
            assert!(error.starts_with("Cannot move session to Trash"), "{error}");
            assert!(dir.path().is_dir());
        }
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn mac_quit_routes_active_sessions_to_confirmation_only() {
        let audio = Audio::default();
        assert!(crate::menu::should_exit("retake-quit", &audio));
        audio.1.set(ACTIVE);
        assert!(!crate::menu::should_exit("edit", &audio));
        assert!(!audio.1.pending());
        assert!(!crate::menu::should_exit("retake-quit", &audio));
        assert!(audio.1.pending());
    }

    #[test]
    fn closing_is_guarded_until_successful_stop_or_cancellation() {
        let guard = ExitGuard::default();
        assert!(!guard.ask());
        guard.set(ACTIVE);
        assert!(guard.ask() && guard.ask() && guard.pending());
        guard.set(ACTIVE);
        assert!(!guard.pending());
        assert!(guard.ask());
        guard.set(IDLE);
        assert!(!guard.ask());
    }

    #[test]
    fn reloading_cancels_pending_permission_requests() {
        let audio = Audio::default();
        let pending = audio.0.lock().unwrap().generation;
        audio.reset().unwrap();
        assert_eq!(
            audio
                .open(pending, "unavailable".into(), input::DEFAULT_INPUT)
                .unwrap_err(),
            "Microphone request cancelled"
        );
        assert!(audio.0.lock().unwrap().monitor.is_none());
    }

    #[test]
    fn edits_require_a_known_action_and_an_active_session() {
        let app = crate::configure(tauri::test::mock_builder())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        for action in ["checkpoint", "retake", "extended"] {
            assert_eq!(
                edit_recording(app.state(), action.into()).unwrap_err(),
                "Recording inactive"
            );
        }
        assert_eq!(
            edit_recording(app.state(), "undo".into()).unwrap_err(),
            "Unknown edit"
        );
    }
}
