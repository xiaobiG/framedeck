use framedeck_core::{
    library::temporary,
    task::{Context, Job, Outcome, Output, Stage},
};
use serde_json::Value;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

fn generate(dir: &Path, name: &str, args: &str) -> PathBuf {
    let path = dir.join(name);
    let result = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=24:duration=8",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:sample_rate=48000:duration=8",
        ])
        .args(args.split_ascii_whitespace())
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{name} {}",
        String::from_utf8_lossy(&result.stderr)
    );
    path
}

fn info(path: &Path) -> Value {
    let p = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .unwrap();
    assert!(p.status.success());
    serde_json::from_slice(&p.stdout).unwrap()
}

fn job(source: &Path, precise: bool, output: Output) -> Job {
    let root = source.parent().unwrap();
    let mut job = if precise {
        Job::capture_range(source.into(), Some(root.into()), 2.25, 5.25)
    } else {
        Job::capture(source.into(), Some(root.into()), 3., false)
    }
    .unwrap();
    job.destination(root.into()).unwrap();
    job.output = output;
    job
}

fn export(job: &Job) -> Result<(PathBuf, String), String> {
    let method = RefCell::new(String::new());
    let outcome = job.execute(&Context {
        cancel: &AtomicBool::new(false),
        report: &|s| {
            if let Stage::Method(msg) = s {
                method.replace(msg);
            }
        },
    })?;
    let Outcome::Saved(file) = outcome else {
        return Err("unexpected prompt".into());
    };
    assert_eq!(file.extension().unwrap(), job.output.extension());
    assert!(Command::new("ffmpeg")
        .args(["-v", "error", "-xerror", "-i"])
        .arg(&file)
        .args([
            "-fps_mode",
            "passthrough",
            "-enc_time_base:v",
            "1:90000",
            "-f",
            "null",
            "-"
        ])
        .status()
        .unwrap()
        .success());
    Ok((file, method.into_inner()))
}

#[test]
fn default_mp4_matrix() {
    let tmp = tempfile::tempdir().unwrap();
    let avc = "-c:v libx264 -g 48 -sc_threshold 0 -c:a aac";
    let mut failures = vec![];
    for (name, args) in [
        ("01.mp4", avc),
        ("02.m4v", avc),
        ("03.mov", avc),
        ("04.mkv", avc),
        ("05.flv", avc),
        ("06.ts", avc),
        ("07.mts", "-c:v libx264 -g 48 -c:a aac -f mpegts"),
        ("08.m2ts", "-c:v libx264 -g 48 -c:a aac -f mpegts"),
        ("09.avi", "-c:v mpeg4 -c:a libmp3lame"),
        ("10.mpg", "-c:v mpeg2video -c:a mp2"),
        ("11.mpeg", "-c:v mpeg2video -c:a mp2"),
        ("12.wmv", "-c:v wmv2 -c:a wmav2"),
        (
            "13.webm",
            "-c:v libvpx-vp9 -deadline realtime -cpu-used 8 -g 48 -c:a libopus",
        ),
        (
            "14.mp4",
            if cfg!(target_os = "macos") {
                "-c:v libsvtav1 -preset 12 -svtav1-params lp=2 -g 48 -c:a aac"
            } else {
                "-c:v libaom-av1 -usage realtime -cpu-used 8 -g 48 -c:a aac"
            },
        ),
        ("15.mov", "-c:v libx264 -g 48 -c:a pcm_s16le"),
        ("16.mp4", "-c:v libx264 -g 48 -c:a libopus"),
    ] {
        let input = generate(tmp.path(), name, args);
        if name == "10.mpg" || name == "13.webm" {
            let mut tail = Job::capture_range(input.clone(), None, 6., 8.016).unwrap();
            tail.destination(tmp.path().into()).unwrap();
            let (out, _) = export(&tail).unwrap();
            assert_eq!(
                info(&out)["streams"][0]["nb_read_frames"],
                "48",
                "{name} tail"
            );
        }
        assert_eq!(
            temporary(vec![input.to_string_lossy().into_owned()])
                .0
                .len(),
            1
        );
        for precise in [false, true] {
            let j = job(&input, precise, Output::default());
            let tag = format!("{name} {}", if precise { "F5" } else { "G" });
            match export(&j) {
                Ok((file, method)) => {
                    let data = info(&file);
                    let v = &data["streams"][0];
                    let n = v["nb_read_frames"]
                        .as_str()
                        .unwrap()
                        .parse::<u32>()
                        .unwrap();
                    eprintln!("{tag} {method} {n} frames");
                    assert_eq!(v["codec_name"], "h264");
                    assert_eq!(data["streams"][1]["codec_name"], "aac");
                    if precise {
                        assert_eq!(n, 72, "{tag}");
                    } else {
                        assert!((119..=192).contains(&n), "{tag}");
                    }
                    if !precise && matches!(name, "15.mov" | "16.mp4") {
                        assert!(method.contains("视频直拷") && method.contains("AAC"));
                    }
                    if !precise && matches!(name, "06.ts" | "07.mts" | "08.m2ts") {
                        assert!(method.contains("直拷"), "{name}: {method}");
                    }
                }
                Err(e) => failures.push(format!("{tag} {e}")),
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn switch_output_and_restore_job() {
    let tmp = tempfile::tempdir().unwrap();
    let src = generate(
        tmp.path(),
        "编码.mp4",
        "-c:v libx264 -g 48 -sc_threshold 0 -c:a aac",
    );
    for output in [Output::Webm, Output::Mkv] {
        for precise in [false, true] {
            let j = Job::restore(&job(&src, precise, output).record().unwrap()).unwrap();
            assert_eq!(j.output, output);
            let (file, method) = export(&j).unwrap();
            let data = info(&file);
            let streams = &data["streams"];
            eprintln!("{output:?} {precise} {method}");
            if output == Output::Webm {
                assert_eq!(streams[0]["codec_name"], "vp9");
                assert_eq!(streams[1]["codec_name"], "opus");
            } else {
                assert_eq!(streams[0]["codec_name"], "h264");
                assert_eq!(streams[1]["codec_name"], "aac");
                if !precise {
                    assert!(method.contains("直拷"));
                }
            }
            if precise {
                assert_eq!(streams[0]["nb_read_frames"], "72");
            }
        }
    }
    let mut legacy: Value =
        serde_json::from_str(&job(&src, true, Output::Mkv).record().unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("output");
    legacy.as_object_mut().unwrap().remove("track");
    assert_eq!(
        Job::restore(&legacy.to_string()).unwrap().output,
        Output::Mp4
    );
    assert!(!fs::read_dir(tmp.path()).unwrap().any(|p| p
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".part")));
}

#[test]
fn seek_late_in_non_iso_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let mut failures = vec![];
    for (name, options) in [
        (
            "late.webm",
            "-c:v libvpx-vp9 -deadline realtime -cpu-used 8 -c:a libopus",
        ),
        ("late.ts", "-c:v libx264 -c:a aac"),
        ("late.mkv", "-c:v libx264 -c:a aac"),
        ("late.flv", "-c:v libx264 -c:a aac"),
        ("late.mpg", "-c:v mpeg2video -c:a mp2"),
        ("late.avi", "-c:v mpeg4 -c:a libmp3lame"),
        ("late.wmv", "-c:v wmv2 -c:a wmav2"),
    ] {
        let src = tmp.path().join(name);
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=160x90:rate=24:duration=40",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=48000:duration=40",
                "-g",
                "48"
            ])
            .args(options.split_ascii_whitespace())
            .arg(&src)
            .status()
            .unwrap()
            .success());
        let mut j = Job::capture_range(src, None, 33.125, 37.125).unwrap();
        j.destination(tmp.path().into()).unwrap();
        match export(&j) {
            Ok((file, method)) => {
                eprintln!("{name} {method}");
                assert_eq!(info(&file)["streams"][0]["nb_read_frames"], "96");
            }
            Err(e) => failures.push(format!("{name} {e}")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn explicit_video_signature_and_approved_track_are_frozen() {
    let tmp = tempfile::tempdir().unwrap();
    let path = generate(
        tmp.path(),
        "未知.bin",
        "-map 0:v -map 1:a -map 1:a -c:v libx264 -g 48 -c:a aac -f mp4",
    );
    assert_eq!(
        temporary(vec![path.to_string_lossy().into_owned()]).0.len(),
        1
    );
    let mut j = job(&path, false, Output::Mp4);
    j.automatic = false;
    assert!(j.run().unwrap_err().contains("确认"));
    j.track = Some(99);
    assert!(j.run().unwrap_err().contains("音轨不可用"));
    j.track = Some(2);
    let saved = Job::restore(&j.record().unwrap()).unwrap();
    assert_eq!(saved.track, Some(2));
    let (output, _) = export(&saved).unwrap();
    assert_eq!(info(&output)["streams"].as_array().unwrap().len(), 2);
    let mut original = Job::capture(path.clone(), None, 0., true).unwrap();
    original.output = Output::Webm;
    original.destination(tmp.path().into()).unwrap();
    let copy = original.run().unwrap();
    assert_eq!(copy.extension().unwrap(), "bin");
    assert_eq!(fs::read(path).unwrap(), fs::read(copy).unwrap());
}
