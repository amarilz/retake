//! Waveforms are sampled on demand, independently of the audio playback cursor.
use super::Preview;
use crate::takes::Span;
use hound::WavReader;
use serde::Serialize;
use std::{
    fs::File,
    io::BufReader,
    path::Path,
    sync::{Arc, Mutex},
};

type Reader = WavReader<BufReader<File>>;
pub(super) struct Sources {
    clean: Reader,
    raw: Reader,
}

impl Sources {
    pub(super) fn open(clean: &Path, raw: &Path) -> Result<Self, String> {
        Ok(Self {
            clean: WavReader::open(clean).map_err(|e| e.to_string())?,
            raw: WavReader::open(raw).map_err(|e| e.to_string())?,
        })
    }
}

// Each join collapses one RAW interval, key margins included, onto its
// Clean frame. Only retake joins show the removed audio.
pub(super) fn attach_gaps(joins: &mut [Preview], gaps: &[(u64, Span)]) {
    for &(frame, gap) in gaps {
        if let Ok(index) = joins.binary_search_by_key(&frame, |j| j.frame) {
            let join = &mut joins[index];
            if join.retake {
                join.removed += gap.end - gap.start;
                join.cut_start.get_or_insert(gap.start);
            }
        }
    }
}

pub struct Review {
    pub(super) sources: Arc<Mutex<Sources>>,
    pub(super) join: Preview,
}

#[derive(Serialize)]
pub struct Waveforms {
    pub before: Vec<f32>,
    pub cut: Vec<f32>,
    pub after: Vec<f32>,
}

impl Review {
    pub fn waveforms(self) -> Result<Waveforms, String> {
        let mut sources = self.sources.lock().map_err(|_| "Review unavailable")?;
        let j = self.join;
        Ok(Waveforms {
            before: peaks(&mut sources.clean, j.start, j.frame)?,
            cut: match j.cut_start {
                Some(start) => peaks(&mut sources.raw, start, start + j.removed)?,
                None => vec![],
            },
            after: peaks(&mut sources.clean, j.frame, j.end)?,
        })
    }
}

fn peaks(reader: &mut Reader, start: u64, end: u64) -> Result<Vec<f32>, String> {
    let channels = u64::from(reader.spec().channels);
    let len = end - start;
    let bins = len.min(120);
    let mut result = Vec::with_capacity(bins as usize);
    // Bound disk work even when a retake discarded hours of audio.
    let max_frames = (4096 / channels).max(1);
    for i in 0..bins {
        let first = start + i * len / bins;
        let size = start + (i + 1) * len / bins - first;
        let count = size.min(max_frames);
        reader
            .seek((first + (size - count) / 2) as u32)
            .map_err(|e| e.to_string())?;
        let mut peak = 0.0_f32;
        let mut samples = reader.samples::<i32>();
        for _ in 0..count * channels {
            let sample = samples
                .next()
                .ok_or("Truncated review audio")?
                .map_err(|e| e.to_string())?;
            peak = peak.max((sample as f32).abs() / 8388608.);
        }
        result.push(peak);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        render::Plan,
        takes::{Edit::*, Takes},
    };
    fn reviewed(margin_ms: u16) -> Vec<Preview> {
        let mut takes = Takes::default();
        for (edit, at) in [
            (Retake, 5),
            (Checkpoint, 15),
            (Retake, 20),
            (Checkpoint, 30),
            (Retake, 42),
        ] {
            takes.apply(edit, at);
        }
        // 1000 Hz, so one millisecond is one frame. Pause at the checkpoint 15.
        let plan = Plan::new(52, &takes, &[15], 10, margin_ms, 1000);
        let mut joins = super::super::previews(plan.joins.clone(), plan.frames, 3).unwrap();
        let gaps: Vec<_> = plan
            .joins
            .iter()
            .map(|j| j.frame)
            .zip(plan.gaps())
            .collect();
        attach_gaps(&mut joins, &gaps);
        joins
    }
    #[test]
    fn aligns_raw_cuts_with_clean_positions_after_leading_and_adjacent_discards() {
        let joins = reviewed(0);
        assert_eq!(joins.iter().map(|j| j.frame).collect::<Vec<_>>(), [10, 20]);
        assert!(joins[0].pause && joins[0].retake);
        assert_eq!((joins[0].cut_start, joins[0].removed), (Some(15), 5));
        assert_eq!((joins[1].cut_start, joins[1].removed), (Some(30), 12));
    }
    #[test]
    fn removed_audio_includes_the_key_margins() {
        let joins = reviewed(2);
        assert_eq!(joins.iter().map(|j| j.frame).collect::<Vec<_>>(), [6, 12]);
        assert_eq!((joins[0].cut_start, joins[0].removed), (Some(13), 9));
        assert_eq!((joins[1].cut_start, joins[1].removed), (Some(28), 16));
    }
}
