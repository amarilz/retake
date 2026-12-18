//! Poll a snapshot on a background thread and notify only when it changes.
//! Platforms without device notifications use this to follow input changes.
use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread::JoinHandle,
    time::Duration,
};

/// Background poller that stops and joins its thread when dropped.
pub struct Watch {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Take a baseline snapshot, then compare a new one after each `interval`.
    /// Failed snapshots are skipped, so the next successful one is compared
    /// with the last good baseline.
    pub fn start<T: PartialEq + Send + 'static>(
        interval: Duration,
        mut snapshot: impl FnMut() -> Result<T, String> + Send + 'static,
        notify: impl Fn() + Send + 'static,
    ) -> Self {
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut last = snapshot().ok();
            while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(interval) {
                let Ok(current) = snapshot() else { continue };
                if last.as_ref().is_some_and(|last| *last != current) {
                    notify();
                }
                last = Some(current);
            }
        });
        Self {
            stop: Some(stop),
            thread: Some(thread),
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::VecDeque,
        sync::{Arc, Mutex},
    };

    /// Replay `values`, then stop the watch and return the notification count.
    fn notifications(values: Vec<Result<&'static str, String>>) -> usize {
        let (done, finished) = mpsc::channel();
        let queue = Arc::new(Mutex::new(VecDeque::from(values)));
        let count = Arc::new(Mutex::new(0));
        let counter = count.clone();
        let watch = Watch::start(
            Duration::from_millis(1),
            move || match queue.lock().unwrap().pop_front() {
                Some(value) => value,
                None => {
                    let _ = done.send(());
                    Err("exhausted".into())
                }
            },
            move || *counter.lock().unwrap() += 1,
        );
        finished.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(watch);
        *count.lock().unwrap()
    }

    #[test]
    fn notifies_only_when_the_snapshot_changes() {
        assert_eq!(notifications(vec![Ok("a"), Ok("a"), Ok("b"), Ok("b")]), 1);
    }

    #[test]
    fn ignores_errors_and_compares_with_the_last_good_snapshot() {
        assert_eq!(
            notifications(vec![Ok("a"), Err("busy".into()), Ok("a"), Ok("b")]),
            1
        );
    }

    #[test]
    fn waits_for_a_good_baseline_before_notifying() {
        assert_eq!(notifications(vec![Err("busy".into()), Ok("a"), Ok("a")]), 0);
    }

    #[test]
    fn drop_stops_polling_promptly() {
        let started = std::time::Instant::now();
        drop(Watch::start(Duration::from_secs(60), || Ok(()), || {}));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
