//! Application settings are independent of every recording directory.
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bindings {
    pub extended: String,
    pub retake: String,
    pub checkpoint: String,
    pub pause: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    pub device: String,
    pub rate: u32,
    pub channels: u16,
    pub folder: Option<PathBuf>,
    pub bindings: Bindings,
    pub radius_seconds: u16,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            device: String::new(),
            rate: 48000,
            channels: 1,
            folder: None,
            bindings: Bindings {
                extended: "A".into(),
                retake: "S".into(),
                checkpoint: "D".into(),
                pause: "Space".into(),
            },
            radius_seconds: 3,
        }
    }
}

impl Preferences {
    fn validate(&self) -> Result<(), String> {
        if self.rate == 0
            || self.channels == 0
            || self.channels > 256
            || !(1..=30).contains(&self.radius_seconds)
        {
            return Err("Invalid audio or review settings".into());
        }
        if self.folder.as_ref().is_some_and(|p| !p.is_absolute()) {
            return Err("Choose an absolute recording folder".into());
        }
        let b = &self.bindings;
        let mut seen = std::collections::HashSet::new();
        for key in [&b.extended, &b.retake, &b.checkpoint, &b.pause] {
            if key != "Space"
                && (key.chars().count() != 1
                    || key.chars().any(|c| c.is_control() || c.is_whitespace()))
            {
                return Err("Use a single character or Space".into());
            }
            if !seen.insert(key.to_uppercase()) {
                return Err("Each shortcut must be unique".into());
            }
        }
        Ok(())
    }
    pub fn load(dir: &Path) -> Result<Self, String> {
        let bytes = match fs::read(dir.join("preferences.json")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        };
        let settings: Self =
            serde_json::from_slice(&bytes).map_err(|e| format!("Cannot read preferences: {e}"))?;
        settings.validate()?;
        Ok(settings)
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        self.validate()?;
        if let Some(path) = &self.folder {
            if !path.is_dir() {
                return Err("Recording folder is unavailable".into());
            }
            tempfile::NamedTempFile::new_in(path)
                .map_err(|e| format!("Cannot write to recording folder: {e}"))?;
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut tmp, self).map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(dir.join("preferences.json"))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_fade_is_ignored_without_losing_review_settings() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = serde_json::to_value(Preferences::default()).unwrap();
        old["fade_ms"] = 42.into();
        old["radius_seconds"] = 8.into();
        fs::write(dir.path().join("preferences.json"), old.to_string()).unwrap();
        let prefs = Preferences::load(dir.path()).unwrap();
        assert_eq!(prefs.radius_seconds, 8);
        assert!(
            serde_json::to_value(prefs)
                .unwrap()
                .get("fade_ms")
                .is_none()
        );
    }

    #[test]
    fn restart_and_reset_leave_recordings_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("session.json");
        fs::write(&file, b"unchanged").unwrap();
        let defaults = Preferences::default();
        assert_eq!(Preferences::load(dir.path()).unwrap(), defaults);
        let mut prefs = Preferences {
            device: "external".into(),
            rate: 44100,
            channels: 2,
            folder: Some(root.path().into()),
            radius_seconds: 4,
            ..defaults.clone()
        };
        prefs.bindings.pause = "P".into();
        prefs.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()).unwrap(), prefs);
        defaults.save(dir.path()).unwrap();
        assert_eq!(Preferences::load(dir.path()).unwrap(), defaults);
        assert_eq!(fs::read(file).unwrap(), b"unchanged");
    }
    #[test]
    fn rejected_changes_preserve_last_valid_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let initial = Preferences::default();
        initial.save(dir.path()).unwrap();
        let mut prefs = initial.clone();
        for key in ["s", "Space", "F1", "", " "] {
            prefs.bindings.checkpoint = key.into();
            assert!(prefs.save(dir.path()).is_err());
        }
        prefs = initial.clone();
        prefs.radius_seconds = 0;
        assert!(prefs.save(dir.path()).is_err());
        prefs.radius_seconds = 3;
        prefs.folder = Some(dir.path().join("missing"));
        assert!(prefs.save(dir.path()).is_err());
        assert_eq!(Preferences::load(dir.path()).unwrap(), initial);
    }
}
