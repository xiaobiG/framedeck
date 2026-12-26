use framedeck_core::task::{Context, Job, Outcome, Stage};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

pub fn sample(dir: &Path, name: &str, opts: &str) -> PathBuf {
    let path = dir.join(name);
    let result = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=24:duration=12",
            "-f",
            "lavfi",
            "-i",
            "sine=sample_rate=44100:duration=12",
            "-f",
            "lavfi",
            "-i",
            "color=blue:size=128x72:rate=24:duration=12",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=cl=stereo:r=48000:d=12",
        ])
        .args(opts.split_ascii_whitespace())
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    path
}

pub fn streams(file: &Path) -> Vec<Value> {
    let data = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-count_frames",
            "-show_streams",
        ])
        .arg(file)
        .output()
        .unwrap();
    assert!(data.status.success());
    serde_json::from_slice::<Value>(&data.stdout).unwrap()["streams"]
        .as_array()
        .unwrap()
        .clone()
}

pub fn precise(path: &Path) -> Job {
    let dir = path.parent().unwrap().to_path_buf();
    let mut j = Job::capture_range(path.into(), Some(dir.clone()), 1.25, 2.25).unwrap();
    j.destination(dir).unwrap();
    j.smart = false;
    j
}

// Reject only the pending test artifact, before verification. Real probes,
// encoders and output transactions still run on every path.
pub fn damage(job: &Job, reject: usize) -> (Result<PathBuf, String>, usize, String) {
    let checks = Cell::new(0);
    let notice = RefCell::new(String::new());
    let result = job
        .execute(&Context {
            cancel: &AtomicBool::new(false),
            report: &|stage| match stage {
                Stage::Checking => {
                    checks.set(checks.get() + 1);
                    if checks.get() <= reject {
                        let part = fs::read_dir(&job.folder)
                            .unwrap()
                            .flatten()
                            .map(|e| e.path())
                            .find(|p| p.extension().is_some_and(|ext| ext == "part"))
                            .unwrap();
                        fs::write(part, b"invalid pending file").unwrap();
                    }
                }
                Stage::Notice(msg) => {
                    notice.replace(msg);
                }
                _ => {}
            },
        })
        .map(|o| match o {
            Outcome::Saved(path) => path,
            _ => panic!("unexpected choice"),
        });
    assert!(!fs::read_dir(&job.folder)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().starts_with(".framedeck-")));
    (result, checks.get(), notice.into_inner())
}
