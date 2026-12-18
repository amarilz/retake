//! Recording domain shared by desktop and headless tests.
mod capacity;
pub mod export;
pub mod input;
pub mod input_watch;
pub mod library;
pub mod meter;
pub mod monitor;
pub mod playback;
pub mod preferences;
pub mod raw;
pub mod recording;
pub mod render;
pub mod repair;
pub mod takes;

/// Initial recorder state before capture starts.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum RecorderState {
    #[default]
    Ready,
}

impl RecorderState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_recorder_is_ready() {
        assert_eq!(RecorderState::default().as_str(), "ready");
    }
}
mod wake;
