use serde::Serialize;
use std::collections::VecDeque;

const WINDOWS_PER_SECOND: usize = 50;
const HISTORY: usize = 12 * WINDOWS_PER_SECOND;

#[derive(Clone, Serialize)]
pub struct Meter {
    pub dbfs: f32,
    pub clipping: bool,
    pub waveform: VecDeque<(f32, f32)>,
}
impl Default for Meter {
    fn default() -> Self {
        Self {
            dbfs: -120.,
            clipping: false,
            waveform: VecDeque::with_capacity(HISTORY),
        }
    }
}

pub struct Analyzer {
    pub meter: Meter,
    window: usize,
    hold: usize,
}
impl Analyzer {
    pub fn new(rate: u32, channels: u16) -> Self {
        Self {
            meter: Meter::default(),
            window: (rate as usize / WINDOWS_PER_SECOND).max(1) * channels as usize,
            hold: 0,
        }
    }
    pub fn samples_per_window(&self) -> usize {
        self.window
    }
    pub fn process(&mut self, values: &[f32]) {
        debug_assert_eq!(values.len(), self.window);
        let mut sum = 0.;
        let (mut low, mut high) = (1f32, -1f32);
        for &v in values {
            sum += v * v;
            low = low.min(v);
            high = high.max(v);
        }
        let rms = (sum / self.window as f32).sqrt();
        self.meter.dbfs = 20. * rms.max(1e-6).log10();
        self.hold = if low <= -0.99997 || high >= 0.99997 {
            WINDOWS_PER_SECOND
        } else {
            self.hold.saturating_sub(1)
        };
        self.meter.clipping = self.hold > 0;
        if self.meter.waveform.len() == HISTORY {
            self.meter.waveform.pop_front();
        }
        self.meter.waveform.push_back((low, high));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dbfs_uses_rms_and_preserves_channel_extrema() {
        let mut a = Analyzer::new(100, 2);
        a.process(&[0.; 4]);
        assert_eq!(a.meter.dbfs, -120.);
        a.process(&[0.5, -0.5, 0.5, -0.5]);
        assert!((a.meter.dbfs + 6.0206).abs() < 0.001);
        assert_eq!(a.meter.waveform.back(), Some(&(-0.5, 0.5)));
        a.process(&[0., 1., 0., 0.]);
        assert!(a.meter.clipping);
        assert!((a.meter.dbfs + 6.0206).abs() < 0.001);
    }
    #[test]
    fn history_and_clip_hold_are_bounded() {
        let mut a = Analyzer::new(50, 1);
        a.process(&[-1.]);
        for _ in 0..49 {
            a.process(&[0.]);
        }
        assert!(a.meter.clipping);
        for _ in 0..600 {
            a.process(&[0.]);
        }
        assert!(!a.meter.clipping);
        assert_eq!(a.meter.waveform.len(), 600);
    }
}
