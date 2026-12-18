//! A single append-only PCM file and its last durable session snapshot.
use crate::takes::{Edit, Takes};
use chrono::Local;
use hound::{SampleFormat, WavSpec, WavWriter};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, BufWriter},
    path::{Path, PathBuf},
};

const WAV_BITS: u16 = 24;

#[derive(Debug, Serialize)]
pub struct WavFormat {
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub fallback: bool,
}

impl WavFormat {
    pub(crate) fn new(rate: u32, channels: u16) -> Self {
        let preferred = crate::input::DEFAULT_INPUT;
        Self {
            rate,
            channels,
            bits: WAV_BITS,
            fallback: rate != preferred.rate || channels != preferred.channels,
        }
    }
}

pub(crate) const MAX_DATA_BYTES: u64 = u32::MAX as u64 - 128;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Recording,
    Paused,
    Stopped,
}

#[derive(Deserialize, Serialize)]
pub struct Metadata {
    pub(crate) schema_version: u8,
    pub(crate) id: String,
    pub title: String,
    pub(crate) created_at: String,
    pub(crate) raw_file: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub(crate) bits_per_sample: u16,
    pub total_frames: u64,
    pub phase: Phase,
    pub takes: Takes,
    pub(crate) pause_boundaries: Vec<u64>,
}

pub struct Raw {
    directory: PathBuf,
    writer: WavWriter<BufWriter<File>>,
    sync: File,
    metadata: Metadata,
}

pub(crate) fn slug(title: &str) -> String {
    let name = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    // Limit bytes as well as characters for multibyte filesystem names.
    let mut end = name.len().min(120);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 {
        "Session".into()
    } else {
        name[..end].to_owned()
    }
}

fn unique_directory(root: &Path, base: &str) -> io::Result<(String, PathBuf)> {
    fs::create_dir_all(root)?;
    for index in 1u64.. {
        let name = if index == 1 {
            base.to_owned()
        } else {
            format!("{base}-{index}")
        };
        let path = root.join(&name);
        match fs::create_dir(&path) {
            Ok(()) => return Ok((name, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn message(e: impl std::fmt::Display) -> String {
    format!("Cannot save recording: {e}")
}

impl Raw {
    pub fn create(root: &Path, title: &str, rate: u32, channels: u16) -> Result<Self, String> {
        if channels == 0
            || rate == 0
            || channels > 256
            || rate.checked_mul(u32::from(channels) * 3).is_none()
        {
            return Err("Invalid recording format".into());
        }
        let now = Local::now();
        let title = if title.trim().is_empty() {
            now.format("Session %Y-%m-%d %H-%M-%S").to_string()
        } else {
            title.trim().to_owned()
        };
        let safe = slug(&title);
        let (id, directory) =
            unique_directory(root, &format!("{}_{safe}", now.format("%Y-%m-%d_%H-%M")))
                .map_err(message)?;
        let raw_file = format!("{safe}-raw.wav");
        let file = File::create_new(directory.join(&raw_file)).map_err(message)?;
        file.try_lock().map_err(message)?;
        let sync = file.try_clone().map_err(message)?;
        let spec = WavSpec {
            channels,
            sample_rate: rate,
            bits_per_sample: WAV_BITS,
            sample_format: SampleFormat::Int,
        };
        let writer =
            WavWriter::new(BufWriter::with_capacity(65536, file), spec).map_err(message)?;
        let metadata = Metadata {
            schema_version: 2,
            takes: Takes::default(),
            id,
            title,
            created_at: now.to_rfc3339(),
            raw_file,
            sample_rate: rate,
            channels,
            bits_per_sample: WAV_BITS,
            total_frames: 0,
            phase: Phase::Recording,
            pause_boundaries: vec![],
        };
        let mut raw = Self {
            directory,
            writer,
            sync,
            metadata,
        };
        raw.flush()?;
        Ok(raw)
    }
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    pub fn path(&self) -> PathBuf {
        self.directory.join(&self.metadata.raw_file)
    }
    pub fn append(&mut self, samples: &[f32]) -> Result<(), String> {
        let channels = self.metadata.channels as usize;
        if self.metadata.phase != Phase::Recording || !samples.len().is_multiple_of(channels) {
            return Err("Expected complete frames while recording".into());
        }
        let frames = self.metadata.total_frames + (samples.len() / channels) as u64;
        if frames * channels as u64 * 3 > MAX_DATA_BYTES {
            return Err("WAV size limit reached. Start another session.".into());
        }
        for &sample in samples {
            let pcm = (sample * 8388608.0).round().clamp(-8388608., 8388607.) as i32;
            self.writer.write_sample(pcm).map_err(message)?;
        }
        self.metadata.total_frames = frames;
        Ok(())
    }
    fn persist(dir: &Path, data: &Metadata) -> Result<(), String> {
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(message)?;
        serde_json::to_writer_pretty(&mut tmp, data).map_err(message)?;
        tmp.as_file().sync_all().map_err(message)?;
        tmp.persist(dir.join("session.json")).map_err(message)?;
        Ok(())
    }
    pub fn flush(&mut self) -> Result<(), String> {
        self.writer.flush().map_err(message)?;
        self.sync.sync_all().map_err(message)?;
        Self::persist(&self.directory, &self.metadata)
    }
    pub fn edit(&mut self, edit: Edit, at: u64) -> Result<Option<u64>, String> {
        if at > self.metadata.total_frames {
            return Err("Edit exceeds captured audio".into());
        }
        let applied = self.metadata.takes.apply(edit, at);
        if applied.is_some() {
            self.flush()?;
        }
        Ok(applied)
    }

    pub fn pause(&mut self) -> Result<(), String> {
        self.metadata.phase = Phase::Paused;
        self.flush()
    }
    pub fn resume(&mut self) -> Result<(), String> {
        if self.metadata.phase != Phase::Paused {
            return Err("Session is not paused".into());
        }
        let at = self.metadata.total_frames;
        if at > 0 && self.metadata.pause_boundaries.last() != Some(&at) {
            self.metadata.pause_boundaries.push(at);
        }
        self.metadata.phase = Phase::Recording;
        self.flush()
    }
    pub fn finish(mut self) -> Result<Takes, String> {
        self.metadata
            .takes
            .apply(Edit::Checkpoint, self.metadata.total_frames);
        self.writer.finalize().map_err(message)?;
        self.sync.sync_all().map_err(message)?;
        self.metadata.phase = Phase::Stopped;
        Self::persist(&self.directory, &self.metadata)?;
        Ok(self.metadata.takes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collisions_never_reuse_a_directory() {
        let root = tempfile::tempdir().unwrap();
        let (_, first) = unique_directory(root.path(), "same").unwrap();
        let (_, second) = unique_directory(root.path(), "same").unwrap();
        assert_ne!(first, second);
        assert!(first.exists() && second.exists());
        assert_eq!(slug("../../a:/b?"), "a-b");
        assert!(slug(&"語".repeat(90)).len() <= 120);
    }
}
