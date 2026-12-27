use framedeck_core::{
    history::History,
    task::{Context, Job, Mode, Outcome, Stage, CANCELLED, CHANGED, SECOND},
};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::tempdir;

fn fixture(path: &Path, seconds: u32, gop: u32) {
    assert!(Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &format!("testsrc2=size=160x90:rate=24:duration={seconds}"),
            "-f",
            "lavfi",
            "-i",
            &format!("sine=frequency=440:sample_rate=48000:duration={seconds}"),
            "-c:v",
            "libx264",
            "-g",
            &gop.to_string(),
            "-keyint_min",
            &gop.to_string(),
            "-sc_threshold",
            "0",
            "-bf",
            "3",
            "-c:a",
            "aac",
            "-n"
        ])
        .arg(path)
        .status()
        .unwrap()
        .success());
}

fn verify(path: &Path, frames: i64) {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,nb_frames,duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .unwrap();
    let meta: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let streams = meta["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0]["nb_frames"], frames.to_string());
    assert_eq!(streams[1]["codec_type"], "audio");
    let sound = streams[1]["duration"]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    assert!((sound - frames as f64 / 24.0).abs() < 0.10, "{sound}");
    assert!(Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-xerror", "-i"])
        .arg(path)
        .args(["-f", "null", "-"])
        .status()
        .unwrap()
        .success());
}

#[test]
fn long_gop_offers_verified_boundaries_or_only_requested_frames() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("长间隔.mp4");
    fixture(&file, 48, 480);
    let mut job = Job::new(file, dir.path().into(), 5.25).unwrap();
    job.automatic = false;
    let Outcome::Decide(choice) = job
        .execute(&Context {
            cancel: &AtomicBool::new(false),
            report: &|_| {},
        })
        .unwrap()
    else {
        panic!("must ask before expanding")
    };
    assert_eq!(choice.request.length(), 5 * SECOND);
    let aligned = choice.aligned.unwrap();
    assert!(choice.can_encode);
    assert_eq!((aligned.start, aligned.end), (0, 20 * SECOND));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let mut exact = job.clone();
    exact.mode = Mode::Short;
    let out = exact.run().unwrap();
    assert!(out.ends_with("长间隔_00-00-03.250_00-00-08.250.mp4"));
    verify(&out, 120);
    exact.at = 5_262_000;
    let between_frames = exact.run().unwrap();
    assert!(between_frames.ends_with("长间隔_00-00-03.292_00-00-08.292.mp4"));
    verify(&between_frames, 120);
    let mut longer = job;
    longer.mode = Mode::Extended;
    let out = longer.run().unwrap();
    assert!(out.ends_with("长间隔_00-00-00.000_00-00-20.000.mp4"));
    verify(&out, 480);
}

#[test]
fn copy_preserves_layout_bytes_extension_and_existing_files() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("原片/子 目录");
    fs::create_dir_all(&source).unwrap();
    let input = source.join("同名.MKV");
    let bytes = vec![9u8; 1024 * 1024 + 17];
    fs::write(&input, &bytes).unwrap();
    let mut copy = Job::capture(input.clone(), Some(dir.path().join("原片")), 0., true).unwrap();
    copy.destination(dir.path().into()).unwrap();
    let first = copy.run().unwrap();
    assert_eq!(first, dir.path().join("子 目录/同名.MKV"));
    fs::write(&first, "earlier").unwrap();
    let second = copy.run().unwrap();
    assert_eq!(second, dir.path().join("子 目录/同名-2.MKV"));
    assert_eq!(fs::read(&first).unwrap(), b"earlier");
    assert_eq!(fs::read(second).unwrap(), bytes);
    assert_eq!(fs::read(&input).unwrap(), bytes);
    let mut temp = Job::capture(input, None, 0., true).unwrap();
    temp.destination(dir.path().into()).unwrap();
    assert_eq!(temp.run().unwrap(), dir.path().join("同名.MKV"));
    assert!(temp.record().is_none());
}

#[test]
fn cancel_mid_copy_and_reject_replaced_or_missing_source() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("source.mp4");
    let bytes = vec![42u8; 3 * 1024 * 1024];
    fs::write(&input, &bytes).unwrap();
    let mut copy = Job::capture(input.clone(), None, 0., true).unwrap();
    copy.destination(dir.path().into()).unwrap();
    let cancel = AtomicBool::new(false);
    let err = copy
        .execute(&Context {
            cancel: &cancel,
            report: &|stage| {
                if matches!(stage, Stage::Writing(1..)) {
                    cancel.store(true, Ordering::Release);
                }
            },
        })
        .unwrap_err();
    assert_eq!(err, CANCELLED);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    #[cfg(unix)]
    {
        // Replacing a pathname is legal while the old descriptor is open.
        // Even a same-size replacement must block publication after copying.
        let other = tempdir().unwrap();
        let original = other.path().join("held.mp4");
        let error = copy.execute(&Context {
            cancel: &AtomicBool::new(false),
            report: &|stage| {
                if matches!(stage, Stage::Checking) {
                    fs::rename(&input, &original).unwrap();
                    fs::write(&input, &bytes).unwrap();
                }
            },
        });
        assert_eq!(error.unwrap_err(), CHANGED);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        assert_eq!(fs::read(&input).unwrap(), bytes);
        fs::rename(&input, other.path().join("replacement.mp4")).unwrap();
        fs::rename(original, &input).unwrap();
    }
    fs::rename(&input, dir.path().join("old.mp4")).unwrap();
    assert!(copy.run().is_err());
    fs::write(&input, bytes).unwrap();
    assert_eq!(copy.run().unwrap_err(), CHANGED);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn invalid_destination_then_retry_without_overwrite() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("原片.mp4");
    fs::write(&input, "original").unwrap();
    let mut copy = Job::capture(input.clone(), None, 0., true).unwrap();
    copy.destination(input).unwrap();
    assert!(copy.run().unwrap_err().contains("目录"));
    copy.destination(dir.path().into()).unwrap();
    assert!(copy.run().unwrap().ends_with("原片-2.mp4"));
}

#[test]
fn interrupted_jobs_are_directory_only_and_revalidate_on_retry() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("原片.mp4");
    fs::write(&input, "original").unwrap();
    let mut copy = Job::capture(input.clone(), Some(dir.path().into()), 0., true).unwrap();
    copy.destination(dir.path().into()).unwrap();
    let file = dir.path().join("library.sqlite3");
    let temp = Job::capture(input.clone(), None, 0., true).unwrap();
    {
        let db = History::open(&file).unwrap();
        db.track("copy", Some(&copy)).unwrap();
        db.track("temp", Some(&temp)).unwrap();
    }
    let db = History::open(&file).unwrap();
    let jobs = db.unfinished().unwrap();
    assert_eq!(jobs.len(), 1);
    let restored = Job::restore(&jobs[0].1).unwrap();
    fs::write(input, "changed").unwrap();
    assert_eq!(restored.run().unwrap_err(), CHANGED);
    db.track("copy", None).unwrap();
    assert!(db.unfinished().unwrap().is_empty());
}
