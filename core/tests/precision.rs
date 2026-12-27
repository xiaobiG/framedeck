//! Decode a binary frame counter so a shifted cut cannot pass on duration alone.
use framedeck_core::task::{Context, Job, Mode, Range, Stage, CANCELLED};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::tempdir;

fn numbered(path: &Path, vfr: bool, silent: bool, offset: f64) {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-f",
        "rawvideo",
        "-pixel_format",
        "gray",
        "-video_size",
        "160x96",
        "-framerate",
        "24",
        "-i",
        "pipe:0",
    ]);
    if !silent {
        // A short clap at t=2 plus the track offset, over a continuous AAC stream.
        cmd.args([
            "-itsoffset",
            &offset.to_string(),
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.5*sin(2*PI*1200*t)*between(t\\,2\\,2.05)+0.01*sin(2*PI*440*t):s=48000:d=10",
            "-c:a",
            "aac",
        ]);
    }
    if vfr {
        cmd.args(["-vf", r"setpts=if(lt(N\,48)\,N\,48+2*(N-48))"]);
    }
    cmd.args([
        "-fps_mode",
        "passthrough",
        "-pix_fmt",
        "yuv420p",
        "-g",
        "480",
        "-bf",
        "3",
    ]);
    if silent {
        cmd.args([
            "-c:v",
            "libx265",
            "-x265-params",
            "scenecut=0:log-level=error:pools=2",
        ]);
    } else {
        cmd.args(["-c:v", "libx264", "-sc_threshold", "0"]);
    }
    let mut encoder = cmd.arg(path).stdin(Stdio::piped()).spawn().unwrap();
    let mut pipe = encoder.stdin.take().unwrap();
    for n in 0..240 {
        let line: Vec<u8> = (0..160)
            .map(|x| if n & (1 << (x / 20)) == 0 { 24 } else { 232 })
            .collect();
        pipe.write_all(&line.repeat(96)).unwrap();
    }
    drop(pipe);
    assert!(encoder.wait().unwrap().success());
}

fn decode(path: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-xerror", "-i"])
        .arg(path)
        .args(args)
        .arg("pipe:1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn check_ids(path: &Path, expected: std::ops::Range<u8>) {
    let bytes = decode(
        path,
        &[
            "-map",
            "0:v",
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
        ],
    );
    let ids: Vec<u8> = bytes
        .as_chunks::<{ 160 * 96 }>()
        .0
        .iter()
        .map(|frame| {
            (0..8).fold(0, |n, i| {
                n | (u8::from(frame[160 * 40 + i * 20 + 10] > 128) << i)
            })
        })
        .collect();
    assert_eq!(ids, expected.collect::<Vec<_>>());
}

fn clip(path: &Path, a: f64, b: f64) -> Job {
    let mut job = Job::capture_range(path.into(), None, a, b).unwrap();
    job.destination(path.parent().unwrap().into()).unwrap();
    job
}

#[test]
fn non_key_boundaries_aac_sync_and_frozen_retry() {
    let tmp = tempdir().unwrap();
    for offset in [0.0, 1.25] {
        let source = tmp.path().join(format!("拍板 {offset}.mp4"));
        numbered(&source, false, false, offset);
        let mut job = clip(&source, 17. / 24., 125. / 24.);
        assert_eq!(job.record(), None);
        job.root = Some(tmp.path().into());
        let copy = Job::restore(&job.record().unwrap()).unwrap();
        assert_eq!(
            copy.mode,
            Mode::Precise(Range {
                start: 708333,
                end: 5208333
            })
        );
        let output = copy.run().unwrap();
        check_ids(&output, 17..125);
        let pcm = decode(
            &output,
            &["-map", "0:a", "-ac", "1", "-ar", "48000", "-f", "s16le"],
        );
        let clap = pcm
            .as_chunks::<2>()
            .0
            .iter()
            .position(|p| i16::from_le_bytes(*p).unsigned_abs() > 6000)
            .unwrap();
        let expected = ((offset + 2. - 17. / 24.) * 48000.).round() as usize;
        println!(
            "AAC offset {offset}s: clap delta {} samples",
            clap as isize - expected as isize
        );
        assert!(clap.abs_diff(expected) <= 1024);
        assert!((pcm.len() / 2).abs_diff(216000) <= 1024);
    }
}

#[test]
fn webm_and_transport_stream_frame_ids_and_audio() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("counter.mp4");
    numbered(&src, false, false, 0.);
    for (name, args) in [
        (
            "片段.webm",
            "-c:v libvpx-vp9 -g 48 -deadline realtime -cpu-used 8 -c:a libopus",
        ),
        ("片段.ts", "-c copy"),
        ("片段.mkv", "-c copy"),
    ] {
        let file = tmp.path().join(name);
        assert!(Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&src)
            .args(args.split_ascii_whitespace())
            .arg(&file)
            .status()
            .unwrap()
            .success());
        let metadata = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-of",
                "json",
                "-show_entries",
                "stream=start_time:format=start_time",
            ])
            .arg(&file)
            .output()
            .unwrap();
        let meta: serde_json::Value = serde_json::from_slice(&metadata.stdout).unwrap();
        let offset = meta["streams"][0]["start_time"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap()
            - meta["format"]["start_time"]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap();
        for (a, b) in [(0, 24), (18, 126), (54, 55), (143, 199)] {
            let pts = |i: u8| {
                let t = f64::from(i) / 24.;
                offset
                    + if name.ends_with(".ts") {
                        t
                    } else {
                        (t * 1000.).round() / 1000.
                    }
            };
            eprintln!("{name} {a}..{b}  {} {}", pts(a), pts(b));
            let out = clip(&file, pts(a), pts(b)).run().unwrap();
            check_ids(&out, a..b);
            if a == 18 {
                let pcm = decode(
                    &out,
                    &["-map", "0:a", "-ac", "1", "-ar", "48000", "-f", "s16le"],
                );
                let clap = pcm
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .position(|p| i16::from_le_bytes(*p).unsigned_abs() > 6000)
                    .unwrap();
                eprintln!("{name} audio error {} samples", clap as i64 - 60000);
                assert!(clap.abs_diff(60_000) <= 1024);
            }
        }
    }
}

#[test]
fn variable_rate_long_gop_hevc_silent_and_single_frame() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("变帧率.mov");
    numbered(&path, true, true, 0.);
    for (first, stop) in [(0, 1), (19, 81), (49, 50), (233, 240)] {
        let pts = |n: u8| f64::from(n.min(48)) / 24. + f64::from(n.saturating_sub(48)) / 12.;
        println!("frames {first}..{stop}");
        let output = clip(&path, pts(first), pts(stop)).run().unwrap();
        check_ids(&output, first..stop);
        let codecs = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name",
                "-of",
                "csv=p=0",
            ])
            .arg(output)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&codecs.stdout).trim(), "hevc");
    }
}

#[test]
#[ignore = "requires scripts/test-media.ps1 -Large"]
fn precise_cut_beyond_seven_gib() {
    let tmp = tempdir().unwrap();
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".deps/S0-4K-large.mp4");
    assert!(file.metadata().unwrap().len() > 7 * 1024 * 1024 * 1024);
    let a = 2660. + 7. / 30.;
    let mut job = Job::capture_range(file, None, a, a + 1.).unwrap();
    job.destination(tmp.path().into()).unwrap();
    let output = job.run().unwrap();
    assert!(output.ends_with("S0-4K-large_00-44-20.233_00-44-21.233.mp4"));
    let data = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height,nb_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(output)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&data.stdout).trim(), "3840,2160,30");
}

#[test]
fn shifted_movie_origin_fractional_rate_and_long_selection() {
    let tmp = tempdir().unwrap();
    let file = tmp.path().join("偏移.m4v");
    assert!(Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=size=96x54:rate=30000/1001:duration=304",
            "-c:v",
            "libx264",
            "-threads:v",
            "2",
            "-g",
            "180",
            "-output_ts_offset",
            "7",
            "-f",
            "mp4"
        ])
        .arg(&file)
        .status()
        .unwrap()
        .success());
    let a = 17. * 1001. / 30000.;
    let out = clip(&file, a, a + 300.3).run().unwrap();
    let data = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=nb_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(out)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&data.stdout).trim(), "9000");
}

#[test]
fn tagged_ten_bit_sdr_is_preserved_and_incomplete_hdr_is_rejected() {
    let tmp = tempdir().unwrap();
    for transfer in ["bt709", "smpte2084", "arib-std-b67", "unknown"] {
        let path = tmp.path().join(format!("{transfer}.mp4"));
        assert!(Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                // FFmpeg 9 propagates the source frame's transfer characteristic
                // to x265 even when the output has an explicit -color_trc.
                &format!("testsrc2=size=160x96:rate=24:duration=1,setparams=color_trc={transfer}"),
                "-pix_fmt",
                "yuv420p10le",
                "-c:v",
                "libx265",
                "-x265-params",
                "log-level=error:pools=2",
                "-color_trc",
                transfer
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success());
        let tags = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=color_transfer",
                "-of",
                "csv=p=0",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(tags.status.success());
        assert_eq!(String::from_utf8_lossy(&tags.stdout).trim(), transfer);
        let result = clip(&path, 0.25, 0.75).run();
        if transfer == "bt709" {
            let out = result.unwrap();
            let data = Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "stream=codec_name,pix_fmt,nb_frames",
                    "-of",
                    "csv=p=0",
                ])
                .arg(out)
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&data.stdout).trim(),
                "hevc,yuv420p10le,12"
            );
        } else {
            assert!(result.unwrap_err().contains("SDR"));
        }
    }
}

#[test]
fn invalid_and_cancelled_ranges_leave_no_output() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join("源.mp4");
    numbered(&path, false, false, 0.);
    for (a, b) in [
        (-1., 0.),
        (1., 1.),
        (2., 0.),
        (0., f64::NAN),
        (f64::INFINITY, 1.),
    ] {
        assert!(Job::capture_range(path.clone(), None, a, b).is_err());
    }
    assert!(clip(&path, 2., 11.).run().is_err());
    let cancel = AtomicBool::new(false);
    let cx = Context {
        cancel: &cancel,
        report: &|stage| {
            if matches!(stage, Stage::Writing(_)) {
                cancel.store(true, Ordering::Release)
            }
        },
    };
    assert_eq!(clip(&path, 2., 7.).execute(&cx).unwrap_err(), CANCELLED);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}
