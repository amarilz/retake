//! Rebuild a finalized sibling without modifying the interrupted WAV.
use crate::{
    export::Export,
    library::{child, folder, load, validate_audio},
    raw::{MAX_DATA_BYTES, Metadata, Phase},
};
use serde_json::json;
use std::{
    fs::File,
    io::{self, Cursor, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn recover(root: &Path, name: &str, fade_ms: u16) -> std::result::Result<Export, String> {
    repair(root, name, fade_ms).map_err(|e| format!("Cannot recover session: {e}"))
}

// Only accept the recorder's PCM layout. A crash can leave either length
// field stale, including a data length that ends between channels.
fn header(m: &Metadata) -> Result<Vec<u8>> {
    if m.channels > 256
        || m.sample_rate
            .checked_mul(u32::from(m.channels) * 3)
            .is_none()
    {
        return Err("Invalid recording format".into());
    }
    let mut bytes = Cursor::new(Vec::new());
    hound::WavWriter::new(
        &mut bytes,
        hound::WavSpec {
            channels: m.channels,
            sample_rate: m.sample_rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        },
    )?
    .finalize()?;
    Ok(bytes.into_inner())
}

fn repair(root: &Path, name: &str, fade_ms: u16) -> Result<Export> {
    let dir = folder(root, name)?;
    let (_, original) = load(&dir)?;
    if original.phase == Phase::Stopped {
        return Err("Session already finalized".into());
    }
    let mut source = File::open(child(&dir, &original.raw_file, false)?)?;
    source.try_lock().map_err(|_| "Recording is still in use")?;
    // Another process may have finalized between discovery and the lock.
    let (data, mut m) = load(&dir)?;
    if m.raw_file != original.raw_file || m.phase == Phase::Stopped {
        return Err("Session changed".into());
    }
    let mut expected = header(&m)?;
    let n = expected.len();
    let mut actual = vec![0; n];
    source.read_exact(&mut actual)?;
    if actual[..4] != expected[..4] || actual[8..n - 4] != expected[8..n - 4] {
        return Err("Unrecognized RAW header".into());
    }
    let payload = source.metadata()?.len() - n as u64;
    let width = u64::from(m.channels) * 3;
    let frames = payload / width;
    let bytes = frames * width;
    if frames == 0 || bytes > MAX_DATA_BYTES {
        return Err("No usable PCM data or WAV limit exceeded".into());
    }
    expected[4..8].copy_from_slice(&((bytes + n as u64 - 8) as u32).to_le_bytes());
    expected[n - 4..].copy_from_slice(&(bytes as u32).to_le_bytes());
    crate::capacity::require(&dir, bytes + 128)?;
    let mut tmp = NamedTempFile::new_in(&dir)?;
    tmp.write_all(&expected)?;
    if io::copy(&mut (&mut source).take(bytes), &mut tmp)? != bytes {
        return Err("Incomplete RAW copy".into());
    }
    tmp.as_file().sync_all()?;
    validate_audio(tmp.path(), &m, frames)?;
    let mut notes = vec![];
    if frames < m.total_frames {
        notes.push("Missing audio. Saved decisions were limited to available frames.")
    }
    if frames > m.total_frames {
        notes.push("Trailing audio kept. Unsaved edits cannot be reconstructed.")
    }
    if bytes != payload {
        notes.push("Incomplete final frame omitted.")
    }
    m.schema_version = 2;
    m.total_frames = frames;
    m.takes.finalize_recovery(frames);
    m.pause_boundaries.retain(|&at| at < frames);
    m.phase = Phase::Stopped;
    let output = tmp.into_temp_path();
    let mut index = 1;
    loop {
        m.raw_file = format!("Recovered-{index}-raw.wav");
        if !dir.join(&m.raw_file).try_exists()? {
            break;
        }
        index += 1;
    }
    let path = dir.join(&m.raw_file);
    let mut saved = serde_json::to_value(&m)?;
    saved["recovery"] =
        json!({"original":data,"warning":(!notes.is_empty()).then(||notes.join(" "))});
    let mut metadata = NamedTempFile::new_in(&dir)?;
    serde_json::to_writer_pretty(&mut metadata, &saved)?;
    metadata.as_file().sync_all()?;
    output.persist_noclobber(&path)?;
    metadata.persist(dir.join("session.json"))?;
    Ok(Export::new(path, &m, fade_ms))
}
