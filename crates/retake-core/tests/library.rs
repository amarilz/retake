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

#[test]
fn restored_session_renames_only_metadata_and_exports_from_original_edits() {
    use retake_core::{
        export::{Conflict, Export, Outcome},
        library::{manual_export, rename},
    };
    let source = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(source.path(), "Original", 1000, 1).unwrap();
    raw.append(&[0.4; 500]).unwrap();
    raw.edit(Edit::Checkpoint, 200).unwrap();
    raw.edit(Edit::Retake, 300).unwrap();
    let job = Export::new(raw.path(), raw.metadata());
    raw.finish().unwrap();
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { .. }
    ));
    let dir = root.path().join("archive");
    fs::create_dir(&dir).unwrap();
    for name in ["Original-raw.wav", "Original-clean.wav", "session.json"] {
        fs::copy(job.raw.with_file_name(name), dir.join(name)).unwrap();
    }
    drop(source);
    let read = || -> Value {
        serde_json::from_slice(&fs::read(dir.join("session.json")).unwrap()).unwrap()
    };
    let mut expected = read();
    let entry = scan(root.path()).unwrap().remove(0);
    assert_eq!(entry.status, "Ready");
    let format = entry.wav.unwrap();
    assert_eq!((format.rate, format.channels, format.bits), (1000, 1, 24));
    assert!(rename(root.path(), "archive", "  ").is_err());
    assert!(rename(root.path(), "../archive", "Escape").is_err());
    rename(root.path(), "archive", " New / title ").unwrap();
    expected["title"] = json!("New / title");
    assert_eq!(read(), expected);
    let original = dir.join("Original-raw.wav");
    let before = fs::read(&original).unwrap();
    let canonical = dir.join("Original-clean.wav");
    let clean = fs::read(&canonical).unwrap();
    fs::remove_file(&canonical).unwrap();
    assert_eq!(scan(root.path()).unwrap()[0].status, "Clean unavailable");
    let (job, suggested) = manual_export(root.path(), "archive").unwrap();
    assert_eq!(suggested, dir.join("New-title-clean.wav"));
    let alias = root.path().join("alias.wav");
    fs::hard_link(&original, &alias).unwrap();
    assert!(matches!(
        job.save(Some(&alias), Conflict::Replace),
        Outcome::Failed { .. }
    ));
    let dest = root.path().join("edit.wav");
    fs::write(&dest, b"existing").unwrap();
    assert!(matches!(
        job.save(Some(&dest), Conflict::Ask),
        Outcome::Conflict { .. }
    ));
    assert_eq!(fs::read(&dest).unwrap(), b"existing");
    assert!(matches!(
        job.save(Some(&dest), Conflict::KeepBoth),
        Outcome::Saved { .. }
    ));
    assert_eq!(fs::read(root.path().join("edit-2.wav")).unwrap(), clean);
    assert!(matches!(
        job.save(Some(&dest), Conflict::Replace),
        Outcome::Saved { .. }
    ));
    assert_eq!(fs::read(dest).unwrap(), clean);
    assert_eq!(fs::read(original).unwrap(), before);
    assert_eq!(read()["clean"], expected["clean"]);
}

#[test]
fn reexport_preserves_a_legacy_session_with_disabled_fades() {
    use retake_core::{
        export::{Conflict, Outcome},
        library::manual_export,
    };
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Legacy", 48000, 1).unwrap();
    raw.append(&vec![0.4; 120000]).unwrap();
    raw.edit(Edit::Checkpoint, 50000).unwrap();
    raw.edit(Edit::Retake, 70000).unwrap();
    let path = raw.path().with_file_name("session.json");
    raw.finish().unwrap();
    let mut data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    data["clean"] = json!({"render": {"fade_ms": 0}});
    fs::write(&path, data.to_string()).unwrap();
    let folder = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let (job, _) = manual_export(root.path(), folder).unwrap();
    let dest = root.path().join("copy.wav");
    assert!(matches!(
        job.save(Some(&dest), Conflict::Ask),
        Outcome::Saved { .. }
    ));
    let mut wav = hound::WavReader::open(dest).unwrap();
    // A new export applies the current 50 ms key margin on both sides of the
    // join, but keeps the saved fade of zero.
    assert_eq!(wav.duration(), 100000 - 2 * 2400);
    assert!(wav.samples::<i32>().all(|sample| sample.unwrap() > 0));
}

#[test]
fn trash_moves_only_the_confirmed_session_and_preserves_files_on_failure() {
    use retake_core::library::trash_session;
    let root = tempfile::tempdir().unwrap();
    let trash = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "First", 48000, 1).unwrap();
    raw.append(&[0.2; 300]).unwrap();
    raw.flush().unwrap();
    let entry = scan(root.path()).unwrap().remove(0);
    let id = entry.id.unwrap();
    let name = &entry.folder;
    let refuse = |_: &std::path::Path| panic!("Unexpected trash request");
    assert!(trash_session(root.path(), name, &id, refuse).is_err());
    let path = raw.path();
    raw.finish().unwrap();
    let other = root.path().join("unrelated");
    fs::create_dir(&other).unwrap();
    assert!(trash_session(root.path(), "unrelated", &id, refuse).is_err());
    assert!(trash_session(root.path(), "../outside", &id, refuse).is_err());
    assert!(trash_session(root.path(), name, "stale", refuse).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(path.parent().unwrap(), root.path().join("alias")).unwrap();
        assert!(trash_session(root.path(), "alias", &id, refuse).is_err());
    }
    assert!(trash_session(root.path(), name, &id, |_| Err("Trash unavailable".into())).is_err());
    assert!(path.exists());
    let dest = trash.path().join(name);
    trash_session(root.path(), name, &id, |dir| {
        fs::rename(dir, &dest).map_err(|e| e.to_string())
    })
    .unwrap();
    assert!(dest.join("session.json").exists());
    assert!(dest.join(path.file_name().unwrap()).exists());
    assert!(!path.exists());
    assert!(other.exists());
}
