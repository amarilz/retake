//! Frame-exact Clean rendering. Only the two edges of a kept run need buffering.
use crate::takes::{Span, Takes};
use hound::{WavReader, WavWriter};
use serde::Serialize;
use std::io::{Read, Seek, Write};

/// Audio dropped next to every cut or pause made with a key, so key clicks
/// stay out of Clean.
pub(crate) const KEY_MARGIN_MS: u16 = 50;

#[derive(Debug, Clone, serde::Deserialize, Serialize, PartialEq, Eq)]
pub struct Join {
    pub frame: u64,
    pub retake: bool,
    pub pause: bool,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub frames: u64,
    pub joins: Vec<Join>,
    pub fade_ms: u16,
    pub margin_ms: u16,
    #[serde(skip)]
    runs: Vec<Span>,
    #[serde(skip)]
    total: u64,
}

impl Plan {
    pub fn new(
        total: u64,
        takes: &Takes,
        pauses: &[u64],
        fade_ms: u16,
        margin_ms: u16,
        rate: u32,
    ) -> Self {
        let margin = u64::from(rate) * u64::from(margin_ms) / 1000;
        let mut plan = Self {
            frames: 0,
            joins: vec![],
            runs: vec![],
            total,
            fade_ms,
            margin_ms,
        };
        let mut kept = vec![];
        let mut start = 0;
        for cut in takes.rejected().iter().chain([&Span {
            start: total,
            end: total,
        }]) {
            let end = cut.start;
            let first = pauses.partition_point(|&p| p <= start);
            for &p in pauses[first..].iter().take_while(|&&p| p < end) {
                kept.push(Span { start, end: p });
                start = p;
            }
            kept.push(Span { start, end });
            start = cut.end;
        }
        // Every run edge except the recording bounds comes from a key press.
        let mut prev: Option<Span> = None;
        for run in kept.into_iter().filter(|run| run.start < run.end) {
            let trimmed = Span {
                start: if run.start > 0 { run.start + margin } else { 0 },
                end: if run.end < total {
                    run.end.saturating_sub(margin)
                } else {
                    total
                },
            };
            if trimmed.start >= trimmed.end {
                continue;
            }
            if let Some(prev) = prev {
                plan.joins.push(Join {
                    frame: plan.frames,
                    retake: takes
                        .rejected()
                        .iter()
                        .any(|cut| cut.start < run.start && cut.end > prev.end),
                    pause: pauses.binary_search(&prev.end).is_ok()
                        || pauses.binary_search(&run.start).is_ok(),
                });
            }
            plan.frames += trimmed.end - trimmed.start;
            plan.runs.push(trimmed);
            prev = Some(run);
        }
        plan
    }

    /// RAW frames removed at each join, in join order.
    pub fn gaps(&self) -> Vec<Span> {
        self.runs
            .windows(2)
            .map(|pair| Span {
                start: pair[0].end,
                end: pair[1].start,
            })
            .collect()
    }

    pub fn render<R: Read + Seek, W: Write + Seek>(
        &self,
        reader: &mut WavReader<R>,
        dest: W,
    ) -> hound::Result<()> {
        if u64::from(reader.duration()) != self.total {
            return Err(hound::Error::FormatError("Unexpected RAW length"));
        }
        let spec = reader.spec();
        let channels = usize::from(spec.channels);
        let limit =
            (u64::from(spec.sample_rate) * u64::from(self.fade_ms.min(100)) / 1000) as usize;
        let mut writer = WavWriter::new(dest, spec)?;
        for (index, run) in self.runs.iter().enumerate() {
            reader.seek(run.start as u32)?;
            let mut input = reader.samples::<i32>();
            let len = (run.end - run.start) as usize;
            let left = index.checked_sub(1).map(|i| &self.joins[i]);
            let right = self.joins.get(index);
            let edge = limit.min(if left.is_some() && right.is_some() {
                len / 2
            } else {
                len
            });
            let head = if left.is_some() { edge } else { 0 };
            let tail = if right.is_some() {
                edge.min(len - head)
            } else {
                0
            };
            let emit = |writer: &mut WavWriter<W>,
                        input: &mut hound::WavSamples<'_, R, i32>,
                        n: usize,
                        join: Option<&Join>,
                        reverse: bool|
             -> hound::Result<()> {
                let mut samples = input
                    .by_ref()
                    .take(n * channels)
                    .collect::<hound::Result<Vec<_>>>()?;
                if let Some(j) = join {
                    fade(&mut samples, channels, reverse, j.retake);
                }
                for v in samples {
                    writer.write_sample(v)?;
                }
                Ok(())
            };
            emit(&mut writer, &mut input, head, left, false)?;
            for _ in 0..(len - head - tail) * channels {
                writer.write_sample(
                    input
                        .next()
                        .ok_or(hound::Error::FormatError("Truncated RAW"))??,
                )?;
            }
            emit(&mut writer, &mut input, tail, right, true)?;
        }
        writer.finalize()
    }
}

// Measure peak magnitude across channels and start the ramp at a quiet
// frame in the outer half. Never shift a cut or borrow rejected samples.
fn fade(samples: &mut [i32], channels: usize, reverse: bool, adaptive: bool) {
    let frames = samples.len() / channels;
    if frames == 0 {
        return;
    }
    let distance = |i: usize| if reverse { frames - 1 - i } else { i };
    let width = if adaptive {
        (frames / 2..frames)
            .rev()
            .min_by_key(|&d| {
                let i = distance(d) * channels;
                samples[i..i + channels]
                    .iter()
                    .map(|v| v.unsigned_abs())
                    .max()
            })
            .unwrap()
    } else {
        frames - 1
    };
    for (i, frame) in samples.chunks_exact_mut(channels).enumerate() {
        let d = distance(i);
        if d > width {
            continue;
        }
        for sample in frame {
            *sample = (f64::from(*sample) * d as f64 / width.max(1) as f64).round() as i32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::takes::Edit::*;
    use std::io::Cursor;
    fn run(
        samples: &[i32],
        channels: u16,
        edits: &[(crate::takes::Edit, u64)],
        pauses: &[u64],
    ) -> (Vec<i32>, Plan) {
        run_with_margin(samples, channels, edits, pauses, 0)
    }
    // At 1000 Hz one millisecond is one frame.
    fn run_with_margin(
        samples: &[i32],
        channels: u16,
        edits: &[(crate::takes::Edit, u64)],
        pauses: &[u64],
        margin_ms: u16,
    ) -> (Vec<i32>, Plan) {
        let mut takes = Takes::default();
        for &(edit, frame) in edits {
            takes.apply(edit, frame);
        }
        let plan = Plan::new(
            samples.len() as u64 / u64::from(channels),
            &takes,
            pauses,
            5,
            margin_ms,
            1000,
        );
        let spec = hound::WavSpec {
            channels,
            sample_rate: 1000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        let mut raw = Cursor::new(Vec::new());
        let mut writer = WavWriter::new(&mut raw, spec).unwrap();
        for &v in samples {
            writer.write_sample(v).unwrap();
        }
        writer.finalize().unwrap();
        raw.set_position(0);
        let mut out = Cursor::new(Vec::new());
        plan.render(&mut WavReader::new(raw).unwrap(), &mut out)
            .unwrap();
        out.set_position(0);
        let reader = WavReader::new(out).unwrap();
        assert_eq!(reader.spec(), spec);
        assert_eq!(u64::from(reader.duration()), plan.frames);
        (reader.into_samples().map(Result::unwrap).collect(), plan)
    }
    #[test]
    fn checkpoints_and_outer_cuts_are_transparent() {
        let audio = [1, -2, 3, 4, 5, 6];
        assert_eq!(run(&audio, 1, &[(Checkpoint, 2)], &[]).0, audio);
        let (out, p) = run(&audio, 1, &[(Retake, 1), (Checkpoint, 5), (Retake, 6)], &[]);
        assert_eq!(out, &audio[1..5]);
        assert!(p.joins.is_empty());
    }
    #[test]
    fn merged_cuts_share_one_clean_marker_with_boundary_pauses() {
        let (out, p) = run(
            &[100; 14],
            1,
            &[(Checkpoint, 5), (Retake, 7), (Retake, 9)],
            &[5, 6, 9],
        );
        assert_eq!(out, [100, 75, 50, 25, 0, 0, 25, 50, 75, 100]);
        assert_eq!(
            p.joins,
            [Join {
                frame: 5,
                retake: true,
                pause: true
            }]
        );
    }
    #[test]
    fn stereo_pause_clamps_both_sides() {
        let (out, p) = run(&[20, -10, 20, -10, 30, -15, 30, -15], 2, &[], &[2]);
        assert_eq!(out, [20, -10, 0, 0, 0, 0, 30, -15]);
        assert!(!p.joins[0].retake && p.joins[0].pause);
    }
    #[test]
    fn quiet_anchor_shortens_only_the_retained_ramp() {
        let (out, _) = run(
            &[90, 1, 90, 90, 90, 999, 80, 80],
            1,
            &[(Checkpoint, 5), (Retake, 6)],
            &[],
        );
        assert_eq!(out, [90, 1, 60, 30, 0, 0, 80]);
    }
    #[test]
    fn margins_trim_key_press_edges_but_not_the_recording_bounds() {
        let audio: Vec<i32> = (1..=40).collect();
        // Checkpoint at 10, retake at 20 discards 10..20; stop at 40.
        let (out, p) = run_with_margin(&audio, 1, &[(Checkpoint, 10), (Retake, 20)], &[], 3);
        assert_eq!(p.margin_ms, 3);
        assert_eq!(p.frames, 7 + 17);
        // The 5-frame join fade covers out[2..12].
        assert_eq!(&out[..2], &audio[..2]);
        assert_eq!(&out[12..], &audio[28..]);
        assert_eq!(
            p.joins,
            [Join {
                frame: 7,
                retake: true,
                pause: false
            }]
        );
        assert_eq!(p.gaps(), [Span { start: 7, end: 23 }]);
    }
    #[test]
    fn margins_trim_both_sides_of_a_pause_and_leading_or_trailing_cuts() {
        let (_, p) = run_with_margin(&[100; 40], 1, &[], &[20], 2);
        assert_eq!(p.gaps(), [Span { start: 18, end: 22 }]);
        assert!(p.joins[0].pause && !p.joins[0].retake);
        // A retake before any checkpoint and a retake right before Stop leave
        // one run whose two key press edges are both trimmed.
        let (out, p) = run_with_margin(
            &[100; 35],
            1,
            &[(Retake, 5), (Checkpoint, 30), (Retake, 35)],
            &[],
            2,
        );
        assert!(p.joins.is_empty());
        assert_eq!(out, [100; 21]);
    }
    #[test]
    fn runs_shorter_than_both_margins_disappear_and_merge_their_joins() {
        let audio = [100; 60];
        // Pauses at 20 and 24 leave a 4-frame run that two 3-frame margins remove.
        let (_, p) = run_with_margin(&audio, 1, &[], &[20, 24], 3);
        assert_eq!(p.gaps(), [Span { start: 17, end: 27 }]);
        assert_eq!(p.joins.len(), 1);
        assert!(p.joins[0].pause && !p.joins[0].retake);
        assert_eq!(p.frames, 60 - 10);
    }
}
