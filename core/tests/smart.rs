use framedeck_core::task::{Context, Job, Outcome, Stage};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};
use tempfile::tempdir;

fn generate(file: &Path, options: &[&str]) {
    let result = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=320x192:rate=30:duration=10",
        ])
        .args(options)
        .arg(file)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn export(src: &Path, dst: &Path, a: f64, b: f64, sdr: bool, hw: bool) -> (PathBuf, String) {
    let mut job = Job::capture_range(src.into(), src.parent().map(PathBuf::from), a, b).unwrap();
    job.destination(dst.into()).unwrap();
    job.compatible_sdr = sdr;
    job.hardware = hw;
    let job = Job::restore(&job.record().unwrap()).unwrap();
    assert_eq!((job.compatible_sdr, job.hardware), (sdr, hw));
    let methods = RefCell::new(Vec::new());
    let start = std::time::Instant::now();
    let outcome = job
        .execute(&Context {
            cancel: &AtomicBool::new(false),
            report: &|stage| {
                if let Stage::Method(s) = stage {
                    methods.borrow_mut().push(s);
                }
            },
        })
        .unwrap_or_else(|e| panic!("{}: {:?}", e, methods.borrow()));
    let Outcome::Saved(file) = outcome else {
        panic!("F5 must not enlarge the selection")
    };
    eprintln!("{a}..{b} {:?} {:?}", start.elapsed(), methods.borrow());
    assert!(!fs::read_dir(dst).unwrap().any(|p| p
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".framedeck-")));
    (file, methods.into_inner().pop().unwrap())
}

fn frames(src: &Path, start: f64, n: u32) -> Vec<String> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-xerror", "-ss", &start.to_string(), "-i"])
        .arg(src)
        .args([
            "-map",
            "0:v",
            "-frames:v",
            &n.to_string(),
            "-f",
            "framehash",
            "-",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let hashes: Vec<_> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter(|s| s.starts_with("0,"))
        .map(|s| s.rsplit(',').next().unwrap().trim().to_string())
        .collect();
    assert_eq!(hashes.len(), n as usize);
    hashes
}

fn avc(path: &Path, open: bool) {
    generate(
        path,
        &[
            "-itsoffset",
            "0.25",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=0.5*sin(2*PI*1200*t)*between(t\\,5\\,5.05)+0.01*sin(2*PI*440*t):s=48000:d=10",
            "-c:v",
            "libx264",
            "-profile:v",
            "main",
            "-g",
            "60",
            "-bf",
            "2",
            "-sc_threshold",
            "0",
            "-x264-params",
            if open { "open-gop=1" } else { "open-gop=0" },
            "-c:a",
            "aac",
        ],
    );
}

#[test]
fn closed_gop_avc_edges_and_continuous_aac() {
    let d = tempdir().unwrap();
    let src = d.path().join("智能 剪辑.mp4");
    avc(&src, false);
    let reference = frames(&src, 4., 120);
    for (a, b, edge) in [(4., 8., 0), (3.2, 8.2, 30), (4., 8.2, 6), (3.2, 8., 24)] {
        let (file, method) = export(&src, d.path(), a, b, false, false);
        assert!(
            method.contains(&format!("复制 120 帧，重编码 {edge} 帧")),
            "{method}"
        );
        let decoded = frames(&file, 0., 120 + edge);
        let head = ((4. - a) * 30.).round() as usize;
        assert_eq!(reference, decoded[head..head + 120]);
        let raw = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(file)
            .args(["-map", "0:a:0", "-f", "s16le", "-"])
            .output()
            .unwrap()
            .stdout;
        let pulse = raw
            .as_chunks::<2>()
            .0
            .iter()
            .position(|v| i16::from_le_bytes([v[0], v[1]]).unsigned_abs() > 6000)
            .unwrap();
        assert!(pulse.abs_diff(((5.25 - a) * 48000.).round() as usize) <= 1024);
    }
}

#[test]
fn incompatible_boundaries_use_full_render() {
    let d = tempdir().unwrap();
    let src = d.path().join("开放.mp4");
    avc(&src, true);
    for (a, b) in [(3.2, 8.2), (3.2, 3.4)] {
        let (_, method) = export(&src, d.path(), a, b, false, false);
        assert!(method.contains("全段精剪"), "{method}");
    }
}

#[test]
fn splice_cancel_and_failed_seam_are_atomic() {
    use std::cell::Cell;
    use std::sync::atomic::Ordering;
    let d = tempdir().unwrap();
    let src = d.path().join("中断.mp4");
    avc(&src, false);
    let mut job = Job::capture_range(src.clone(), None, 3.2, 8.2).unwrap();
    job.destination(d.path().into()).unwrap();
    let cancel = AtomicBool::new(false);
    let fallback = Cell::new(0);
    let cx = Context {
        cancel: &cancel,
        report: &|stage| {
            if let Stage::Writing(p) = stage {
                if p > 0 {
                    cancel.store(true, Ordering::Release);
                }
            }
            if let Stage::Method(msg) = stage {
                if msg.contains("全段") {
                    fallback.set(fallback.get() + 1);
                }
            }
        },
    };
    assert_eq!(
        job.execute(&cx).unwrap_err(),
        framedeck_core::task::CANCELLED
    );
    assert_eq!(fallback.get(), 0);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);

    // Damage only this test's private, uncommitted output before validating it.
    let tampered = Cell::new(false);
    let cx = Context {
        cancel: &AtomicBool::new(false),
        report: &|stage| {
            if let Stage::Method(msg) = stage {
                if msg.contains("全段") {
                    assert!(msg.contains("接缝校验"));
                    fallback.set(fallback.get() + 1);
                }
            } else if matches!(stage, Stage::Checking) && !tampered.replace(true) {
                let partial = fs::read_dir(d.path())
                    .unwrap()
                    .flatten()
                    .find(|e| e.path().extension().is_some_and(|v| v == "part"))
                    .unwrap();
                fs::write(partial.path(), b"truncated join").unwrap();
            }
        },
    };
    let Outcome::Saved(file) = job.execute(&cx).unwrap() else {
        panic!()
    };
    assert_eq!(fallback.get(), 1);
    assert_eq!(frames(&file, 0., 150).len(), 150);
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
}

#[test]
fn closed_hevc_copy_and_compatibility() {
    let d = tempdir().unwrap();
    let src = d.path().join("独立刷新.mp4");
    generate(
        &src,
        &[
            "-c:v",
            "libx265",
            "-x265-params",
            "log-level=error:pools=2:open-gop=0:scenecut=0:keyint=60",
            "-tag:v",
            "hvc1",
        ],
    );
    let (copy, method) = export(&src, d.path(), 2., 6., false, false);
    assert!(method.contains("视频直拷"), "{method}");
    assert_eq!(frames(&src, 2., 120), frames(&copy, 0., 120));
    let (_, method) = export(&src, d.path(), 2., 6., true, false);
    assert!(method.contains("libx264"), "{method}");
}

fn hdr(src: &Path, pq: bool) {
    let transfer = if pq { "smpte2084" } else { "arib-std-b67" };
    #[cfg(target_os = "macos")]
    let filter = format!(
        "setparams=range=limited:color_primaries=bt709:color_trc=bt709:colorspace=bt709,\
         scale=out_primaries=bt2020:out_transfer={transfer}:out_color_matrix=bt2020nc:out_range=tv,\
         format=yuv420p10le"
    );
    #[cfg(not(target_os = "macos"))]
    let filter=format!("setparams=range=limited:color_primaries=bt709:color_trc=bt709:colorspace=bt709,zscale=t=linear:npl=150,format=gbrpf32le,zscale=p=bt2020:t={transfer}:m=bt2020nc:r=tv:npl=150,format=yuv420p10le");
    generate(
        src,
        &[
            "-vf",
            &filter,
            "-pix_fmt",
            "yuv420p10le",
            "-c:v",
            "libx265",
            "-x265-params",
            if pq {
                "log-level=error:pools=2:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,50):max-cll=1000,400"
            } else {
                "log-level=error:pools=2"
            },
            "-color_primaries",
            "bt2020",
            "-color_trc",
            transfer,
            "-colorspace",
            "bt2020nc",
            "-color_range",
            "tv",
        ],
    );
}

#[test]
fn preserve_and_map_pq_and_hlg() {
    let d = tempdir().unwrap();
    for pq in [true, false] {
        let src = d.path().join(format!("hdr{pq}.mp4"));
        hdr(&src, pq);
        let photo = framedeck_core::clip::hdr_frame(src.clone(), 0.2).unwrap();
        assert!(photo.starts_with(b"\x89PNG"));
        let image = d.path().join("mapped.png");
        fs::write(&image, photo).unwrap();
        let rgb = |path: &Path| {
            let out = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(path)
                .args(["-frames:v", "1", "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
                .output()
                .unwrap();
            assert!(out.status.success());
            assert_eq!(out.stdout.len(), 320 * 192 * 3);
            out.stdout
        };
        let screenshot = rgb(&image);
        let policies = [(false, false), (true, false)];
        #[cfg(target_os = "macos")]
        let policies = policies.into_iter().chain([(false, true), (true, true)]);
        for (sdr, prefer_hw) in policies {
            let (output, method) = export(&src, d.path(), 0.2, 1.2, sdr, prefer_hw);
            if prefer_hw {
                assert!(
                    method.contains("_videotoolbox") || method.contains("软件"),
                    "{method}"
                );
            }
            let out=Command::new("ffprobe").args(["-v","error","-read_intervals","%+#2",
                "-show_entries","stream=codec_name,pix_fmt,color_transfer,color_primaries,color_space,color_range:frame_side_data","-show_frames","-of","json"])
                .arg(&output).output().unwrap();
            if sdr {
                let mapped = rgb(&output);
                let diff: usize = mapped
                    .iter()
                    .zip(&screenshot)
                    .map(|(a, b)| a.abs_diff(*b) as usize)
                    .sum();
                assert!(
                    diff < 10 * mapped.len(),
                    "mean RGB error {}",
                    diff / mapped.len()
                );
                for (primary, x) in [24, 78, 183].iter().enumerate() {
                    let offset = (160 * 320 + x) * 3;
                    let pixel = &mapped[offset..offset + 3];
                    assert!(
                        pixel[primary] > 120
                            && pixel[(primary + 1) % 3] < 100
                            && pixel[(primary + 2) % 3] < 100,
                        "{pixel:?}"
                    );
                }
            }
            let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            let stream = &value["streams"][0];
            assert_eq!(stream["codec_name"], if sdr { "h264" } else { "hevc" });
            assert_eq!(
                stream["pix_fmt"],
                if sdr { "yuv420p" } else { "yuv420p10le" }
            );
            assert_eq!(
                stream["color_transfer"],
                if sdr {
                    "bt709"
                } else if pq {
                    "smpte2084"
                } else {
                    "arib-std-b67"
                }
            );
            assert_eq!(
                stream["color_primaries"],
                if sdr { "bt709" } else { "bt2020" }
            );
            let data = value["frames"][0]["side_data_list"].to_string();
            assert_eq!(data.contains("34000/50000"), pq && !sdr);
            assert_eq!(data.contains("\"max_content\":1000"), pq && !sdr);
            assert!(method.contains(if sdr { "BT.709" } else { "10 位" }));
        }
    }
}

#[test]
fn hdr_output_contract_per_container() {
    use framedeck_core::task::Output;
    let d = tempdir().unwrap();
    let source = d.path().join("hdr.mp4");
    hdr(&source, true);
    let mut job = Job::capture_range(source, None, 0.2, 1.2).unwrap();
    job.destination(d.path().into()).unwrap();
    job.output = Output::Webm;
    job.automatic = false;
    assert!(job.run().unwrap_err().contains("兼容 SDR"));
    job.automatic = true;
    let automatic = job.run().unwrap();
    job.output = Output::Mkv;
    let mkv = job.run().unwrap();
    job.output = Output::Webm;
    job.compatible_sdr = true;
    let webm = job.run().unwrap();
    for (file, codec, transfer) in [
        (mkv, "hevc", "smpte2084"),
        (webm, "vp9", "bt709"),
        (automatic, "vp9", "bt709"),
    ] {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-show_streams", "-of", "json"])
            .arg(file)
            .output()
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(value["streams"][0]["codec_name"], codec);
        assert_eq!(value["streams"][0]["color_transfer"], transfer);
    }
}

#[test]
#[ignore = "requires scripts/test-media.ps1 and local encoder drivers"]
fn native_4k_and_hardware_probe() {
    let d = tempdir().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".deps");
    let avc = fixtures.join("S0-4K-AVC.mp4");
    let (file, method) = export(&avc, d.path(), 3.2, 8.2, false, true);
    assert!(method.contains("复制 120 帧，重编码 30 帧"), "{method}");
    assert_eq!(frames(&avc, 4., 120), frames(&file, 0.8, 120));
    for codec in ["AVC", "HEVC"] {
        let src = fixtures.join(format!("S0-4K-{codec}.mp4"));
        export(&src, d.path(), 3.2, 3.8, false, true);
    }
    let src = d.path().join("HDR.mp4");
    hdr(&src, true);
    export(&src, d.path(), 0.2, 1.2, false, true);
    export(&src, d.path(), 0.2, 1.2, true, true);
}
