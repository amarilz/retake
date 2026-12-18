//! All positions are RAW sample frames. Ranges exclude their end frame.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edit {
    Checkpoint,
    Retake,
    Extended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Takes {
    confirmed: Vec<Span>,
    rejected: Vec<Span>,
    attempt_start: u64,
    retakes: u64,
}

impl Takes {
    pub fn confirmed(&self) -> &[Span] {
        &self.confirmed
    }
    pub fn rejected(&self) -> &[Span] {
        &self.rejected
    }
    pub fn discarded(&self) -> u64 {
        self.rejected.iter().map(|r| r.end - r.start).sum()
    }
    pub fn retakes(&self) -> u64 {
        self.retakes
    }
    pub fn attempt_start(&self) -> u64 {
        self.attempt_start
    }

    pub(crate) fn finalize_recovery(&mut self, frames: u64) {
        for ranges in [&mut self.confirmed, &mut self.rejected] {
            ranges.retain(|span| span.start < frames);
            if let Some(last) = ranges.last_mut() {
                last.end = last.end.min(frames);
            }
        }
        self.attempt_start = self.attempt_start.min(frames);
        self.apply(Edit::Checkpoint, frames);
    }

    /// Returns newly rejected frames, including zero for a checkpoint.
    /// Invalid or empty actions do not advance the boundary or counters.
    pub fn apply(&mut self, edit: Edit, at: u64) -> Option<u64> {
        if at < self.attempt_start || (at == self.attempt_start && edit != Edit::Extended) {
            return None;
        }
        let current = Span {
            start: self.attempt_start,
            end: at,
        };
        let mut removed = at - self.attempt_start;
        match edit {
            Edit::Checkpoint => {
                self.confirmed.push(current);
                removed = 0;
            }
            Edit::Retake | Edit::Extended => {
                let mut start = current.start;
                if edit == Edit::Extended {
                    let block = self.confirmed.pop()?;
                    start = block.start;
                    removed += block.end - block.start;
                }
                // Edits can only extend the tail. Drop covered attempts and
                // absorb the adjacent interval before the popped block.
                while let Some(last) = self.rejected.last() {
                    if last.end < start {
                        break;
                    }
                    start = start.min(last.start);
                    self.rejected.pop();
                }
                self.rejected.push(Span { start, end: at });
                self.retakes += 1;
            }
        }
        self.attempt_start = at;
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::{Edit::*, *};

    #[test]
    fn architecture_regression() {
        let mut t = Takes::default();
        for (command, frame) in [
            (Checkpoint, 100),
            (Checkpoint, 200),
            (Retake, 230),
            (Retake, 260),
        ] {
            t.apply(command, frame).unwrap();
        }
        assert_eq!(t.apply(Extended, 280), Some(120));
        assert_eq!(
            t.rejected(),
            [Span {
                start: 100,
                end: 280
            }]
        );
        assert_eq!(t.retakes(), 3);
        assert_eq!(280 - t.discarded(), 100);
        t.apply(Checkpoint, 320);
        assert_eq!(320 - t.discarded(), 140);
    }

    #[test]
    fn empty_stale_and_unavailable_commands_are_noops() {
        let mut t = Takes::default();
        assert_eq!(t.apply(Extended, 50), None);
        assert_eq!(t, Takes::default());
        assert_eq!(t.apply(Checkpoint, 1), Some(0));
        let saved = t.clone();
        for edit in [Retake, Checkpoint] {
            assert_eq!(t.apply(edit, 1), None);
        }
        assert_eq!(t.apply(Extended, 0), None);
        assert_eq!(t, saved);
        assert_eq!(t.apply(Retake, 2), Some(1));
    }

    #[test]
    fn repeated_extensions_at_one_frame_stop_at_the_initial_boundary() {
        let mut t = Takes::default();
        for i in 0..3 {
            t.apply(Retake, 2 * i + 1);
            t.apply(Checkpoint, 2 * i + 2);
        }
        for remaining in (0..3).rev() {
            assert_eq!(t.apply(Extended, 6), Some(1));
            assert_eq!(t.confirmed().len(), remaining);
            assert_eq!(t.discarded(), 6 - remaining as u64);
        }
        assert_eq!(t.rejected(), [Span { start: 0, end: 6 }]);
        assert_eq!(t.apply(Extended, 6), None);
        assert_eq!(t.retakes(), 6);
    }
}
