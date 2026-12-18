use retake_core::{
    export::{Conflict, Export, Outcome},
    playback::Track,
    raw::Raw,
    takes::Edit,
};
use std::fs;

#[test]
fn stereo_reads_are_bounded_seekable_and_review_only_the_saved_clean_map() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Reading", 8000, 2).unwrap();
    raw.append(&[0.5, -0.5].repeat(1000)).unwrap();
    raw.append(&[0.1, -0.75].repeat(3000)).unwrap();
    raw.append(&[0.5, -0.5].repeat(5000)).unwrap();
    raw.edit(Edit::Checkpoint, 1000).unwrap();
    raw.edit(Edit::Retake, 2000).unwrap();
    raw.edit(Edit::Retake, 4000).unwrap();
    raw.pause().unwrap();
    raw.resume().unwrap();
    raw.append(&[0.25, -0.25].repeat(30000)).unwrap();
    let job = Export::new(raw.path(), raw.metadata());
    raw.finish().unwrap();
    assert!(matches!(
        job.save(None, Conflict::Ask),
        Outcome::Saved { .. }
    ));
    let folder = job
        .raw
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let files = || {
        [
            &job.raw,
            &job.clean,
            &job.raw.with_file_name("session.json"),
        ]
        .map(|p| fs::read(p).unwrap())
    };
    let before = files();
    let mut source = Track::open(root.path(), folder, false).unwrap();
    assert!(source.info.joins.is_empty());
    assert_eq!(source.read(0, 39000).unwrap().len(), 4000 * 8);
    assert!(source.read(39000, 39001).is_err());
    for (frame, expected) in [(9000, 0.25f32), (8999, 0.5)] {
        let samples = source.read(frame, frame + 1).unwrap();
        assert_eq!(
            samples,
            [expected.to_le_bytes(), (-expected).to_le_bytes()].concat()
        );
    }
    let mut clean = Track::open(root.path(), folder, true).unwrap();
    // 50 ms key margins at 8 kHz remove 400 frames at each key press edge:
    // kept runs are 0..600, 4400..8600 and 9400..39000.
    assert_eq!(clean.info.frames, 34400);
    let map = &clean.info.joins;
    assert_eq!(map.len(), 2);
    assert!(map[0].retake && !map[0].pause);
    assert_eq!((map[0].frame, map[0].start, map[0].end), (600, 0, 24600));
    assert!(map[1].pause && !map[1].retake);
    assert_eq!(map[1].frame, 4800);
    assert_eq!(map[0].removed, 3800);
    assert_eq!(map[1].removed, 0);
    assert!(source.review(0).is_err());
    assert!(clean.review(2).is_err());
    let waves = clean.review(0).unwrap().waveforms().unwrap();
    assert_eq!(waves.before.len(), 120);
    // The removed RAW holds the discarded take and both margins of kept audio.
    let near = |v: f32, level: f32| (v - level).abs() < 0.001;
    assert!(waves.cut.iter().all(|&v| near(v, 0.75) || near(v, 0.5)));
    assert!(near(waves.cut[0], 0.5) && near(waves.cut[60], 0.75) && near(waves.cut[119], 0.5));
    assert_eq!(waves.cut.len(), 120);
    assert!(waves.before.iter().chain(&waves.after).all(|v| *v <= 0.501));
    assert!(clean.review(1).unwrap().waveforms().unwrap().cut.is_empty());
    assert_eq!(clean.read(599, 601).unwrap(), vec![0; 16]);
    assert_eq!(files(), before);
}
#[test]
fn fully_rejected_session_still_plays_raw() {
    let root = tempfile::tempdir().unwrap();
    let mut raw = Raw::create(root.path(), "Discarded", 48000, 1).unwrap();
    raw.append(&[0.3; 30]).unwrap();
    raw.edit(Edit::Retake, 30).unwrap();
    let path = raw.path();
    raw.finish().unwrap();
    let folder = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    assert!(Track::open(root.path(), folder, true).is_err());
    assert_eq!(
        Track::open(root.path(), folder, false).unwrap().info.frames,
        30
    );
    assert!(Track::open(root.path(), "../other", false).is_err());
}
