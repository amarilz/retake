//! Meter-only sessions never retain PCM beyond the current analysis window.
use crate::{
    input::Capture,
    meter::{Analyzer, Meter},
};
use serde::Serialize;
use std::{
    io::Cursor,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const TEST_SECONDS: usize = 5;

#[derive(Clone, Serialize)]
pub struct Reading {
    pub rate: u32,
    pub channels: u16,
    pub format: String,
    pub meter: Meter,
    pub elapsed_ms: u64,
    pub complete: bool,
}

struct TestClip {
    samples: Vec<i16>,
    limit: usize,
}
impl TestClip {
    fn new(rate: u32, channels: u16) -> Self {
        let limit = rate as usize * TEST_SECONDS * channels as usize;
        Self {
            samples: Vec::with_capacity(limit),
            limit,
        }
    }
    fn append(&mut self, values: &[f32]) -> bool {
        let remaining = self.limit - self.samples.len();
        self.samples.extend(
            values
                .iter()
                .take(remaining)
                .map(|s| (s.clamp(-1., 1.) * 32767.).round() as i16),
        );
        self.samples.len() == self.limit
    }
    fn wav(self, rate: u32, channels: u16) -> Result<Vec<u8>, hound::Error> {
        let mut bytes = Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut bytes,
            hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for sample in self.samples {
            writer.write_sample(sample)?;
        }
        writer.finalize()?;
        Ok(bytes.into_inner())
    }
}

#[derive(Default)]
struct Shared {
    reading: Option<Reading>,
    error: Option<String>,
    wav: Option<Vec<u8>>,
}

pub struct Monitor {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Monitor {
    pub fn start(id: String, test: bool) -> Result<Self, String> {
        Self::start_with(
            id,
            test,
            (&crate::preferences::Preferences::default()).into(),
        )
    }
    pub fn start_with(
        id: String,
        test: bool,
        format: crate::input::InputFormat,
    ) -> Result<Self, String> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let state = shared.clone();
        let cancel = stop.clone();
        let worker = thread::Builder::new()
            .name("input-monitor".into())
            .spawn(move || {
                if let Err(error) = run(&id, test, format, &state, &cancel)
                    && let Ok(mut data) = state.lock()
                {
                    data.error = Some(error);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            shared,
            stop,
            worker: Some(worker),
        })
    }
    pub fn reading(&self) -> Result<Option<Reading>, String> {
        let state = self.shared.lock().map_err(|_| "Monitor unavailable")?;
        if let Some(error) = &state.error {
            return Err(error.clone());
        }
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) && state.wav.is_none() {
            return Err("Input monitor stopped".into());
        }
        Ok(state.reading.clone())
    }
    pub fn take_clip(self) -> Result<Vec<u8>, String> {
        let mut state = self.shared.lock().map_err(|_| "Monitor unavailable")?;
        state
            .wav
            .take()
            .ok_or_else(|| "Test clip unavailable".into())
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn run(
    id: &str,
    test: bool,
    format: crate::input::InputFormat,
    shared: &Mutex<Shared>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut capture = Capture::open(id, format)?;
    let (rate, channels) = (capture.rate, capture.channels);
    let mut analyzer = Analyzer::new(rate, channels);
    let mut block = vec![0.; analyzer.samples_per_window()];
    let mut used = 0;
    let mut frames = 0u64;
    let mut clip = test.then(|| TestClip::new(rate, channels));
    let mut latest = Instant::now();
    let mut reading = Reading {
        rate,
        channels,
        format: capture.format.clone(),
        meter: Meter::default(),
        elapsed_ms: 0,
        complete: false,
    };
    while !stop.load(Ordering::Acquire) {
        let n = capture.read(&mut block[used..])?;
        if n == 0 {
            if latest.elapsed() > Duration::from_secs(2) {
                return Err(
                    "No samples received. Check microphone access and reconnect the input.".into(),
                );
            }
            thread::sleep(Duration::from_millis(4));
            continue;
        }
        latest = Instant::now();
        used += n;
        if used != block.len() {
            continue;
        }
        used = 0;
        frames += (block.len() / usize::from(channels)) as u64;
        analyzer.process(&block);
        reading.elapsed_ms = frames * 1000 / u64::from(rate);
        reading.meter.clone_from(&analyzer.meter);
        if clip.as_mut().is_some_and(|c| c.append(&block)) {
            drop(capture);
            let wav = clip
                .take()
                .unwrap()
                .wav(rate, channels)
                .map_err(|e| e.to_string())?;
            reading.complete = true;
            let mut state = shared.lock().map_err(|_| "Monitor unavailable")?;
            state.wav = Some(wav);
            state.reading = Some(reading);
            return Ok(());
        }
        shared.lock().map_err(|_| "Monitor unavailable")?.reading = Some(reading.clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_wav_is_bounded_and_preserves_interleaving() {
        let mut clip = TestClip::new(44100, 2);
        assert!(!clip.append(&[0.5, -0.5]));
        assert!(clip.append(&vec![0.; 44100 * 2 * 6]));
        let bytes = clip.wav(44100, 2).unwrap();
        let mut reader = hound::WavReader::new(Cursor::new(bytes)).unwrap();
        assert_eq!(reader.duration(), 44100 * 5);
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(
            reader
                .samples::<i16>()
                .take(2)
                .map(Result::unwrap)
                .collect::<Vec<_>>(),
            [16384, -16384]
        );
    }
    #[test]
    fn cancellation_joins_worker_and_releases_test_data() {
        let shared = Arc::new(Mutex::new(Shared {
            wav: Some(vec![1]),
            ..Default::default()
        }));
        let weak = Arc::downgrade(&shared);
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let worker = thread::spawn(move || {
            while !flag.load(Ordering::Acquire) {
                thread::yield_now()
            }
        });
        drop(Monitor {
            shared,
            stop: stop.clone(),
            worker: Some(worker),
        });
        assert!(stop.load(Ordering::Acquire));
        assert!(weak.upgrade().is_none());
    }
}
