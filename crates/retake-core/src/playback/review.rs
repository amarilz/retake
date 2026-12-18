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

// Removing a RAW interval collapses it onto one Clean frame. Include
// leading cuts in the offset even though they have no audible join.
pub(super) fn attach_cuts(joins: &mut [Preview], cuts: &[Span]) {
    let mut skipped = 0;
    for cut in cuts {
        let frame = cut.start - skipped;
        let length = cut.end - cut.start;
        skipped += length;
        if let Ok(index) = joins.binary_search_by_key(&frame, |j| j.frame) {
            let join = &mut joins[index];
            if join.retake {
                join.removed += length;
                join.cut_start.get_or_insert(cut.start);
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
    use crate::render::Join;
    #[test]
    fn aligns_raw_cuts_with_clean_positions_after_leading_and_adjacent_discards() {
        let mut joins = super::super::previews(
            vec![
                Join {
                    frame: 10,
                    retake: true,
                    pause: true,
                },
                Join {
                    frame: 20,
                    retake: true,
                    pause: false,
                },
            ],
            30,
            3,
        )
        .unwrap();
        attach_cuts(
            &mut joins,
            &[
                Span { start: 0, end: 5 },
                Span { start: 15, end: 18 },
                Span { start: 18, end: 20 },
                Span { start: 30, end: 42 },
            ],
        );
        assert_eq!((joins[0].cut_start, joins[0].removed), (Some(15), 5));
        assert_eq!((joins[1].cut_start, joins[1].removed), (Some(30), 12));
    }
}
