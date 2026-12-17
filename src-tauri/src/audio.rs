use retake_core::{
    input::{self, Input},
    monitor::{Monitor, Reading},
};
use std::sync::Mutex;
use tauri::State;

#[derive(Default)]
pub struct Audio(Mutex<InputState>);

#[derive(Default)]
struct InputState {
    generation: u64,
    monitor: Option<Monitor>,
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

    fn open(&self, generation: u64, id: String, test: bool) -> Result<(), String> {
        let mut state = self.0.lock().map_err(|_| "Audio unavailable")?;
        if state.generation != generation {
            return Err("Microphone request cancelled".into());
        }
        if state.monitor.is_some() {
            return Err("Microphone already active".into());
        }
        state.monitor = Some(Monitor::start(id, test)?);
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
    let generation = audio.0.lock().map_err(|_| "Audio unavailable")?.generation;
    #[cfg(target_os = "macos")]
    tauri::async_runtime::spawn_blocking(permission)
        .await
        .map_err(|e| e.to_string())??;
    audio.open(generation, id, test)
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reloading_cancels_pending_permission_requests() {
        let audio = Audio::default();
        let pending = audio.0.lock().unwrap().generation;
        audio.reset().unwrap();
        assert_eq!(
            audio
                .open(pending, "unavailable".into(), false)
                .unwrap_err(),
            "Microphone request cancelled"
        );
        assert!(audio.0.lock().unwrap().monitor.is_none());
    }
}
