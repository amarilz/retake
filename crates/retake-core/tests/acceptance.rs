//! An accelerated, deterministic version of the narrated acceptance passage.
use retake_core::{
    export::{Conflict, Export, Outcome},
    library,
    playback::Track,
    raw::Raw,
    takes::Edit,
};
use std::fs;

#[test]
fn scripted_reading_reopens_reviews_and_exports_identical_audio() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Reading", 48000, 1).unwrap();
    let mut block = |level: f32, edit: Edit| {
        raw.append(&vec![level; 48000]).unwrap();
        raw.edit(edit, raw.metadata().total_frames).unwrap();
    };
    block(0.125, Edit::Checkpoint);
    block(-0.5, Edit::Retake);
    block(-0.25, Edit::Retake);
    raw.append(&vec![0.25; 48000]).unwrap();
    raw.pause().unwrap();
    raw.resume().unwrap();
    raw.append(&vec![0.375; 48000]).unwrap();
    raw.edit(Edit::Checkpoint, 240000).unwrap();
    raw.append(&vec![-0.625; 48000]).unwrap();
    raw.edit(Edit::Checkpoint, 288000).unwrap();
    raw.append(&vec![-0.75; 48000]).unwrap();
    raw.edit(Edit::Extended, 336000).unwrap();
    raw.append(&vec![0.5; 48000]).unwrap();
    let job = Export::new(raw.path(), raw.metadata());
    raw.finish().unwrap();
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { warning: None, .. }
    ));
    let entry = library::scan(root.path()).unwrap().remove(0);
    assert_eq!(
        (entry.raw_ms, entry.clean_ms, entry.retakes),
        (8000, 3700, 3)
    );
    let raw_bytes = fs::read(&job.raw).unwrap();
    let samples = hound::WavReader::open(&job.clean)
        .unwrap()
        .into_samples::<i32>()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    // Each key press edge loses a 50 ms margin (2400 frames); the recording
    // start and end keep theirs.
    let bounds = [0, 45600, 88800, 132000, 177600];
    assert_eq!(samples.len(), 177600);
    for (i, &sample) in [1048576, 2097152, 3145728, 4194304].iter().enumerate() {
        assert!(
            samples[bounds[i] + 480..bounds[i + 1] - 480]
                .iter()
                .all(|v| *v == sample)
        );
    }
    let mut track = Track::open(root.path(), &entry.folder, true).unwrap();
    assert_eq!(track.info.joins.len(), 3);
    for index in 0..3 {
        let join = &track.info.joins[index];
        assert_eq!((join.pause, join.retake), (index == 1, index != 1));
        let at = join.frame as usize;
        assert_eq!(&samples[at - 1..at + 1], &[0, 0]);
        let mut start = join.start;
        let end = join.end;
        while start < end {
            start += track.read(start, end).unwrap().len() as u64 / 4;
        }
        assert_eq!(start, end);
    }
    library::rename(root.path(), &entry.folder, "Second edition").unwrap();
    let (copy, target) = library::manual_export(root.path(), &entry.folder).unwrap();
    assert!(matches!(
        copy.save(Some(&target), Conflict::Ask),
        Outcome::Saved { warning: None, .. }
    ));
    assert_eq!(fs::read(target).unwrap(), fs::read(&job.clean).unwrap());
    assert_eq!(fs::read(&job.raw).unwrap(), raw_bytes);
    #[cfg(target_os = "macos")]
    for path in [&job.raw, &job.clean] {
        let result = std::process::Command::new("/usr/bin/afinfo")
            .arg(path)
            .output()
            .unwrap();
        assert!(result.status.success());
    }
}
