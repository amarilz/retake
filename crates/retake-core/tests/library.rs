use retake_core::{library::scan, raw::Raw, takes::Edit};
use serde_json::{Value, json};
use std::fs;
#[test]
fn copied_sessions_resolve_locally_and_damage_is_isolated() {
    let original = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(original.path(), "Narration", 1000, 1).unwrap();
    raw.append(&[0.3; 300]).unwrap();
    raw.edit(Edit::Checkpoint, 100).unwrap();
    raw.edit(Edit::Retake, 200).unwrap();
    let path = raw.path();
    raw.finish().unwrap();
    let restored = root.path().join("Moved");
    fs::create_dir(&restored).unwrap();
    for name in ["session.json", "Narration-raw.wav"] {
        fs::copy(path.with_file_name(name), restored.join(name)).unwrap();
    }
    drop(original);
    for name in ["broken", "missing", "invalid", "escape"] {
        let dir = root.path().join(name);
        fs::create_dir(&dir).unwrap();
        let mut data: Value =
            serde_json::from_slice(&fs::read(restored.join("session.json")).unwrap()).unwrap();
        if name == "invalid" {
            data["takes"]["rejected"][0]["end"] = json!(999);
        }
        if name == "escape" {
            data["raw_file"] = json!("../Moved/Narration-raw.wav");
        }
        fs::write(
            dir.join("session.json"),
            if name == "broken" {
                "{".into()
            } else {
                data.to_string()
            },
        )
        .unwrap();
    }
    let rows = scan(root.path()).unwrap();
    assert_eq!(rows.len(), 5);
    let row = &rows[0];
    assert_eq!(row.folder, "Moved");
    assert_eq!((row.raw_ms, row.clean_ms, row.retakes), (300, 200, 1));
    assert!(row.can_export);
    assert!(rows[1..].iter().all(|e| e.issue.is_some() && !e.can_export));
    fs::OpenOptions::new()
        .write(true)
        .open(restored.join("Narration-raw.wav"))
        .unwrap()
        .set_len(100)
        .unwrap();
    assert!(
        scan(root.path())
            .unwrap()
            .iter()
            .all(|e| e.status == "Damaged")
    );
}
#[test]
fn legacy_and_interrupted_sessions_are_distinct() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Old", 48000, 1).unwrap();
    raw.append(&[0.1; 48]).unwrap();
    let path = raw.path().with_file_name("session.json");
    raw.finish().unwrap();
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["schema_version"] = json!(1);
    data.as_object_mut().unwrap().remove("takes");
    fs::write(path, data.to_string()).unwrap();
    let _pending = Raw::create(root.path(), "Interrupted", 48000, 1).unwrap();
    let rows = scan(root.path()).unwrap();
    assert!(
        rows.iter()
            .any(|r| r.status == "Interrupted" && !r.can_export)
    );
    assert!(
        rows.iter()
            .any(|r| r.status == "RAW only" && r.clean_ms == 1 && r.can_export)
    );
}
