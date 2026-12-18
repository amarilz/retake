//! Publish only fully finalized Clean files. The source path is owned by the recorder.
use crate::{raw::Metadata, render::Plan};
use hound::WavReader;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufWriter},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    Ask,
    KeepBoth,
    Replace,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Outcome {
    Empty,
    Saved {
        path: PathBuf,
        warning: Option<String>,
    },
    Conflict {
        path: PathBuf,
    },
    Failed {
        message: String,
    },
}

pub struct Export {
    pub raw: PathBuf,
    pub clean: PathBuf,
    plan: Plan,
    rate: u32,
    channels: u16,
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(crate) const JOIN_FADE_MS: u16 = 10;

impl Export {
    pub fn new(raw: PathBuf, m: &Metadata) -> Self {
        Self::with_saved_fade(raw, m, JOIN_FADE_MS)
    }

    pub(crate) fn with_saved_fade(raw: PathBuf, m: &Metadata, fade_ms: u16) -> Self {
        let stem = raw.file_stem().unwrap().to_string_lossy();
        let clean = raw.with_file_name(format!(
            "{}-clean.wav",
            stem.strip_suffix("-raw").unwrap_or(&stem)
        ));
        Self {
            raw,
            clean,
            plan: Plan::new(
                m.total_frames,
                &m.takes,
                &m.pause_boundaries,
                fade_ms,
                crate::render::KEY_MARGIN_MS,
                m.sample_rate,
            ),
            rate: m.sample_rate,
            channels: m.channels,
        }
    }
    pub fn save(&self, target: Option<&Path>, choice: Conflict) -> Outcome {
        self.publish(target, choice, |tmp| {
            let mut input = WavReader::open(&self.raw)?;
            let spec = input.spec();
            if spec.sample_rate != self.rate
                || spec.channels != self.channels
                || spec.bits_per_sample != 24
                || spec.sample_format != hound::SampleFormat::Int
            {
                return Err("Unexpected RAW format".into());
            }
            self.plan.render(
                &mut input,
                BufWriter::with_capacity(65536, tmp.as_file_mut()),
            )?;
            tmp.as_file().sync_all()?;
            let output = WavReader::open(tmp.path())?;
            if output.spec() != spec || u64::from(output.duration()) != self.plan.frames {
                return Err("Clean WAV validation failed".into());
            }
            Ok(())
        })
        .unwrap_or_else(|e| Outcome::Failed {
            message: e.to_string(),
        })
    }
    fn publish(
        &self,
        target: Option<&Path>,
        choice: Conflict,
        render: impl FnOnce(&mut NamedTempFile) -> Result<()>,
    ) -> Result<Outcome> {
        if self.plan.frames == 0 {
            self.metadata(None, None)?;
            return Ok(Outcome::Empty);
        }
        let path = target.unwrap_or(&self.clean);
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            return Err("Choose an absolute WAV path".into());
        }
        let dir = path.parent().ok_or("Missing destination folder")?;
        let exists = match path.symlink_metadata() {
            Ok(m) => {
                if !m.is_file()
                    || same_file::is_same_file(path, &self.raw)?
                    || self.interrupted_source(path)?
                    || same_file::is_same_file(path, self.raw.with_file_name("session.json"))?
                {
                    return Err("Protected or invalid destination".into());
                }
                true
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        if exists && choice == Conflict::Ask {
            return Ok(Outcome::Conflict { path: path.into() });
        }
        crate::capacity::require(dir, self.plan.frames * u64::from(self.channels) * 3 + 128)?;
        let mut tmp = NamedTempFile::new_in(dir)?;
        render(&mut tmp)?;
        let mut dest = path.to_owned();
        if exists && choice == Conflict::Replace {
            tmp.persist(&dest)?;
        } else {
            let mut number = 2;
            loop {
                match tmp.persist_noclobber(&dest) {
                    Ok(_) => break,
                    Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                        if choice != Conflict::KeepBoth {
                            return Ok(Outcome::Conflict { path: dest });
                        }
                        tmp = e.file;
                        dest = path.with_file_name(format!(
                            "{}-{number}.wav",
                            path.file_stem().unwrap().to_string_lossy()
                        ));
                        number += 1;
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let warning = self
            .metadata(Some(&dest), target)
            .err()
            .map(|e| format!("WAV saved, but session metadata could not be updated: {e}"));
        Ok(Outcome::Saved {
            path: dest,
            warning,
        })
    }
    fn interrupted_source(&self, target: &Path) -> Result<bool> {
        let data: Value =
            serde_json::from_slice(&fs::read(self.raw.with_file_name("session.json"))?)?;
        let Some(name) = data["recovery"]["original"]["raw_file"].as_str() else {
            return Ok(false);
        };
        if Path::new(name).file_name() != Some(name.as_ref()) {
            return Err("Invalid recovery source".into());
        }
        let source = self.raw.with_file_name(name);
        Ok(source.try_exists()? && same_file::is_same_file(target, source)?)
    }
    fn metadata(&self, dest: Option<&Path>, custom: Option<&Path>) -> Result<()> {
        let path = self.raw.with_file_name("session.json");
        let mut data: Value = serde_json::from_slice(&fs::read(&path)?)?;
        if data["phase"] != "stopped"
            || data["raw_file"].as_str() != self.raw.file_name().and_then(|v| v.to_str())
        {
            return Err("Session changed".into());
        }
        let key = if custom.is_some() {
            "last_copy"
        } else {
            "clean"
        };
        let file = if custom.is_some() {
            dest.map(PathBuf::from)
        } else {
            dest.and_then(Path::file_name).map(PathBuf::from)
        };
        data[key] = json!({"status":if dest.is_some(){"saved"}else{"empty"},"file":file,"render":self.plan});
        let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
        serde_json::to_writer_pretty(&mut tmp, &data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{raw::Raw, takes::Edit};
    fn fixture(empty: bool) -> (tempfile::TempDir, Export) {
        let root = tempfile::tempdir().unwrap();
        let mut raw = Raw::create(root.path(), "Show", 48000, 1).unwrap();
        raw.append(&[0.5; 500]).unwrap();
        if empty {
            raw.edit(Edit::Retake, 500).unwrap();
        }
        let job = Export::new(raw.path(), raw.metadata());
        raw.finish().unwrap();
        (root, job)
    }
    #[test]
    fn no_audio_records_empty_without_creating_a_wav() {
        let (_root, job) = fixture(true);
        assert!(matches!(job.save(None, Conflict::Ask), Outcome::Empty));
        assert!(!job.clean.exists());
        let data: Value =
            serde_json::from_slice(&fs::read(job.raw.with_file_name("session.json")).unwrap())
                .unwrap();
        assert_eq!(data["clean"]["status"], "empty");
    }
    #[test]
    fn storage_failure_keeps_previous_output_and_allows_explicit_retry() {
        let (_root, job) = fixture(false);
        fs::write(&job.clean, b"previous").unwrap();
        let source = fs::read(&job.raw).unwrap();
        let failure = job.publish(None, Conflict::Replace, |tmp| {
            fs::write(tmp.path(), b"partial")?;
            Err(io::Error::from(io::ErrorKind::StorageFull).into())
        });
        assert!(failure.is_err());
        assert_eq!(fs::read(&job.clean).unwrap(), b"previous");
        assert_eq!(fs::read_dir(job.raw.parent().unwrap()).unwrap().count(), 3);
        assert!(matches!(
            job.save(None, Conflict::Replace),
            Outcome::Saved { warning: None, .. }
        ));
        assert_eq!(fs::read(&job.raw).unwrap(), source);
        assert_eq!(WavReader::open(&job.clean).unwrap().duration(), 500);
    }
    #[test]
    fn conflicts_copies_and_source_aliases() {
        let (root, job) = fixture(false);
        for source in [&job.raw, &job.raw.with_file_name("session.json")] {
            let alias = root.path().join("alias.wav");
            fs::hard_link(source, &alias).unwrap();
            assert!(matches!(
                job.save(Some(&alias), Conflict::Replace),
                Outcome::Failed { .. }
            ));
            fs::remove_file(alias).unwrap();
        }
        fs::write(&job.clean, b"previous").unwrap();
        assert!(matches!(
            job.save(None, Conflict::Ask),
            Outcome::Conflict { .. }
        ));
        assert!(matches!(
            job.save(None, Conflict::KeepBoth),
            Outcome::Saved { .. }
        ));
        assert_eq!(fs::read(&job.clean).unwrap(), b"previous");
        let copy = root.path().join("copy.wav");
        assert!(matches!(
            job.save(Some(&copy), Conflict::Ask),
            Outcome::Saved { .. }
        ));
        let data: Value =
            serde_json::from_slice(&fs::read(job.raw.with_file_name("session.json")).unwrap())
                .unwrap();
        assert_eq!(data["clean"]["file"], "Show-clean-2.wav");
        assert_eq!(data["last_copy"]["file"], json!(copy));
    }

    #[test]
    fn interrupted_replacement_preserves_the_published_render() {
        const CHILD: &str = "RETAKE_EXPORT_FIXTURE";
        if let Some(dir) = std::env::var_os(CHILD) {
            let dir = PathBuf::from(dir);
            let (job, _) = crate::library::manual_export(
                dir.parent().unwrap(),
                dir.file_name().unwrap().to_str().unwrap(),
            )
            .unwrap();
            let _ = job.publish(None, Conflict::Replace, |tmp| {
                fs::write(tmp.path(), b"incomplete")?;
                std::process::exit(23)
            });
            panic!("Expected simulated interruption")
        }
        let (_root, job) = fixture(false);
        assert!(matches!(
            job.save(None, Conflict::Ask),
            Outcome::Saved { .. }
        ));
        let files = || {
            [
                &job.raw,
                &job.clean,
                &job.raw.with_file_name("session.json"),
            ]
            .map(|p| fs::read(p).unwrap())
        };
        let before = files();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "export::tests::interrupted_replacement_preserves_the_published_render",
            ])
            .env(CHILD, job.raw.parent().unwrap())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(23));
        assert_eq!(files(), before);
        assert!(matches!(
            job.save(None, Conflict::Replace),
            Outcome::Saved { .. }
        ));
    }
}
