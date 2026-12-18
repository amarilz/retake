//! Read-only playback in source frames. Never use RAW offsets to review Clean.
mod review;
use crate::{
    library::{child, folder, load, saved_plan, validate_audio},
    raw::Phase,
    render::Join,
};
use hound::WavReader;
pub use review::{Review, Waveforms};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::{fs::File, io::BufReader, path::Path};

const PREVIEW_RADIUS_SECONDS: u64 = 3;
const MAX_SAMPLES: usize = 131072;

#[derive(Debug, Serialize, Clone)]
pub struct Preview {
    pub frame: u64,
    pub start: u64,
    pub end: u64,
    pub pause: bool,
    pub retake: bool,
    pub removed: u64,
    #[serde(skip)]
    cut_start: Option<u64>,
}
fn previews(joins: Vec<Join>, frames: u64, radius: u64) -> Result<Vec<Preview>, String> {
    let mut result: Vec<Preview> = Vec::new();
    for join in joins {
        if join.frame == 0 || join.frame >= frames || (!join.pause && !join.retake) {
            return Err("Invalid Clean join".into());
        }
        if let Some(last) = result.last_mut() {
            if last.frame > join.frame {
                return Err("Unordered Clean joins".into());
            }
            if last.frame == join.frame {
                last.retake |= join.retake;
                last.pause |= join.pause;
                continue;
            }
        }
        result.push(Preview {
            frame: join.frame,
            start: join.frame.saturating_sub(radius),
            end: join.frame.saturating_add(radius).min(frames),
            pause: join.pause,
            retake: join.retake,
            removed: 0,
            cut_start: None,
        });
    }
    Ok(result)
}

#[derive(Serialize, Debug, Clone)]
pub struct TrackInfo {
    pub frames: u64,
    pub rate: u32,
    pub channels: u16,
    pub joins: Vec<Preview>,
}

pub struct Track {
    reader: WavReader<BufReader<File>>,
    pub info: TrackInfo,
    sources: Option<Arc<Mutex<review::Sources>>>,
}

impl Track {
    pub fn open(root: &Path, name: &str, clean: bool) -> Result<Self, String> {
        let dir = folder(root, name)?;
        let (data, m) = load(&dir)?;
        if m.phase != Phase::Stopped {
            return Err("Session is not finalized".into());
        }
        let (path, frames, mut joins, gaps) = if clean {
            let render = &data["clean"]["render"];
            let plan = saved_plan(&data, &m)?;
            let frames = plan.frames;
            if render["frames"].as_u64() != Some(frames) || frames == 0 {
                return Err("No matching Clean render".into());
            }
            let file = data["clean"]["file"].as_str().ok_or("Missing Clean WAV")?;
            let path = child(&dir, file, false)?;
            validate_audio(&path, &m, frames)?;
            let joins: Vec<Join> = serde_json::from_value(render["joins"].clone())
                .map_err(|_| "Invalid Clean join map")?;
            if joins != plan.joins {
                return Err("No matching Clean render".into());
            }
            let gaps = plan.gaps();
            (
                path,
                frames,
                previews(
                    joins,
                    frames,
                    u64::from(m.sample_rate) * PREVIEW_RADIUS_SECONDS,
                )?,
                plan.joins.into_iter().map(|j| j.frame).zip(gaps).collect(),
            )
        } else {
            (
                child(&dir, &m.raw_file, false)?,
                m.total_frames,
                vec![],
                vec![],
            )
        };
        if frames == 0 {
            return Err("No recorded audio".into());
        }
        let sources = if joins.is_empty() {
            None
        } else {
            review::attach_gaps(&mut joins, &gaps);
            Some(Arc::new(Mutex::new(review::Sources::open(
                &path,
                &child(&dir, &m.raw_file, false)?,
            )?)))
        };
        let reader = WavReader::open(path).map_err(|e| e.to_string())?;
        Ok(Self {
            reader,
            sources,
            info: TrackInfo {
                frames,
                rate: m.sample_rate,
                channels: m.channels,
                joins,
            },
        })
    }

    pub fn review(&self, index: usize) -> Result<Review, String> {
        Ok(Review {
            join: self.info.joins.get(index).ok_or("Unknown join")?.clone(),
            sources: self.sources.clone().ok_or("Review unavailable")?,
        })
    }

    /// Return at most 512 KiB of interleaved little-endian float PCM.
    pub fn read(&mut self, start: u64, end: u64) -> Result<Vec<u8>, String> {
        if start >= end || end > self.info.frames {
            return Err("Invalid playback interval".into());
        }
        let channels = usize::from(self.info.channels);
        let frames = (end - start)
            .min(u64::from(self.info.rate).div_ceil(2))
            .min((MAX_SAMPLES / channels) as u64);
        self.reader.seek(start as u32).map_err(|e| e.to_string())?;
        let count = frames as usize * channels;
        let mut bytes = Vec::with_capacity(count * 4);
        for sample in self.reader.samples::<i32>().take(count) {
            let v = sample.map_err(|e| e.to_string())? as f32 / 8388608.;
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        if bytes.len() != count * 4 {
            return Err("Truncated playback data".into());
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_clip_and_combine_shared_reasons() {
        let joins = vec![
            Join {
                frame: 1,
                pause: true,
                retake: false,
            },
            Join {
                frame: 1,
                pause: false,
                retake: true,
            },
            Join {
                frame: 99,
                pause: false,
                retake: true,
            },
        ];
        let p = previews(joins, 100, 30).unwrap();
        assert_eq!(p.len(), 2);
        assert!(p[0].pause && p[0].retake);
        assert_eq!((p[0].start, p[0].end), (0, 31));
        assert_eq!((p[1].start, p[1].end), (69, 100));
        assert!(previews(vec![], 100, 30).unwrap().is_empty());
        assert!(
            previews(
                vec![Join {
                    frame: 100,
                    pause: true,
                    retake: false
                }],
                100,
                30
            )
            .is_err()
        );
    }
}
