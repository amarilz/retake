use retake_core::{
    export::{Conflict, Outcome},
    library::scan,
    raw::Raw,
    repair::recover,
    takes::Edit,
};
use std::{fs, io::Write};

#[test]
fn stale_lengths_recover_complete_stereo_frames_and_durable_retakes() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Interrupted", 48000, 2).unwrap();
    let path = raw.path();
    let name = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    // Runs are longer than the 2400-frame key margins at 48 kHz.
    raw.append(&vec![0.5; 2 * 12000]).unwrap();
    raw.edit(Edit::Checkpoint, 3000).unwrap();
    raw.edit(Edit::Retake, 8000).unwrap();
    assert!(recover(root.path(), name).is_err());
    drop(raw);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(&[1; 15]).unwrap();
    let before = fs::read(&path).unwrap();
    let job = recover(root.path(), name).unwrap();
    let alias = root.path().join("backup.wav");
    fs::hard_link(&path, &alias).unwrap();
    for target in [&alias, &path] {
        assert!(matches!(
            job.save(Some(target), Conflict::Replace),
            Outcome::Failed { .. }
        ));
    }
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(hound::WavReader::open(&job.raw).unwrap().duration(), 12002);
    let entry = &scan(root.path()).unwrap()[0];
    assert!(entry.recovered && entry.can_export && entry.issue.is_some());
    assert_eq!(entry.retakes, 1);
    assert!(recover(root.path(), name).is_err());
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { .. }
    ));
    // 0..3000 and 8000..12002, each trimmed by 2400 frames at its key press edge.
    assert_eq!(
        hound::WavReader::open(job.clean).unwrap().duration(),
        600 + 1602
    );
}
#[test]
fn truncated_payload_clips_decisions_and_invalid_json_never_triggers_a_guess() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Short", 48000, 1).unwrap();
    raw.append(&vec![0.1; 100000]).unwrap();
    raw.edit(Edit::Checkpoint, 10000).unwrap();
    raw.edit(Edit::Retake, 99000).unwrap();
    let path = raw.path();
    drop(raw);
    let name = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let metadata = path.with_file_name("session.json");
    let original = fs::read(&metadata).unwrap();
    fs::write(&metadata, &original[..20]).unwrap();
    assert!(recover(root.path(), name).is_err());
    assert_eq!(scan(root.path()).unwrap()[0].status, "Damaged");
    fs::write(&metadata, original).unwrap();
    let len = fs::metadata(&path).unwrap().len();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(len - 3 * 50000)
        .unwrap();
    let job = recover(root.path(), name).unwrap();
    assert!(
        scan(root.path()).unwrap()[0]
            .issue
            .as_ref()
            .unwrap()
            .contains("Missing audio")
    );
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { .. }
    ));
    // Only 0..10000 survives, minus the key margin before the checkpoint.
    assert_eq!(hound::WavReader::open(job.clean).unwrap().duration(), 7600);
}

#[test]
fn abrupt_worker_exit_preserves_the_last_flushed_decision() {
    const CHILD: &str = "RETAKE_ABORT_FIXTURE";
    if let Some(dir) = std::env::var_os(CHILD) {
        let mut raw = Raw::create(std::path::Path::new(&dir), "Aborted", 48000, 1).unwrap();
        raw.append(&[0.2; 100]).unwrap();
        raw.edit(Edit::Retake, 40).unwrap();
        raw.append(&[0.3; 40000]).unwrap();
        std::process::exit(19);
    }
    let root = tempfile::tempdir().unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "abrupt_worker_exit_preserves_the_last_flushed_decision",
        ])
        .env(CHILD, root.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(19));
    let interrupted = &scan(root.path()).unwrap()[0];
    assert_eq!(interrupted.status, "Interrupted");
    let job = recover(root.path(), &interrupted.folder).unwrap();
    let frames = hound::WavReader::open(&job.raw).unwrap().duration();
    assert!(frames > 100);
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { .. }
    ));
    // The run after the retake loses the 2400-frame key margin.
    assert_eq!(
        hound::WavReader::open(job.clean).unwrap().duration(),
        frames - 40 - 2400
    );
}
