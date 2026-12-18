use retake_core::preferences::Preferences;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime};

fn config<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn load_preferences<R: Runtime>(app: AppHandle<R>) -> Result<Preferences, String> {
    Preferences::load(&config(&app)?)
}

#[tauri::command]
pub async fn save_preferences<R: Runtime>(
    app: AppHandle<R>,
    preferences: Preferences,
) -> Result<Preferences, String> {
    let dir = config(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        preferences.save(&dir)?;
        Ok(preferences)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub fn root<R: Runtime>(app: &AppHandle<R>, prefs: &Preferences) -> Result<PathBuf, String> {
    match &prefs.folder {
        Some(path) if path.is_dir() => Ok(path.clone()),
        Some(_) => Err("Recording folder is unavailable. Choose a folder in Settings.".into()),
        None => default_root(app.path().audio_dir().ok(), app.path().home_dir().ok()),
    }
}

/// Linux reports a music folder only when xdg-user-dirs configures one, so
/// fall back to its default, `~/Music`.
fn default_root(music: Option<PathBuf>, home: Option<PathBuf>) -> Result<PathBuf, String> {
    music
        .or_else(|| home.map(|home| home.join("Music")))
        .map(|music| music.join("Retake"))
        .ok_or_else(|| "No music folder found. Choose a folder in Settings.".into())
}

#[tauri::command]
pub async fn choose_recording_folder<R: tauri::Runtime>(
    #[cfg_attr(target_os = "macos", allow(unused_variables))] app: tauri::AppHandle<R>,
) -> Result<Option<PathBuf>, String> {
    #[cfg(target_os = "macos")]
    return tauri::async_runtime::spawn_blocking(|| {
        let result = std::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                r#"try
 return POSIX path of (choose folder with prompt "Choose a recording folder")
on error number -128
 return ""
end try"#,
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).into_owned());
        }
        let path = String::from_utf8(result.stdout).map_err(|e| e.to_string())?;
        let path = path.trim_end_matches('\n');
        Ok((!path.is_empty()).then(|| PathBuf::from(path)))
    })
    .await
    .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "macos"))]
    return tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_dialog::DialogExt;
        app.dialog()
            .file()
            .set_title("Choose a recording folder")
            .blocking_pick_folder()
            .map(|path| path.into_path())
            .transpose()
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_library_uses_the_product_name() {
        let app = crate::configure(tauri::test::mock_builder())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let music = app
            .path()
            .audio_dir()
            .or_else(|_| app.path().home_dir().map(|home| home.join("Music")))
            .unwrap();
        assert_eq!(
            root(app.handle(), &Preferences::default()).unwrap(),
            music.join("Retake")
        );
    }

    #[test]
    fn default_library_falls_back_to_the_home_music_folder() {
        let (music, home) = (PathBuf::from("/m/Music"), PathBuf::from("/home/u"));
        assert_eq!(
            default_root(Some(music.clone()), Some(home.clone())).unwrap(),
            music.join("Retake")
        );
        assert_eq!(
            default_root(None, Some(home)).unwrap(),
            PathBuf::from("/home/u/Music/Retake")
        );
        assert!(default_root(None, None).is_err());
    }

    #[test]
    fn changing_library_roots_never_moves_sessions_or_substitutes_a_missing_folder() {
        use retake_core::{library, raw::Raw};
        let app = crate::configure(tauri::test::mock_builder())
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let mut prefs = Preferences {
            folder: Some(first.path().into()),
            ..Preferences::default()
        };
        Raw::create(&root(app.handle(), &prefs).unwrap(), "First", 48000, 1)
            .unwrap()
            .finish()
            .unwrap();
        prefs.folder = Some(second.path().into());
        assert!(
            library::scan(&root(app.handle(), &prefs).unwrap())
                .unwrap()
                .is_empty()
        );
        assert_eq!(library::scan(first.path()).unwrap().len(), 1);
        drop(second);
        assert!(root(app.handle(), &prefs).is_err());
    }
}
