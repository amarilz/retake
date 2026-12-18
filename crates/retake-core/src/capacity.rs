//! Reserve space for both the pending Clean file and future RAW + Clean frames.
use crate::raw::{MAX_DATA_BYTES, Metadata};
use std::path::Path;

const RESERVE: u64 = 16 * 1024 * 1024;

#[cfg(unix)]
fn available(dir: &Path) -> Result<u64, String> {
    let stat = rustix::fs::statvfs(dir).map_err(|e| format!("Cannot check storage: {e}"))?;
    Ok(stat.f_bavail.saturating_mul(stat.f_frsize))
}
#[cfg(not(unix))]
fn available(_: &Path) -> Result<u64, String> {
    Err("Storage estimates require a supported filesystem".into())
}

pub fn require(dir: &Path, bytes: u64) -> Result<(), String> {
    if available(dir)?.saturating_sub(RESERVE) < bytes {
        return Err("Not enough free space at the destination".into());
    }
    Ok(())
}

pub struct Budget {
    pub limit: u64,
    pub reason: &'static str,
}

impl Budget {
    pub fn check(dir: &Path, m: &Metadata) -> Result<Self, String> {
        Ok(Self::estimate(
            available(dir)?,
            m.total_frames,
            m.takes.discarded(),
            m.channels,
        ))
    }
    fn estimate(free: u64, total: u64, discarded: u64, channels: u16) -> Self {
        let width = u64::from(channels) * 3;
        let pending = (total - discarded) * width;
        let disk = total + free.saturating_sub(RESERVE + pending) / (2 * width);
        let wav = MAX_DATA_BYTES / width;
        Self {
            limit: disk.min(wav),
            reason: if disk < wav { "Disk space" } else { "WAV size" },
        }
    }
    pub fn remaining(&self, m: &Metadata) -> u64 {
        self.limit.saturating_sub(m.total_frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smaller_of_disk_and_wav_limits_wins() {
        let budget = Budget::estimate(RESERVE + 1200, 100, 20, 2);
        assert_eq!(budget.limit, 160);
        assert_eq!(budget.reason, "Disk space");
        assert_eq!(Budget::estimate(0, 100, 0, 1).limit, 100);
        let wav = Budget::estimate(u64::MAX, 0, 0, 2);
        assert_eq!(wav.limit, MAX_DATA_BYTES / 6);
        assert_eq!(wav.reason, "WAV size");
    }
}
