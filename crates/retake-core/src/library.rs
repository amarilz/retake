//! Directory names identify entries within a root. Stored IDs survive moves
//! and can legitimately occur twice when a session has been copied.
use crate::raw::{Metadata, Phase};
use chrono::DateTime;
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::{self, BufReader, Seek},
    path::{Path, PathBuf},
};

#[derive(Serialize, Debug)]
pub struct Entry {
    pub wav: Option<crate::raw::WavFormat>,
    pub id: Option<String>,
    pub folder: String,
    pub title: String,
    pub created_at: Option<String>,
    pub raw_ms: u64,
    pub clean_ms: u64,
    pub retakes: u64,
    pub status: &'static str,
    pub recovered: bool,
    pub can_export: bool,
    pub issue: Option<String>,
}

pub(crate) fn child(root: &Path, name: &str, directory: bool) -> Result<PathBuf, String> {
    let path = root.join(name);
    if Path::new(name).file_name() != Some(name.as_ref()) || name.contains(['/', '\\']) {
        return Err("Invalid session path".into());
    }
    let kind = path
        .symlink_metadata()
        .map_err(|e| format!("{name}: {e}"))?
        .file_type();
    if !(if directory {
        kind.is_dir()
    } else {
        kind.is_file()
    }) {
        return Err(format!("Invalid session path: {name}"));
    }
    Ok(path)
}

pub fn folder(root: &Path, name: &str) -> Result<PathBuf, String> {
    child(root, name, true)
}

pub(crate) fn validate_audio(path: &Path, m: &Metadata, frames: u64) -> Result<(), String> {
    let check = || -> Result<(), Box<dyn std::error::Error>> {
        let file = fs::File::open(path)?;
        let bytes = file.metadata()?.len();
        let mut input = BufReader::new(file);
        let wav = hound::WavReader::new(&mut input)?;
        let spec = wav.spec();
        if spec.sample_rate != m.sample_rate
            || spec.channels != m.channels
            || spec.bits_per_sample != 24
            || spec.sample_format != hound::SampleFormat::Int
            || u64::from(wav.duration()) != frames
            || input.stream_position()? + frames * u64::from(m.channels) * 3 > bytes
        {
            return Err("Incomplete audio or unexpected WAV format".into());
        }
        Ok(())
    };
    std::panic::catch_unwind(check)
        .map_err(|_| "Invalid WAV header")?
        .map_err(|e| e.to_string())
}

fn validate(m: &Metadata) -> Result<(), String> {
    if m.id.is_empty()
        || m.title.trim().is_empty()
        || m.channels == 0
        || m.sample_rate == 0
        || m.bits_per_sample != 24
        || m.total_frames > u64::from(u32::MAX)
        || DateTime::parse_from_rfc3339(&m.created_at).is_err()
    {
        return Err("Invalid session metadata".into());
    }
    if !m.pause_boundaries.windows(2).all(|p| p[0] < p[1])
        || m.pause_boundaries
            .iter()
            .any(|&p| p == 0 || p > m.total_frames)
    {
        return Err("Invalid pause boundaries".into());
    }
    let takes = &m.takes;
    let mut spans: Vec<_> = takes.confirmed().iter().chain(takes.rejected()).collect();
    spans.sort_by_key(|s| s.start);
    let mut cursor = 0;
    for span in spans {
        if span.start != cursor || span.end <= cursor || span.end > m.total_frames {
            return Err("Invalid take ranges".into());
        }
        cursor = span.end;
    }
    if cursor != takes.attempt_start()
        || m.phase == Phase::Stopped && cursor != m.total_frames
        || takes.retakes() < takes.rejected().len() as u64
        || [takes.confirmed(), takes.rejected()]
            .iter()
            .any(|ranges| !ranges.windows(2).all(|p| p[0].end <= p[1].start))
    {
        return Err("Inconsistent take boundaries".into());
    }
    Ok(())
}

/// Rebuild the plan of the saved Clean render. Renders saved before key
/// margins existed have no `margin_ms` and keep every frame up to each cut.
pub(crate) fn saved_plan(data: &Value, m: &Metadata) -> Result<crate::render::Plan, String> {
    let render = &data["clean"]["render"];
    let fade = render["fade_ms"]
        .as_u64()
        .unwrap_or(u64::from(crate::export::JOIN_FADE_MS));
    let margin = render["margin_ms"].as_u64().unwrap_or(0);
    if fade > 100 {
        return Err("Invalid fade duration".into());
    }
    if margin > 1000 {
        return Err("Invalid key margin".into());
    }
    Ok(crate::render::Plan::new(
        m.total_frames,
        &m.takes,
        &m.pause_boundaries,
        fade as u16,
        margin as u16,
        m.sample_rate,
    ))
}

pub(crate) fn load(dir: &Path) -> Result<(Value, Metadata), String> {
    let path = child(dir, "session.json", false)?;
    let data: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut parsed = data.clone();
    match data["schema_version"].as_u64() {
        Some(1) => {
            // Pre-checkpoint sessions retained all frames.
            let n = data["total_frames"].as_u64().ok_or("Missing duration")?;
            let mut takes = crate::takes::Takes::default();
            if data["phase"] == "stopped" {
                takes.apply(crate::takes::Edit::Checkpoint, n);
            }
            parsed["takes"] = serde_json::json!(takes);
        }
        Some(2) => {}
        _ => return Err("Unsupported session version".into()),
    }
    let m: Metadata = serde_json::from_value(parsed).map_err(|e| e.to_string())?;
    validate(&m)?;
    let raw = child(dir, &m.raw_file, false)?;
    if m.phase == Phase::Stopped {
        validate_audio(&raw, &m, m.total_frames)?;
    }
    Ok((data, m))
}

fn inspect(root: &Path, name: &str) -> Result<Entry, String> {
    let dir = folder(root, name)?;
    let (data, m) = load(&dir)?;
    let kept = saved_plan(&data, &m)?.frames;
    let mut issue = data["recovery"]["warning"].as_str().map(str::to_owned);
    let status = if m.phase != Phase::Stopped {
        "Interrupted"
    } else if kept == 0 {
        "No clean audio"
    } else if let Some(file) = data["clean"]["file"].as_str() {
        match child(&dir, file, false).and_then(|path| validate_audio(&path, &m, kept)) {
            Ok(()) => "Ready",
            Err(e) => {
                issue = Some(e);
                "Clean unavailable"
            }
        }
    } else {
        "RAW only"
    };
    Ok(Entry {
        wav: Some(crate::raw::WavFormat::new(m.sample_rate, m.channels)),
        id: Some(m.id),
        folder: name.into(),
        title: m.title,
        created_at: Some(m.created_at),
        raw_ms: m.total_frames * 1000 / u64::from(m.sample_rate),
        clean_ms: kept * 1000 / u64::from(m.sample_rate),
        retakes: m.takes.retakes(),
        status,
        recovered: data["recovery"].is_object(),
        can_export: m.phase == Phase::Stopped && kept > 0,
        issue,
    })
}

pub fn scan(root: &Path) -> Result<Vec<Entry>, String> {
    let dirs = match fs::read_dir(root) {
        Ok(dirs) => dirs,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    let mut entries = vec![];
    for dir in dirs {
        let dir = dir.map_err(|e| e.to_string())?;
        if !dir.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Some(name) = dir.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let entry = inspect(root, &name).unwrap_or_else(|e| Entry {
            wav: None,
            id: None,
            title: name.clone(),
            folder: name,
            created_at: None,
            raw_ms: 0,
            clean_ms: 0,
            retakes: 0,
            status: "Damaged",
            issue: Some(e),
            recovered: false,
            can_export: false,
        });
        entries.push(entry);
    }
    entries.sort_by_cached_key(|e| {
        std::cmp::Reverse(
            e.created_at
                .as_ref()
                .and_then(|date| DateTime::parse_from_rfc3339(date).ok()),
        )
    });
    Ok(entries)
}

/// Replace just the display title, preserving render maps and extension fields.
pub fn rename(root: &Path, name: &str, title: &str) -> Result<(), String> {
    let title = title.trim();
    if title.is_empty() || title.chars().any(char::is_control) {
        return Err("Enter a nonempty, single-line title".into());
    }
    let dir = folder(root, name)?;
    let (mut data, m) = load(&dir)?;
    if m.phase != Phase::Stopped {
        return Err("Session is not finalized".into());
    }
    data["title"] = Value::String(title.into());
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut tmp, &data).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(dir.join("session.json"))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Rebuild the edit plan from the restored RAW, even if Clean is missing.
pub fn manual_export(root: &Path, name: &str) -> Result<(crate::export::Export, PathBuf), String> {
    let dir = folder(root, name)?;
    let (data, m) = load(&dir)?;
    if m.phase != Phase::Stopped || m.total_frames == m.takes.discarded() {
        return Err("No finalized clean audio".into());
    }
    let fade = data["clean"]["render"]["fade_ms"]
        .as_u64()
        .unwrap_or(u64::from(crate::export::JOIN_FADE_MS));
    if fade > 100 {
        return Err("Invalid fade duration".into());
    }
    let suggested = dir.join(format!("{}-clean.wav", crate::raw::slug(&m.title)));
    Ok((
        crate::export::Export::with_saved_fade(dir.join(&m.raw_file), &m, fade as u16),
        suggested,
    ))
}

/// Keep the same exclusive RAW lock used by capture and recovery until the
/// platform moves the confirmed session. Never remove individual files.
pub fn trash_session(
    root: &Path,
    name: &str,
    expected_id: &str,
    move_to_trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let dir = folder(root, name)?;
    let (_, metadata) = load(&dir)?;
    if metadata.id != expected_id {
        return Err("Session changed. Refresh the list and try again.".into());
    }
    let raw = fs::File::open(child(&dir, &metadata.raw_file, false)?).map_err(|e| e.to_string())?;
    raw.try_lock()
        .map_err(|_| "Session is in use. Stop recording before deleting it.")?;
    move_to_trash(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{raw::Raw, takes::Edit};
    use serde_json::json;

    #[test]
    fn saved_plans_keep_renders_from_before_key_margins_valid() {
        let dir = tempfile::tempdir().unwrap();
        let mut raw = Raw::create(dir.path(), "Plan", 48000, 1).unwrap();
        raw.append(&vec![0.2; 96000]).unwrap();
        raw.edit(Edit::Checkpoint, 48000).unwrap();
        raw.edit(Edit::Retake, 60000).unwrap();
        let m = raw.metadata();
        let legacy = saved_plan(&json!({"clean": {"render": {"fade_ms": 10}}}), m).unwrap();
        assert_eq!((legacy.margin_ms, legacy.frames), (0, 96000 - 12000));
        let current = saved_plan(
            &json!({"clean": {"render": {"fade_ms": 10, "margin_ms": 50}}}),
            m,
        )
        .unwrap();
        assert_eq!(current.frames, 96000 - 12000 - 2 * 2400);
        assert_eq!(saved_plan(&json!({}), m).unwrap().fade_ms, 10);
        for render in [json!({"fade_ms": 101}), json!({"margin_ms": 1001})] {
            assert!(saved_plan(&json!({ "clean": { "render": render } }), m).is_err());
        }
    }
}
