use framedeck_core::clip::Job;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::tempdir;

fn source(dir: &Path, hevc: bool) -> PathBuf {
    let path = dir.join(if hevc { "静音.mp4" } else { "测试 1.mp4" });
    let mut ff = Command::new("ffmpeg");
    ff.args([
        "-nostdin",
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=160x90:rate=24:duration=12",
    ]);
    if hevc {
        ff.args([
            "-c:v",
            "libx265",
            "-x265-params",
            "log-level=error:pools=2:keyint=48:min-keyint=48:scenecut=0:open-gop=0",
            "-tag:v",
            "hvc1",
            "-an",
        ]);
    } else {
        ff.args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=12",
            "-c:v",
            "libx264",
            "-g",
            "48",
            "-keyint_min",
            "48",
            "-sc_threshold",
            "0",
            "-bf",
            "3",
            "-c:a",
            "aac",
        ]);
    }
    assert!(ff.arg(&path).status().unwrap().success());
    path
}

fn hashes(file: &Path) -> Vec<String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_packets",
            "-show_data_hash",
            "sha256",
            "-show_entries",
            "packet=data_hash",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn decode(file: &Path) {
    assert!(Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-xerror", "-i"])
        .arg(file)
        .args(["-f", "null", "-"])
        .status()
        .unwrap()
        .success());
}

#[test]
fn g_at_start_middle_end_keeps_original_packets() {
    let dir = tempdir().unwrap();
    let file = source(dir.path(), false);
    let original = hashes(&file);
    for (at, start, end) in [(0.0, 0, 4), (5.25, 2, 10), (11.9, 8, 12)] {
        let job = Job::new(file.clone(), dir.path().into(), at).unwrap();
        let out = job.run().unwrap();
        decode(&out);
        assert_eq!(hashes(&out), original[start * 24..end * 24]);
    }
}

#[test]
fn queued_files_and_output_names_are_independent() {
    let dir = tempdir().unwrap();
    let first = source(dir.path(), true);
    let second = source(dir.path(), false);
    let job = Job::new(first.clone(), dir.path().into(), 5.25).unwrap();
    let later = Job::new(second, dir.path().into(), 0.0).unwrap();
    let dest = job.run().unwrap();
    assert_eq!(
        dest.file_name().unwrap(),
        "静音_00-00-02.000_00-00-10.000.mp4"
    );
    assert_eq!(hashes(&dest), hashes(&first)[48..240]);
    let copy = job.run().unwrap();
    assert!(copy.to_string_lossy().ends_with("-2.mp4"));
    assert!(dest.is_file());
    assert!(later.run().unwrap().to_string_lossy().contains("测试 1_"));
    decode(&dest);
}

#[test]
fn invalid_input_never_creates_output() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("bad.mp4");
    fs::write(&file, b"broken").unwrap();
    assert!(Job::new(file.clone(), dir.path().into(), f64::NAN).is_err());
    assert!(Job::new(file.clone(), dir.path().into(), 0.0)
        .unwrap()
        .run()
        .is_err());
    assert_eq!(fs::read(file).unwrap(), b"broken");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
