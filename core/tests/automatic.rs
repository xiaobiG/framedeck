#[path = "support/automatic.rs"]
mod support;
use framedeck_core::task::{Context, Job, Stage, CANCELLED};
use serde_json::Value;
use std::{
    cell::Cell,
    fs,
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use support::{damage, precise, sample, streams};

#[test]
fn default_long_gop_is_exact_and_faststart() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(
        tmp.path(),
        "long.mp4",
        "-map 0:v -c:v libx264 -g 288 -sc_threshold 0",
    );
    let j = Job::new(path, tmp.path().into(), 5.25).unwrap();
    let out = j.run().unwrap();
    assert!(out.ends_with("long_00-00-03.250_00-00-08.250.mp4"));
    let tracks = streams(&out);
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0]["nb_read_frames"], "120");
    let bytes = fs::read(out).unwrap();
    let pos = |key: &[u8]| bytes.windows(4).position(|w| w == key).unwrap();
    assert!(pos(b"moov") < pos(b"mdat"));
}

#[test]
fn chosen_tracks_survive_recovery_and_follow_playback() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(tmp.path(), "tracks.mkv", "-map 0:v -map 2:v -map 1:a -map 3:a -c:v libx264 -g 48 -c:a flac -disposition:v:0 0 -disposition:v:1 default -disposition:a:0 0 -disposition:a:1 default");
    let mut j = precise(&path);
    let default = streams(&j.run().unwrap());
    assert_eq!(default.len(), 2);
    assert_eq!(default[0]["width"], 128);
    assert_eq!(default[1]["channels"], 2);
    j.video = Some(0);
    j.track = Some(2);
    let restored = Job::restore(&j.record().unwrap()).unwrap();
    assert!(restored.automatic && restored.rescue);
    let current = streams(&restored.run().unwrap());
    assert_eq!(current[0]["width"], 160);
    assert_eq!(current[1]["channels"], 1);
    assert_eq!(current[1]["sample_rate"], "48000");
    assert_eq!(current[1]["profile"], "LC");
    let mut quick = Job::new(path, tmp.path().into(), 3.).unwrap();
    quick.video = Some(1);
    assert_eq!(streams(&quick.run().unwrap())[0]["width"], 128);
}

#[test]
fn language_fallback_and_legacy_manual_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(tmp.path(),"language.mkv","-map 0:v -map 1:a -map 3:a -c:v libx264 -c:a aac -disposition:a:0 0 -disposition:a:1 0 -metadata:s:a:0 language=eng -metadata:s:a:1 language=zho");
    let mut j = precise(&path);
    j.track = Some(99);
    let s = streams(&j.run().unwrap());
    assert_eq!(s[1]["channels"], 2);
    let mut legacy: Value = serde_json::from_str(&j.record().unwrap()).unwrap();
    for name in ["automatic", "rescue", "video"] {
        legacy.as_object_mut().unwrap().remove(name);
    }
    let old = Job::restore(&legacy.to_string()).unwrap();
    assert!(!old.automatic && !old.rescue);
    assert!(old.run().unwrap_err().contains("音轨不可用"));
}

#[test]
fn automatic_repair_mkv_and_silent_are_verified_and_disclosed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(
        tmp.path(),
        "repair.mp4",
        "-map 0:v -map 1:a -c:v libx264 -g 48 -c:a aac",
    );
    let mut j = precise(&path);
    let (out, count, notice) = damage(&j, 1);
    assert!(notice.contains("容错") && count == 2);
    assert_eq!(streams(&out.unwrap())[0]["nb_read_frames"], "24");
    let (out, count, notice) = damage(&j, 2);
    let file = out.unwrap();
    assert!(notice.contains("MKV") && count == 3 && file.extension().unwrap() == "mkv");
    assert_eq!(streams(&file).len(), 2);
    let (out, count, notice) = damage(&j, 3);
    assert!(notice.contains("仅保存画面") && count == 4);
    assert_eq!(streams(&out.unwrap()).len(), 1);
    j.rescue = false;
    let (out, count, _) = damage(&j, 5);
    assert!(out.is_err() && count == 2);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 4);
}

#[test]
fn remux_retries_audio_then_uses_alternate_and_respects_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(
        tmp.path(),
        "audio.mp4",
        "-map 0:v -map 1:a -map 3:a -c:v libx264 -g 48 -bf 0 -c:a aac",
    );
    let quick = Job::new(path.clone(), tmp.path().into(), 3.).unwrap();
    let (out, count, _) = damage(&quick, 1);
    assert_eq!(count, 2);
    assert_eq!(streams(&out.unwrap())[1]["sample_rate"], "48000");
    let j = precise(&path);
    let (out, count, notice) = damage(&j, 1);
    assert!(notice.contains("改用音频流 #2") && count == 2);
    assert_eq!(streams(&out.unwrap())[1]["channels"], 2);
    let cancel = AtomicBool::new(false);
    let count = Cell::new(0);
    let result = j.execute(&Context {
        cancel: &cancel,
        report: &|s| {
            if let Stage::Method(_) = s {
                count.set(count.get() + 1);
            }
            if matches!(s, Stage::Checking) {
                cancel.store(true, Ordering::Release);
            }
        },
    });
    assert_eq!(result.unwrap_err(), CANCELLED);
    assert_eq!(count.get(), 1);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 3);
}

#[test]
fn surround_sound_retained_then_downmixed_on_failure() {
    let tmp = tempfile::tempdir().unwrap();
    for (layout, channels) in [("5.1", 6), ("7.1", 8)] {
        let path = sample(tmp.path(), &format!("surround-{layout}.mkv"),
            &format!("-f lavfi -i anullsrc=cl={layout}:r=48000:d=12 -map 0:v -map 4:a -c:v libx264 -g 48 -c:a flac"));
        let j = precise(&path);
        let src = streams(&j.run().unwrap());
        assert_eq!(src[1]["channels"], channels);
        let (out, count, notice) = damage(&j, 1);
        assert!(count == 2 && notice.contains("立体声"));
        assert_eq!(streams(&out.unwrap())[1]["channels"], 2);
    }
}

#[test]
fn corrupt_middle_of_aac_is_not_published_as_a_clean_remux() {
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(
        tmp.path(),
        "broken.mp4",
        "-map 0:v -map 1:a -map 3:a -c:v libx264 -g 48 -sc_threshold 0 -bf 0 -c:a aac",
    );
    // Damage the middle of the first mono track only. Both endpoints
    // and the stereo alternate remain readable.
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "packet=pts_time,pos,size",
            "-of",
            "json",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let meta: Value = serde_json::from_slice(&probe.stdout).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let mut damaged = 0;
    for packet in meta["packets"].as_array().unwrap() {
        let number = |k: &str| packet[k].as_str().unwrap().parse::<usize>().unwrap();
        let t = packet["pts_time"].as_str().unwrap().parse::<f64>().unwrap();
        if (5.0..7.0).contains(&t) {
            let start = number("pos");
            bytes[start..start + number("size")].fill(0xff);
            damaged += 1;
        }
    }
    assert!(damaged > 60);
    fs::write(&path, &bytes).unwrap();
    let quick = Job::new(path.clone(), tmp.path().into(), 6.).unwrap();
    let mut cut = Job::capture_range(path.clone(), None, 4.25, 8.25).unwrap();
    cut.destination(tmp.path().into()).unwrap();
    for task in [quick, cut] {
        let (out, _, notice) = damage(&task, 0);
        let file = out.unwrap();
        assert!(notice.contains("改用音频流 #2"), "{notice}");
        assert_eq!(streams(&file)[1]["channels"], 2);
        assert!(Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-xerror", "-i"])
            .arg(file)
            .args(["-f", "null", "-"])
            .status()
            .unwrap()
            .success());
    }
    assert_eq!(fs::read(&path).unwrap(), bytes);
}
