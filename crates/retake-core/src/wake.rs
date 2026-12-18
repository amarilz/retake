//! Single-consumer wake token shared by controls and the capture callback.
#[cfg(not(target_os = "macos"))]
pub(crate) use parking::{Parker, Unparker, pair};

#[cfg(target_os = "macos")]
pub(crate) use mac::*;

#[cfg(target_os = "macos")]
mod mac {
    use dispatch2::{DispatchRetained, DispatchSemaphore, DispatchTime};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Instant,
    };

    struct Signal {
        pending: AtomicBool,
        semaphore: DispatchRetained<DispatchSemaphore>,
    }

    pub struct Parker(Unparker);
    #[derive(Clone)]
    pub struct Unparker(Arc<Signal>);

    pub fn pair() -> (Parker, Unparker) {
        let wake = Unparker(Arc::new(Signal {
            pending: AtomicBool::new(false),
            semaphore: DispatchSemaphore::new(0),
        }));
        (Parker(wake.clone()), wake)
    }

    impl Unparker {
        pub fn unpark(&self) {
            if !self.0.pending.swap(true, Ordering::Release) {
                self.0.semaphore.signal();
            }
        }
    }

    impl Parker {
        pub fn unparker(&self) -> Unparker {
            self.0.clone()
        }
        pub fn park(&self) {
            self.wait(DispatchTime::FOREVER);
        }
        pub fn park_deadline(&self, deadline: Instant) {
            self.wait(
                deadline
                    .saturating_duration_since(Instant::now())
                    .try_into()
                    .unwrap(),
            );
        }
        fn wait(&self, timeout: DispatchTime) {
            let signal = &self.0.0;
            if signal.semaphore.wait(timeout) == 0 {
                // Acquire all coalesced publications before rechecking both queues.
                signal.pending.swap(false, Ordering::Acquire);
            }
        }
    }
}
