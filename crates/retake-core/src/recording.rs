//! The recording worker owns both endpoints. Only control requests and
//! snapshots cross the desktop boundary.
use crate::{
    input::Capture,
    meter::Analyzer,
    monitor::Reading,
    raw::{Phase, Raw},
};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

#[derive(Serialize)]
pub struct Snapshot {
    pub phase: Phase,
    pub title: String,
    pub path: PathBuf,
    pub frames: u64,
    pub reading: Reading,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Status,
    Pause,
    Resume,
    Stop,
}

type Request = (Command, Sender<Snapshot>);
pub struct Recording {
    sender: Sender<Request>,
    worker: Option<thread::JoinHandle<Result<(), String>>>,
}

impl Recording {
    pub fn start(root: PathBuf, title: String, id: String) -> Result<Self, String> {
        Self::spawn(root, title, move || Capture::open(&id))
    }
    fn spawn(
        root: PathBuf,
        title: String,
        mut open: impl FnMut() -> Result<Capture, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("raw-recorder".into())
            .spawn(move || {
                let capture = open()?;
                let raw = Raw::create(&root, &title, capture.rate, capture.channels)?;
                let path = raw.path();
                Session::new(raw, capture)
                    .run(receiver, open)
                    .map_err(|error| {
                        format!("{error} Check the partial recording at {}", path.display())
                    })
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sender,
            worker: Some(worker),
        })
    }
    pub fn request(&mut self, command: Command) -> Result<Snapshot, String> {
        let (send, recv) = mpsc::channel();
        let _ = self.sender.send((command, send));
        if let Ok(status) = recv.recv() {
            return Ok(status);
        }
        self.join()?;
        Err("Recording has already stopped".into())
    }
    fn join(&mut self) -> Result<(), String> {
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| "Recording worker failed")??;
        }
        Ok(())
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.request(Command::Stop);
            let _ = self.join();
        }
    }
}

struct Session {
    raw: Raw,
    capture: Option<Capture>,
    format: String,
    analyzer: Analyzer,
    block: Vec<f32>,
    used: usize,
    last_input: Instant,
    last_flush: Instant,
    warning: Option<String>,
}

impl Session {
    fn new(raw: Raw, capture: Capture) -> Self {
        let analyzer = Analyzer::new(capture.rate, capture.channels);
        Self {
            raw,
            format: capture.format.clone(),
            capture: Some(capture),
            block: vec![0.; analyzer.samples_per_window()],
            analyzer,
            used: 0,
            last_input: Instant::now(),
            last_flush: Instant::now(),
            warning: None,
        }
    }
    fn snapshot(&self) -> Snapshot {
        let m = self.raw.metadata();
        Snapshot {
            phase: m.phase,
            title: m.title.clone(),
            path: self.raw.path(),
            frames: m.total_frames,
            warning: self.warning.clone(),
            reading: Reading {
                rate: m.sample_rate,
                channels: m.channels,
                format: self.format.clone(),
                elapsed_ms: m.total_frames * 1000 / u64::from(m.sample_rate),
                complete: false,
                meter: self.analyzer.meter.clone(),
            },
        }
    }
    fn drain(&mut self) -> Result<(), String> {
        let Some(input) = self.capture.as_mut() else {
            return Ok(());
        };
        loop {
            match input.read(&mut self.block[self.used..]) {
                Ok(0) => break,
                Ok(n) => {
                    self.last_input = Instant::now();
                    self.raw.append(&self.block[self.used..self.used + n])?;
                    self.used += n;
                    if self.used == self.block.len() {
                        self.analyzer.process(&self.block);
                        self.used = 0;
                    }
                }
                Err(error) => {
                    self.warning = Some(error);
                    break;
                }
            }
        }
        Ok(())
    }
    fn suspend(&mut self) -> Result<(), String> {
        if let Some(input) = self.capture.as_mut() {
            input.close();
            self.drain()?;
            self.capture = None;
            self.used = 0;
            self.raw.pause()?;
        }
        Ok(())
    }
    fn resume(&mut self, input: Result<Capture, String>) -> Result<(), String> {
        let m = self.raw.metadata();
        match input {
            Ok(input)
                if input.rate == m.sample_rate
                    && input.channels == m.channels
                    && input.format == self.format =>
            {
                self.raw.resume()?;
                self.capture = Some(input);
                self.warning = None;
                self.last_input = Instant::now();
                self.last_flush = Instant::now();
            }
            Ok(_) => {
                self.warning =
                    Some("Reconnect the original microphone with the same format.".into())
            }
            Err(e) => self.warning = Some(e),
        }
        Ok(())
    }
    fn tick(&mut self) -> Result<(), String> {
        if self.capture.is_none() {
            return Ok(());
        }
        self.drain()?;
        if self.last_input.elapsed() > Duration::from_secs(2) {
            self.warning =
                Some("No samples received. Check the microphone before resuming.".into());
        }
        if self.warning.is_some() {
            self.suspend()?;
        } else if self.last_flush.elapsed() >= Duration::from_secs(1) {
            self.raw.flush()?;
            self.last_flush = Instant::now();
        }
        Ok(())
    }
    fn run(
        mut self,
        receiver: Receiver<Request>,
        mut open: impl FnMut() -> Result<Capture, String>,
    ) -> Result<(), String> {
        loop {
            self.tick()?;
            let (command, reply) = match receiver.recv_timeout(Duration::from_millis(5)) {
                Ok(pair) => pair,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    self.suspend()?;
                    return self.raw.finish();
                }
            };
            match command {
                Command::Pause => self.suspend()?,
                Command::Resume if self.capture.is_none() => self.resume(open())?,
                Command::Stop => {
                    self.suspend()?;
                    let mut status = self.snapshot();
                    self.raw.finish()?;
                    status.phase = Phase::Stopped;
                    let _ = reply.send(status);
                    return Ok(());
                }
                _ => {}
            }
            let _ = reply.send(self.snapshot());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::*;
    use hound::WavReader;
    #[test]
    fn slow_consumer_drains_prefix_and_pauses_on_overflow() {
        let dir = tempfile::tempdir().unwrap();
        let mut worker = Recording::spawn(dir.path().into(), "slow".into(), || {
            Ok(Capture::synthetic(48000, 2, &[0.5; 10], 6, false))
        })
        .unwrap();
        let status = worker.request(Status).unwrap();
        assert_eq!(status.phase, Phase::Paused);
        assert!(status.warning.unwrap().contains("overflow"));
        assert_eq!(status.frames, 3);
        assert_eq!(
            WavReader::open(worker.request(Stop).unwrap().path)
                .unwrap()
                .duration(),
            3
        );
    }
    #[test]
    fn disconnect_requires_manual_compatible_resume() {
        let dir = tempfile::tempdir().unwrap();
        let mut streams = vec![
            Capture::synthetic(44100, 1, &[0.5; 5], 8, true),
            Capture::synthetic(48000, 1, &[0.; 4], 8, false),
            Capture::synthetic(44100, 1, &[-0.5; 3], 8, false),
        ]
        .into_iter();
        let mut worker = Recording::spawn(dir.path().into(), "loss".into(), move || {
            Ok(streams.next().unwrap())
        })
        .unwrap();
        let paused = worker.request(Status).unwrap();
        assert_eq!(paused.phase, Phase::Paused);
        assert!(paused.warning.unwrap().contains("disconnected"));
        assert_eq!(worker.request(Resume).unwrap().phase, Phase::Paused);
        assert_eq!(worker.request(Resume).unwrap().phase, Phase::Recording);
        let saved = worker.request(Stop).unwrap();
        assert_eq!(saved.frames, 8);
        let mut wav = WavReader::open(saved.path).unwrap();
        assert_eq!(
            wav.samples::<i32>().map(Result::unwrap).collect::<Vec<_>>(),
            [
                4194304, 4194304, 4194304, 4194304, 4194304, -4194304, -4194304, -4194304
            ]
        );
    }
    #[test]
    fn paused_worker_excludes_time_and_drains_short_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut worker = Recording::spawn(dir.path().into(), "pause".into(), || {
            Ok(Capture::synthetic(48000, 2, &[0.; 14], 16, false))
        })
        .unwrap();
        assert_eq!(worker.request(Pause).unwrap().frames, 7);
        assert_eq!(worker.request(Status).unwrap().frames, 7);
        worker.request(Resume).unwrap();
        assert_eq!(worker.request(Stop).unwrap().frames, 14);
    }
    #[test]
    fn missing_device_creates_no_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut worker = Recording::spawn(dir.path().into(), "missing".into(), || {
            Err("No input".into())
        })
        .unwrap();
        assert_eq!(worker.request(Status).err().unwrap(), "No input");
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
