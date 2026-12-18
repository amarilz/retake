use hound::WavReader;
use retake_core::raw::Raw;
use serde_json::Value;
use std::fs;

#[test]
fn stereo_frames_survive_periodic_flush_pause_and_finalization() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Episode 1", 48000, 2).unwrap();
    let path = raw.path();
    let read = || -> Value {
        serde_json::from_slice(&fs::read(path.with_file_name("session.json")).unwrap()).unwrap()
    };
    assert_eq!(read()["total_frames"], 0);
    assert!(raw.append(&[1.]).is_err());
    raw.append(&[-1., 1., 0.5, -0.5]).unwrap();
    raw.flush().unwrap();
    assert_eq!(WavReader::open(&path).unwrap().duration(), 2);
    raw.pause().unwrap();
    assert!(raw.append(&[0.2, 0.2]).is_err());
    assert_eq!(read()["phase"], "paused");
    raw.resume().unwrap();
    raw.append(&[0., 0.25]).unwrap();
    raw.finish().unwrap();
    let mut wav = WavReader::open(&path).unwrap();
    assert_eq!(wav.spec().bits_per_sample, 24);
    assert_eq!(wav.duration(), 3);
    assert_eq!(
        wav.samples::<i32>().map(Result::unwrap).collect::<Vec<_>>(),
        [-8388608, 8388607, 4194304, -4194304, 0, 2097152]
    );
    assert_eq!(read()["phase"], "stopped");
    assert_eq!(read()["pause_boundaries"], serde_json::json!([2]));
    assert_eq!(read()["total_frames"], 3);
    assert_eq!(read()["raw_file"], "Episode-1-raw.wav");
}

#[test]
fn mono_defaults_and_stop_during_pause() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), " ", 44100, 1).unwrap();
    assert!(raw.metadata().title.starts_with("Session "));
    let path = raw.path();
    raw.append(&vec![0.1; 44100]).unwrap();
    raw.pause().unwrap();
    raw.finish().unwrap();
    let wav = WavReader::open(path).unwrap();
    assert_eq!(wav.duration(), 44100);
    assert_eq!(wav.spec().sample_rate, 44100);
}

#[test]
fn edits_are_durable_and_never_rewrite_audio() {
    use retake_core::takes::Edit::*;
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "takes", 48000, 2).unwrap();
    let path = raw.path();
    raw.append(&(0..640).map(|i| i as f32 / 640.).collect::<Vec<_>>())
        .unwrap();
    raw.pause().unwrap();
    let original = fs::read(&path).unwrap();
    let read = || -> Value {
        serde_json::from_slice(&fs::read(path.with_file_name("session.json")).unwrap()).unwrap()
    };
    assert!(raw.edit(Retake, 321).is_err());
    for (command, at) in [
        (Checkpoint, 100),
        (Checkpoint, 200),
        (Retake, 230),
        (Retake, 260),
        (Extended, 280),
    ] {
        assert!(raw.edit(command, at).unwrap().is_some());
        assert_eq!(read()["takes"]["attempt_start"], at);
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    raw.finish().unwrap();
    assert_eq!(fs::read(path.as_path()).unwrap(), original);
    let takes = &read()["takes"];
    assert_eq!(takes["retakes"], 3);
    assert_eq!(
        takes["rejected"],
        serde_json::json!([{"start":100,"end":280}])
    );
    assert_eq!(
        takes["confirmed"],
        serde_json::json!([{"start":0,"end":100},{"start":280,"end":320}])
    );
}
