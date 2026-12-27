#[path = "support/automatic.rs"]
mod support;
use std::path::Path;
use support::{damage, precise, sample, streams};

#[test]
#[ignore = "requires the staged Windows test build or the macOS app"]
fn staged_player_decodes_and_validates_recovery_fragment() {
    let tools = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(if cfg!(target_os = "macos") {
            "build-macos/FrameDeck.app/Contents/MacOS/Tools"
        } else {
            "out/FrameDeck-Test/Tools"
        });
    framedeck_core::use_media_tools(tools);
    let tmp = tempfile::tempdir().unwrap();
    let path = sample(
        tmp.path(),
        "rescue.mp4",
        "-map 0:v -map 1:a -c:v libx264 -g 48 -c:a aac",
    );
    let (out, _, msg) = damage(&precise(&path), 3);
    let tracks = streams(&out.unwrap());
    assert_eq!(tracks[0]["nb_read_frames"], "24");
    assert_eq!(tracks.len(), 2);
    assert!(msg.contains("播放器解码"), "{msg}");
}
