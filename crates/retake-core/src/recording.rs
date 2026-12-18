//! The recording worker owns both endpoints. Only control requests and
//! snapshots cross the desktop boundary.
use crate::{
    capacity::Budget,
    export::{Conflict, Export, Outcome},
    input::{Capture, Identity, InputFormat},
    meter::Analyzer,
    monitor::Reading,
    raw::{Phase, Raw},
    takes::{Edit, Takes},
};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Serialize)]
pub struct Snapshot {
    pub wav: crate::raw::WavFormat,
    pub input_ready: Option<bool>,
    pub remaining_seconds: u64,
    pub capacity_limit: &'static str,
    pub export: Option<Outcome>,
    #[serde(skip)]
    pub retry: Option<Export>,
    pub phase: Phase,
    pub title: String,
    pub path: PathBuf,
    pub frames: u64,
    pub takes: Takes,
    pub discarded_frames: u64,
    pub last_edit: Option<AppliedEdit>,
    pub reading: Reading,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Status,
    CheckInput,
    Pause,
    Resume,
    Stop,
}

#[derive(Clone, Copy, Serialize)]
pub struct AppliedEdit {
    pub sequence: u64,
    pub action: Edit,
    pub frame: u64,
    pub discarded: u64,
}

// Keep only the newest snapshot if the desktop is busy. The receiver
// releases the slot before serializing or interacting with the webview.
type Latest = Arc<Mutex<Option<Snapshot>>>;
struct Publisher {
    latest: Latest,
    signal: mpsc::SyncSender<()>,
}
pub struct Updates {
    latest: Latest,
    signal: Receiver<()>,
}
impl Iterator for Updates {
    type Item = Snapshot;
    fn next(&mut self) -> Option<Snapshot> {
        while self.signal.recv().is_ok() {
            if let Some(snapshot) = self.latest.lock().unwrap().take() {
                return Some(snapshot);
            }
        }
        None
    }
}

enum Request {
    Subscribe(Publisher),
    Transport(Command, Sender<Snapshot>),
    Edit {
        sequence: u64,
        action: Edit,
        frame: u64,
    },
}

#[derive(Default)]
struct Clock {
    sequence: u64,
    offset: u64,
    cursor: Arc<AtomicU64>,
}

/// Serializes stamping and enqueueing, without waiting for disk or the worker.
/// The audio callback only touches the atomic cursor of its own stream.
#[derive(Clone)]
pub struct Editor {
    clock: Arc<Mutex<Clock>>,
    sender: Sender<Request>,
    wake: crate::wake::Unparker,
}

impl Editor {
    pub fn submit(&self, action: Edit) -> Result<u64, String> {
        let mut clock = self
            .clock
            .lock()
            .map_err(|_| "Recording clock unavailable")?;
        let frame = clock.offset + clock.cursor.load(Ordering::Acquire);
        clock.sequence += 1;
        self.sender
            .send(Request::Edit {
                sequence: clock.sequence,
                action,
                frame,
            })
            .map_err(|_| "Recording stopped")?;
        self.wake.unpark();
        Ok(clock.sequence)
    }
}

pub struct Recording {
    pub editor: Editor,
    worker: Option<thread::JoinHandle<Result<(), String>>>,
}

impl Recording {
    pub fn start(root: PathBuf, title: String, id: String) -> Result<Self, String> {
        let mut format = crate::input::DEFAULT_INPUT;
        let mut original = None;
        Self::spawn(root, title, move || {
            let capture = Capture::open_matching(&id, format, original.as_ref())?;
            if original.is_none() {
                format = InputFormat {
                    rate: capture.rate,
                    channels: capture.channels,
                };
                original = capture
                    .identity
                    .clone()
                    .map(|device| (device, capture.format.clone()));
            }
            Ok(capture)
        })
    }
    fn spawn(
        root: PathBuf,
        title: String,
        mut open: impl FnMut() -> Result<Capture, String> + Send + 'static,
    ) -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel();
        let clock = Arc::new(Mutex::new(Clock::default()));
        let (wait, wake) = crate::wake::pair();
        let editor = Editor {
            wake,
            sender,
            clock: clock.clone(),
        };
        let worker = thread::Builder::new()
            .name("raw-recorder".into())
            .spawn(move || {
                let capture = open()?;
                let raw = Raw::create(&root, &title, capture.rate, capture.channels)?;
                let path = raw.path();
                Session::new(raw, capture, clock)?
                    .run(receiver, wait, open)
                    .map_err(|error| {
                        format!("{error} Check the partial recording at {}", path.display())
                    })
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            editor,
            worker: Some(worker),
        })
    }
    pub fn updates(&self) -> Updates {
        let latest = Latest::default();
        let (signal, receiver) = mpsc::sync_channel(1);
        let publisher = Publisher {
            latest: latest.clone(),
            signal,
        };
        let _ = self.editor.sender.send(Request::Subscribe(publisher));
        self.editor.wake.unpark();
        Updates {
            latest,
            signal: receiver,
        }
    }

    pub fn request(&mut self, command: Command) -> Result<Snapshot, String> {
        let (send, recv) = mpsc::channel();
        let _ = self.editor.sender.send(Request::Transport(command, send));
        self.editor.wake.unpark();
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
    identity: Option<Identity>,
    input_ready: Option<bool>,
    budget: Budget,
    checked: Instant,
    clock: Arc<Mutex<Clock>>,
    last_edit: Option<AppliedEdit>,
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
    fn new(raw: Raw, capture: Capture, clock: Arc<Mutex<Clock>>) -> Result<Self, String> {
        clock.lock().unwrap().cursor = capture.cursor.clone();
        let analyzer = Analyzer::new(capture.rate, capture.channels);
        let budget = Budget::check(raw.path().parent().unwrap(), raw.metadata())?;
        Ok(Self {
            identity: capture.identity.clone(),
            input_ready: None,
            budget,
            checked: Instant::now(),
            clock,
            last_edit: None,
            raw,
            format: capture.format.clone(),
            capture: Some(capture),
            block: vec![0.; analyzer.samples_per_window()],
            analyzer,
            used: 0,
            last_input: Instant::now(),
            last_flush: Instant::now(),
            warning: None,
        })
    }
    fn snapshot(&self) -> Snapshot {
        let m = self.raw.metadata();
        Snapshot {
            wav: crate::raw::WavFormat::new(m.sample_rate, m.channels),
            input_ready: self.input_ready,
            remaining_seconds: self.budget.remaining(m) / u64::from(m.sample_rate),
            capacity_limit: self.budget.reason,
            phase: m.phase,
            export: None,
            retry: None,
            title: m.title.clone(),
            path: self.raw.path(),
            frames: m.total_frames,
            takes: m.takes.clone(),
            discarded_frames: m.takes.discarded(),
            last_edit: self.last_edit,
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
            let remaining = self.budget.remaining(self.raw.metadata());
            if remaining == 0 {
                break;
            }
            let end = self
                .block
                .len()
                .min(self.used + remaining as usize * input.channels as usize);
            match input.read(&mut self.block[self.used..end]) {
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
                if input.identity == self.identity
                    && input.rate == m.sample_rate
                    && input.channels == m.channels
                    && input.format == self.format =>
            {
                self.raw.resume()?;
                {
                    let mut clock = self
                        .clock
                        .lock()
                        .map_err(|_| "Recording clock unavailable")?;
                    clock.offset = self.raw.metadata().total_frames;
                    clock.cursor = input.cursor.clone();
                }
                self.capture = Some(input);
                self.input_ready = None;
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
    fn at_limit(&self) -> bool {
        self.budget.remaining(self.raw.metadata()) <= u64::from(self.raw.metadata().sample_rate) * 2
    }
    fn check_input(
        &mut self,
        probe: impl FnOnce(&Identity, u32, u16, &str) -> bool,
    ) -> Result<(), String> {
        if let Some(device) = &self.identity {
            let m = self.raw.metadata();
            let available = probe(device, m.sample_rate, m.channels, &self.format);
            if !available && self.capture.is_some() {
                self.warning =
                    Some("Original microphone unavailable. Reconnect it to resume.".into());
                self.suspend()?;
            }
            if self.capture.is_none() {
                self.input_ready = Some(available);
            }
        }
        Ok(())
    }

    fn refresh_budget(&mut self) -> Result<(), String> {
        self.budget = Budget::check(self.raw.path().parent().unwrap(), self.raw.metadata())?;
        self.checked = Instant::now();
        Ok(())
    }

    fn tick(&mut self) -> Result<(), String> {
        if self.capture.is_none() {
            return Ok(());
        }
        if self.checked.elapsed() >= Duration::from_secs(1)
            && let Err(error) = self.refresh_budget()
        {
            self.warning = Some(error);
            return self.suspend();
        }
        self.drain()?;
        if self.last_input.elapsed() >= Duration::from_secs(2) {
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
    fn finish(mut self) -> Result<Snapshot, String> {
        self.suspend()?;
        let mut status = self.snapshot();
        let job = Export::new(status.path.clone(), self.raw.metadata());
        status.takes = self.raw.finish()?;
        status.export = Some(job.save(None, Conflict::Ask));
        status.retry = Some(job);
        status.phase = Phase::Stopped;
        Ok(status)
    }
    fn finish_at_limit(self) -> Result<Snapshot, String> {
        let reason = self.budget.reason;
        let mut status = self.finish()?;
        status.warning = Some(format!(
            "Recording stopped safely before the {reason} limit."
        ));
        Ok(status)
    }

    fn run(
        mut self,
        receiver: Receiver<Request>,
        wait: crate::wake::Parker,
        mut open: impl FnMut() -> Result<Capture, String>,
    ) -> Result<(), String> {
        let mut publisher: Option<Publisher> = None;
        let mut last_update = Instant::now();
        let mut published_frames = 0;
        loop {
            let active = self.capture.is_some();
            if let Some(input) = &self.capture {
                input.wake.register(&wait);
            }
            self.tick()?;
            if self.at_limit() {
                let status = self.finish_at_limit()?;
                drop(publisher);
                while let Ok(request) = receiver.recv() {
                    if let Request::Transport(_, reply) = request {
                        let _ = reply.send(status);
                        break;
                    }
                }
                return Ok(());
            }
            let frames = self.raw.metadata().total_frames;
            if let Some(output) = &publisher
                && active
                && (self.capture.is_none()
                    || (frames != published_frames
                        && last_update.elapsed() >= Duration::from_millis(50)))
            {
                let snapshot = self.snapshot();
                *output.latest.lock().unwrap() = Some(snapshot);
                let _ = output.signal.try_send(());
                last_update = Instant::now();
                published_frames = frames;
            }
            // A notification arriving between try_recv and park leaves a token.
            // Only safety deadlines can wake an idle stream without an event.
            let (command, reply) = match receiver.try_recv() {
                Err(TryRecvError::Empty) => {
                    if self.capture.is_some() {
                        let deadline = (self.checked + Duration::from_secs(1))
                            .min(self.last_flush + Duration::from_secs(1))
                            .min(self.last_input + Duration::from_secs(2));
                        wait.park_deadline(deadline);
                    } else {
                        wait.park();
                    }
                    continue;
                }
                Ok(Request::Subscribe(output)) => {
                    publisher = Some(output);
                    continue;
                }
                Ok(Request::Transport(command, reply)) => (command, reply),
                Ok(Request::Edit {
                    sequence,
                    action,
                    frame,
                }) => {
                    // Drain up to at least the published position. Later audio
                    // belongs to the new attempt even if already on disk.
                    if frame > self.raw.metadata().total_frames {
                        self.drain()?;
                    }
                    if let Some(discarded) = self.raw.edit(action, frame)? {
                        self.last_edit = Some(AppliedEdit {
                            sequence,
                            action,
                            frame,
                            discarded,
                        });
                    }
                    continue;
                }

                Err(TryRecvError::Disconnected) => {
                    self.suspend()?;
                    return self.raw.finish().map(|_| ());
                }
            };
            match command {
                Command::Pause => self.suspend()?,
                Command::CheckInput => self.check_input(Identity::available)?,
                Command::Resume if self.capture.is_none() => match self.refresh_budget() {
                    Err(error) => self.warning = Some(error),
                    Ok(()) if self.at_limit() => {
                        let _ = reply.send(self.finish_at_limit()?);
                        return Ok(());
                    }
                    Ok(()) => self.resume(open())?,
                },
                Command::Stop => {
                    let status = self.finish()?;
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
    fn queued_edits_use_capture_positions_even_when_writer_is_behind() {
        use Edit::*;
        let dir = tempfile::tempdir().unwrap();
        let raw = Raw::create(dir.path(), "delayed", 48000, 2).unwrap();
        // Frames are long enough for the 2400-frame key margins at 48 kHz.
        let capture = Capture::synthetic(48000, 2, &vec![0.5; 64000], 64000, false);
        let cursor = capture.cursor.clone();
        let (sender, receiver) = mpsc::channel();
        let (wait, wake) = crate::wake::pair();
        let editor = Editor {
            wake,
            sender,
            clock: Arc::default(),
        };
        let session = Session::new(raw, capture, editor.clock.clone()).unwrap();
        // Hold the worker until all callbacks and commands have arrived.
        for (frame, action) in [
            (10000, Checkpoint),
            (20000, Checkpoint),
            (23000, Retake),
            (26000, Retake),
            (28000, Extended),
        ] {
            cursor.store(frame, Ordering::Release);
            editor.submit(action).unwrap();
        }
        cursor.store(32000, Ordering::Release);
        let (tx, rx) = mpsc::channel();
        editor.sender.send(Request::Transport(Stop, tx)).unwrap();
        session.run(receiver, wait, || unreachable!()).unwrap();
        let stopped = rx.recv().unwrap();
        assert_eq!(stopped.frames - stopped.discarded_frames, 14000);
        assert_eq!(stopped.takes.confirmed()[1].start, 28000);
        assert_eq!(stopped.takes.attempt_start(), 32000);
        let last = stopped.last_edit.unwrap();
        assert_eq!(
            (last.sequence, last.frame, last.discarded),
            (5, 28000, 12000)
        );
        assert_eq!(WavReader::open(&stopped.path).unwrap().duration(), 32000);
        let Some(Outcome::Saved {
            path,
            warning: None,
        }) = stopped.export
        else {
            panic!("Expected automatic export")
        };
        let clean = WavReader::open(path).unwrap();
        // Both kept runs lose a 50 ms key margin at the join.
        assert_eq!(clean.duration(), 14000 - 2 * 2400);
        assert_eq!(clean.spec().channels, 2);
        let data: serde_json::Value = serde_json::from_slice(
            &std::fs::read(stopped.path.with_file_name("session.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(data["clean"]["render"]["fade_ms"], 10);
        assert_eq!(data["clean"]["render"]["margin_ms"], 50);
        assert_eq!(
            data["clean"]["render"]["joins"],
            serde_json::json!([{"frame":7600,"pause":false,"retake":true}])
        );
    }

    #[test]
    fn pause_preserves_the_clock_and_same_frame_submission_order() {
        let dir = tempfile::tempdir().unwrap();
        let mut recording = Recording::spawn(dir.path().into(), "pause".into(), || {
            Ok(Capture::synthetic(48000, 2, &[0.; 6], 6, false))
        })
        .unwrap();
        for expected in [3, 6] {
            if expected == 6 {
                recording.request(Resume).unwrap();
            }
            assert_eq!(recording.request(Pause).unwrap().frames, expected);
            recording.editor.submit(Edit::Checkpoint).unwrap();
            recording.editor.submit(Edit::Retake).unwrap();
        }
        for _ in 0..3 {
            recording.editor.submit(Edit::Extended).unwrap();
        }
        let stopped = recording.request(Stop).unwrap();
        assert_eq!(stopped.takes.retakes(), 2);
        assert_eq!(stopped.last_edit.unwrap().sequence, 6);
        assert_eq!(stopped.discarded_frames, 6);
        assert!(matches!(stopped.export, Some(Outcome::Empty)));
        assert!(stopped.takes.confirmed().is_empty());
    }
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
    fn low_capacity_stops_without_an_explicit_stop_command() {
        let dir = tempfile::tempdir().unwrap();
        let raw = Raw::create(dir.path(), "Limit", 48000, 1).unwrap();
        let input = Capture::synthetic(48000, 1, &[0.1; 12], 16, false);
        let mut session = Session::new(raw, input, Arc::default()).unwrap();
        session.budget = Budget {
            limit: 10,
            reason: "WAV size",
        };
        let (send, recv) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        send.send(Request::Transport(Status, tx)).unwrap();
        session
            .run(recv, crate::wake::pair().0, || unreachable!())
            .unwrap();
        let status = rx.recv().unwrap();
        assert_eq!(status.phase, Phase::Stopped);
        assert_eq!(status.frames, 10);
        assert!(status.warning.unwrap().contains("WAV size"));
        assert_eq!(WavReader::open(status.path).unwrap().duration(), 10);
        assert!(matches!(status.export, Some(Outcome::Saved { .. })));
    }
    #[test]
    fn device_events_suspend_only_on_loss_and_never_auto_resume() {
        let root = tempfile::tempdir().unwrap();
        let raw = Raw::create(root.path(), "Events", 48000, 1).unwrap();
        let mut input = Capture::synthetic(48000, 1, &[0.1; 2], 8, false);
        input.identity = Some(Identity {
            id: "jack".into(),
            name: "Lavalier".into(),
        });
        let mut session = Session::new(raw, input, Arc::default()).unwrap();
        session.check_input(|_, _, _, _| true).unwrap();
        assert_eq!(session.snapshot().phase, Phase::Recording);
        session
            .check_input(|device, rate, channels, format| {
                assert_eq!(device.id, "jack");
                assert_eq!((rate, channels), (48000, 1));
                assert!(!format.is_empty());
                false
            })
            .unwrap();
        assert_eq!(session.snapshot().phase, Phase::Paused);
        session.checked = Instant::now() - Duration::from_secs(60);
        let before = session.checked;
        session.tick().unwrap();
        assert_eq!(session.checked, before);
        assert_eq!(session.snapshot().input_ready, Some(false));
        session.check_input(|_, _, _, _| true).unwrap();
        let status = session.snapshot();
        assert_eq!(status.input_ready, Some(true));
        assert_eq!(status.phase, Phase::Paused);
        assert_eq!(status.frames, 2);
    }

    #[test]
    fn samples_wake_the_writer_and_publish_without_status_requests() {
        let root = tempfile::tempdir().unwrap();
        let (capture, mut feed) = Capture::accelerated();
        let mut input = Some(capture);
        let mut worker = Recording::spawn(root.path().into(), "Live".into(), move || {
            Ok(input.take().unwrap())
        })
        .unwrap();
        let updates = worker.updates();
        worker.request(Status).unwrap();
        thread::sleep(Duration::from_millis(60));
        feed(&[0.1; 480]);
        updates
            .signal
            .recv_timeout(Duration::from_millis(500))
            .unwrap();
        assert_eq!(updates.latest.lock().unwrap().take().unwrap().frames, 480);
        assert!(
            updates
                .signal
                .recv_timeout(Duration::from_millis(80))
                .is_err()
        );
        // A fault must wake the writer even when no samples were queued.
        feed(&vec![0.1; 48001]);
        updates
            .signal
            .recv_timeout(Duration::from_millis(500))
            .unwrap();
        let paused = updates.latest.lock().unwrap().take().unwrap();
        assert_eq!(paused.phase, Phase::Paused);
        assert!(paused.warning.unwrap().contains("overflow"));
        worker.request(Stop).unwrap();
        assert!(updates.into_iter().next().is_none());
    }

    #[test]
    fn stalled_stream_suspends_even_without_a_device_event() {
        let root = tempfile::tempdir().unwrap();
        let raw = Raw::create(root.path(), "Stalled", 48000, 1).unwrap();
        let input = Capture::synthetic(48000, 1, &[], 8, false);
        let mut session = Session::new(raw, input, Arc::default()).unwrap();
        session.last_input = Instant::now() - Duration::from_secs(2);
        session.tick().unwrap();
        assert_eq!(session.snapshot().phase, Phase::Paused);
        assert!(session.warning.unwrap().contains("No samples"));
    }

    #[test]
    fn matching_format_alone_cannot_resume_a_different_device() {
        let root = tempfile::tempdir().unwrap();
        let raw = Raw::create(root.path(), "Device", 48000, 1).unwrap();
        let input = |id: &str| {
            let mut c = Capture::synthetic(48000, 1, &[0.1; 2], 8, false);
            c.identity = Some(Identity {
                id: id.into(),
                name: "Jack".into(),
            });
            c
        };
        let mut session = Session::new(raw, input("one"), Arc::default()).unwrap();
        session.suspend().unwrap();
        session.resume(Ok(input("two"))).unwrap();
        assert_eq!(session.snapshot().phase, Phase::Paused);
        assert_eq!(session.snapshot().frames, 2);
        session.resume(Ok(input("one"))).unwrap();
        assert_eq!(session.finish().unwrap().frames, 4);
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

    #[test]
    #[ignore = "Eight seconds of real-time synthetic input"]
    fn paced_recording() {
        let root = tempfile::tempdir().unwrap();
        let (capture, mut feed) = Capture::accelerated();
        let mut input = Some(capture);
        let mut worker = Recording::spawn(root.path().into(), "Paced".into(), move || {
            Ok(input.take().unwrap())
        })
        .unwrap();
        worker.request(Status).unwrap();
        let start = Instant::now();
        for block in 1..=400 {
            std::thread::sleep(Duration::from_millis(block * 20).saturating_sub(start.elapsed()));
            feed(&[0.125; 960]);
        }
        let status = worker.request(Stop).unwrap();
        assert_eq!(status.frames, 384000);
        assert!(status.warning.is_none());
    }

    #[test]
    #[ignore = "Writes about 2 GB of temporary audio. Run in release mode."]
    fn two_hour_recording() {
        let root = tempfile::tempdir().unwrap();
        let (capture, mut feed) = Capture::accelerated();
        let mut input = Some(capture);
        let mut worker = Recording::spawn(root.path().into(), "Long".into(), move || {
            Ok(input.take().unwrap())
        })
        .unwrap();
        worker.request(Status).unwrap();
        let samples = vec![0.125; 48000];
        let mut timings = Vec::new();
        for second in 1..=7200 {
            feed(&samples);
            let now = Instant::now();
            if second % 60 == 59 {
                worker.editor.submit(Edit::Checkpoint).unwrap();
            }
            if second % 60 == 0 {
                worker.editor.submit(Edit::Retake).unwrap();
            }
            let mut s = worker.request(Status).unwrap();
            if s.frames < second * 48000 {
                s = worker.request(Status).unwrap();
            }
            timings.push(now.elapsed());
            assert_eq!(s.phase, Phase::Recording);
            assert_eq!(s.frames, second * 48000);
            assert!(s.reading.meter.waveform.len() <= 600);
        }
        timings.sort();
        let status = worker.request(Stop).unwrap();
        let Some(Outcome::Saved {
            path,
            warning: None,
        }) = status.export
        else {
            panic!("Export failed")
        };
        let raw = WavReader::open(&status.path).unwrap();
        let clean = WavReader::open(path).unwrap();
        assert_eq!(raw.duration(), 345600000);
        // 120 kept runs have 239 key press edges, each trimmed by 2400 frames.
        let frames: u64 = 339840000 - 239 * 2400;
        assert_eq!(u64::from(clean.duration()), frames);
        assert_eq!(status.takes.retakes(), 120);
        let folder = status
            .path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        let mut track = crate::playback::Track::open(root.path(), folder, true).unwrap();
        assert_eq!(track.info.joins.len(), 119);
        assert_eq!(track.read(frames - 1, frames).unwrap().len(), 4);
        eprintln!(
            "RAW {} Clean {} frames, worker p99 {:?}, max {:?}",
            raw.duration(),
            clean.duration(),
            timings[7128],
            timings.last().unwrap()
        );
    }
}
