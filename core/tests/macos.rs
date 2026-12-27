//! Do not accept a relabelled or clipped BT.709 image on the Mac filter path.
#![cfg(target_os = "macos")]

use std::process::Command;

#[test]
fn highlight_steps_survive_sdr_mapping() {
    let dir = tempfile::tempdir().unwrap();
    for transfer in ["smpte2084", "arib-std-b67"] {
        let source = dir.path().join(format!("{transfer}.mp4"));
        let bars = format!(
            "nullsrc=320x192:r=24:d=1,format=yuv420p10le,\
             geq=lum='64+floor(X/20)*876/15':cb=512:cr=512,\
             setparams=range=limited:color_primaries=bt2020:color_trc={transfer}:colorspace=bt2020nc"
        );
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &bars,
                "-c:v",
                "libx265",
                "-x265-params",
                "log-level=error:pools=2:lossless=1",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success());
        let mapped = framedeck_core::clip::hdr_frame(source, 0.25).unwrap();
        let file = dir.path().join(format!("{transfer}.png"));
        std::fs::write(&file, mapped).unwrap();
        let gray = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(file)
            .args(["-pix_fmt", "gray", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert!(gray.status.success());
        assert_eq!(gray.stdout.len(), 320 * 192);
        let levels: Vec<u8> = gray.stdout[0..320].chunks(20).map(|s| s[10]).collect();
        eprintln!("{transfer} mapped steps {levels:?}");
        assert!(levels[0] < 5 && levels[15] > 245);
        assert!(levels.windows(2).all(|p| p[1] > p[0].saturating_add(2)));
        // The two curves cross near mid-gray. At 80% signal a simple
        // relabel would yield 204 for both. Check opposite sides of it.
        if transfer == "smpte2084" {
            assert!(levels[12] > 210);
        } else {
            assert!(levels[12] < 198);
        }
    }
}
