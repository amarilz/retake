//! Retry the stopped session only. Paths come from the recorder or native picker.
use retake_core::export::{Conflict, Export, Outcome};
use std::path::{Path, PathBuf};

/// Native "save as" picker that receives the suggested Clean WAV path and
/// returns `None` when the user cancels.
pub type Pick<'a> = &'a dyn Fn(&Path) -> Result<Option<PathBuf>, String>;

pub struct Recovery {
    job: Export,
    suggested: PathBuf,
    destination: Option<PathBuf>,
    conflict: bool,
    quit: bool,
}

pub fn complete(result: &Outcome) -> bool {
    matches!(
        result,
        Outcome::Empty | Outcome::Saved { warning: None, .. }
    )
}

impl Recovery {
    pub fn belongs_to(&self, dir: &Path) -> bool {
        self.job.raw.parent() == Some(dir)
    }

    pub fn new(job: Export, result: &Outcome, quit: bool) -> Self {
        Self {
            suggested: job.clean.clone(),
            job,
            destination: None,
            conflict: matches!(result, Outcome::Conflict { .. }),
            quit,
        }
    }
    pub fn manual(job: Export, suggested: PathBuf) -> Self {
        Self {
            job,
            suggested,
            destination: None,
            conflict: false,
            quit: false,
        }
    }
    pub fn handle(&mut self, action: &str, pick: Pick) -> Result<(Option<Outcome>, bool), String> {
        let choice = match action {
            "open" => {
                open_folder(self.job.raw.parent().unwrap())?;
                return Ok((None, false));
            }
            "cancel" => {
                self.quit = false;
                self.conflict = false;
                return Ok((None, false));
            }
            "choose" => {
                let Some(path) = pick(&self.suggested)? else {
                    return Ok((None, false));
                };
                self.destination = Some(path);
                Conflict::Ask
            }
            "retry" => Conflict::Ask,
            "replace" if self.conflict => Conflict::Replace,
            "keep" if self.conflict => Conflict::KeepBoth,
            _ => return Err("Invalid export action".into()),
        };
        let result = self.job.save(self.destination.as_deref(), choice);
        self.conflict = matches!(result, Outcome::Conflict { .. });
        let exit = self.quit && complete(&result);
        Ok((Some(result), exit))
    }
}

#[cfg(target_os = "macos")]
fn choose(default: &Path) -> Result<Option<PathBuf>, String> {
    let result = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"on run argv
 try
 return POSIX path of (choose file name with prompt "Save Clean WAV" default name (item 1 of argv))
 on error number -128
 return ""
 end try
end run"#,
            "--",
        ])
        .arg(default.file_name().unwrap())
        .output()
        .map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    let name = String::from_utf8(result.stdout).map_err(|e| e.to_string())?;
    let name = name.trim_end_matches('\n');
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some(with_wav_extension(PathBuf::from(name))))
}

/// Return the platform save picker for the Clean WAV.
#[cfg(target_os = "macos")]
pub(crate) fn save_picker<R: tauri::Runtime>(
    _: &tauri::AppHandle<R>,
) -> impl Fn(&Path) -> Result<Option<PathBuf>, String> + '_ {
    choose
}

/// Return the platform save picker for the Clean WAV. Call it off the main
/// thread: the GTK dialog runs on the main thread while this one waits.
#[cfg(not(target_os = "macos"))]
pub(crate) fn save_picker<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> impl Fn(&Path) -> Result<Option<PathBuf>, String> + '_ {
    use tauri_plugin_dialog::DialogExt;
    move |default: &Path| {
        let mut dialog = app
            .dialog()
            .file()
            .set_title("Save Clean WAV")
            .add_filter("WAV audio", &["wav"]);
        if let Some(dir) = default.parent().filter(|dir| dir.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = default.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        dialog
            .blocking_save_file()
            .map(|path| path.into_path().map(with_wav_extension))
            .transpose()
            .map_err(|e| e.to_string())
    }
}

/// Add `.wav` when the user typed a name without an extension.
pub(crate) fn with_wav_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("wav");
    }
    path
}

pub(crate) fn open_folder(path: &Path) -> Result<(), String> {
    let tool = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if std::process::Command::new(tool)
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?
        .success()
    {
        Ok(())
    } else {
        Err("Cannot open session folder".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wav_extension_is_added_only_when_missing() {
        assert_eq!(
            with_wav_extension("/out/show".into()),
            PathBuf::from("/out/show.wav")
        );
        assert_eq!(
            with_wav_extension("/out/show.WAV".into()),
            PathBuf::from("/out/show.WAV")
        );
    }
    #[test]
    fn failed_or_pending_exports_block_automatic_quit() {
        assert!(!complete(&Outcome::Failed {
            message: "Disk full".into()
        }));
        assert!(!complete(&Outcome::Conflict {
            path: "show.wav".into()
        }));
        assert!(complete(&Outcome::Empty));
        assert!(complete(&Outcome::Saved {
            path: "show.wav".into(),
            warning: None
        }));
    }
}
