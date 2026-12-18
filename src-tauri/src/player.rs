//! One active reader per window. Late reads and cleanup cannot affect its successor.
use retake_core::playback::{Track, TrackInfo};
use std::sync::Mutex;
use tauri::Manager;

struct Slot<T> {
    generation: u64,
    value: Option<T>,
}
impl<T> Slot<T> {
    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.value = None;
        self.generation
    }
    fn install(&mut self, id: u64, value: T) -> Result<(), String> {
        if self.generation != id {
            return Err("Playback superseded".into());
        }
        self.value = Some(value);
        Ok(())
    }
    fn get(&mut self, id: u64) -> Result<&mut T, String> {
        self.value
            .as_mut()
            .filter(|_| id == self.generation)
            .ok_or_else(|| "Playback closed".into())
    }
    fn close(&mut self, id: u64) {
        if self.generation == id {
            self.begin();
        }
    }
}
pub struct Player(Mutex<Slot<Track>>);
impl Default for Player {
    fn default() -> Self {
        Self(Mutex::new(Slot {
            generation: 0,
            value: None,
        }))
    }
}
impl Player {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Slot<Track>>, String> {
        self.0.lock().map_err(|_| "Player unavailable".into())
    }
}

#[tauri::command]
pub async fn open_track<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    folder: String,
    clean: bool,
) -> Result<(u64, TrackInfo), String> {
    let prefs = crate::settings::load_preferences(app.clone())?;
    let root = crate::settings::root(&app, &prefs)?;
    let id = app.state::<Player>().lock()?.begin();
    tauri::async_runtime::spawn_blocking(move || {
        let track = Track::open(&root, &folder, clean)?;
        let info = track.info.clone();
        app.state::<Player>().lock()?.install(id, track)?;
        Ok((id, info))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn read_track<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: u64,
    start: u64,
    end: u64,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = app.state::<Player>().lock()?.get(id)?.read(start, end)?;
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn review_waveforms<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    id: u64,
    index: usize,
) -> Result<retake_core::playback::Waveforms, String> {
    let review = app.state::<Player>().lock()?.get(id)?.review(index)?;
    tauri::async_runtime::spawn_blocking(move || review.waveforms())
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn close_track(player: tauri::State<'_, Player>, id: u64) -> Result<(), String> {
    player.lock()?.close(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_tracks_invalidates_outstanding_work() {
        let mut slot = Slot {
            generation: 0,
            value: None,
        };
        let first = slot.begin();
        let next = slot.begin();
        slot.install(next, "Clean").unwrap();
        assert!(slot.install(first, "RAW").is_err());
        slot.close(first);
        assert!(slot.get(first).is_err());
        assert_eq!(*slot.get(next).unwrap(), "Clean");
        slot.close(next);
        assert!(slot.get(next).is_err());
    }
}
