use retake_core::{
    input::{self, Input},
    monitor::{Monitor, Reading},
};
use std::sync::Mutex;
use tauri::State;

#[derive(Default)]
pub struct Audio(Mutex<Option<Monitor>>);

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
                "Allow Retake Studio in System Settings → Privacy & Security → Microphone.".into(),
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
pub async fn start_monitor(audio: State<'_, Audio>, id: String, test: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn_blocking(permission)
        .await
        .map_err(|e| e.to_string())??;
    let mut slot = audio.0.lock().map_err(|_| "Audio unavailable")?;
    if slot.is_some() {
        return Err("Microphone already active".into());
    }
    *slot = Some(Monitor::start(id, test)?);
    Ok(())
}

#[tauri::command]
pub async fn read_monitor(audio: State<'_, Audio>) -> Result<Option<Reading>, String> {
    let slot = audio.0.lock().map_err(|_| "Audio unavailable")?;
    slot.as_ref().ok_or("Microphone inactive")?.reading()
}

#[tauri::command]
pub async fn stop_monitor(audio: State<'_, Audio>) -> Result<(), String> {
    let monitor = audio.0.lock().map_err(|_| "Audio unavailable")?.take();
    drop(monitor);
    Ok(())
}

#[tauri::command]
pub async fn finish_test(audio: State<'_, Audio>) -> Result<tauri::ipc::Response, String> {
    let monitor = audio
        .0
        .lock()
        .map_err(|_| "Audio unavailable")?
        .take()
        .ok_or("Microphone inactive")?;
    Ok(tauri::ipc::Response::new(monitor.take_clip()?))
}
