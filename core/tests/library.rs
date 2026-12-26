use framedeck_core::{
    history::{Bookmark, History, Settings},
    library::{scan, temporary, BATCH},
};
use std::{cell::Cell, fs, path::Path};
use tempfile::tempdir;

fn path(dir: &Path, name: &str) -> String {
    dir.join(name).to_str().unwrap().replace('\\', "/")
}

fn file(dir: &Path, name: &str) -> String {
    let p = dir.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, b"nonempty").unwrap();
    path(dir, name)
}

#[test]
fn portable_folder_moves_bookmarks_output_and_interrupted_tasks_together() {
    use framedeck_core::task::{Job, CHANGED};
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("原目录");
    let dest = tmp.path().join("新 目录");
    let movie = file(&src, "素材/片段.mp4");
    let root = path(&src, "素材");
    let output = path(&src, "成品");
    fs::create_dir(&output).unwrap();
    let mut mark = Bookmark {
        path: movie.clone(),
        millis: 1934,
        ..Default::default()
    };
    {
        let db = History::open_scoped(&src.join("db"), Some(src.clone())).unwrap();
        db.select(&root).unwrap();
        db.save(&root, &mark).unwrap();
        db.output(&output).unwrap();
        let mut job = Job::capture(movie.into(), Some(root.into()), 0.0, true).unwrap();
        job.destination(output.into()).unwrap();
        db.track("pending", Some(&job)).unwrap();
    }
    fs::rename(&src, &dest).unwrap();
    let db = History::open_scoped(&dest.join("db"), Some(dest.clone())).unwrap();
    let settings = db.settings().unwrap();
    assert_eq!(settings.root, path(&dest, "素材"));
    assert_eq!(settings.output, path(&dest, "成品"));
    mark.path = path(&dest, "素材/片段.mp4");
    assert_eq!(db.select(&settings.root).unwrap(), mark);
    let job = Job::restore(&db.unfinished().unwrap()[0].1).unwrap();
    assert_eq!(job.source, Path::new(&mark.path));
    assert_eq!(job.folder, Path::new(&settings.output));
    assert_eq!(job.run().unwrap(), dest.join("成品/片段.mp4"));
    fs::write(job.source.clone(), "replacement").unwrap();
    assert_eq!(job.run().unwrap_err(), CHANGED);
}

#[test]
fn portable_storage_preserves_external_paths_and_rejects_parent_traversal() {
    let tmp = tempdir().unwrap();
    let base = tmp.path().join("app");
    let db = History::open_scoped(Path::new(":memory:"), Some(base)).unwrap();
    let external = path(tmp.path(), "app2/videos");
    db.select(&external).unwrap();
    db.output("@app/../outside").unwrap();
    assert_eq!(
        db.settings().unwrap(),
        Settings {
            root: external,
            output: String::new()
        }
    );
}

#[test]
fn ignored_subtrees_and_duplicate_names_under_explicit_dot_root() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join(".素材 1");
    let a = file(&root, "同名.MP4");
    let b = file(&root, "项目.v2/同名.MP4");
    let c = file(&root, "项目.v2/Thumbs.db.mp4");
    for ignored in [
        ".cache/nested.mp4",
        "__macosx/x.mp4",
        "$recycle.Bin/x.mp4",
        "system volume information/x.mp4",
        "._metadata.mp4",
        "Thumbs.db",
        "Desktop.ini",
        "notes.txt",
    ] {
        file(&root, ignored);
    }
    fs::write(root.join("empty.mp4"), []).unwrap();
    let mut paths = Vec::new();
    let report = scan(&root, || false, |batch| paths.extend(batch)).unwrap();
    assert_eq!(paths, vec![a, c, b]);
    assert_eq!(report.skipped, 9);
    assert_eq!(report.unreadable, 0);
}

#[test]
fn extensionless_video_uses_signature_instead_of_accepting_every_file() {
    let tmp = tempdir().unwrap();
    let video = path(tmp.path(), "片段");
    fs::write(&video, b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00").unwrap();
    let other = file(tmp.path(), "README");
    let mut found = Vec::new();
    let report = scan(tmp.path(), || false, |files| found.extend(files)).unwrap();
    assert_eq!(found, std::slice::from_ref(&video));
    assert_eq!(report.skipped, 1);
    assert_eq!(temporary(vec![other, video]), (found, 1));
}

#[test]
fn explicit_files_preserve_input_order_and_repeated_drops() {
    let tmp = tempdir().unwrap();
    let a = file(tmp.path(), "a/同名.mp4");
    let b = file(tmp.path(), "b/同名.mp4");
    let hidden = file(tmp.path(), ".clip.mkv");
    let wrong = file(tmp.path(), "sound.mp3");
    let folder = path(tmp.path(), "a");
    let (actual, skipped) = temporary(vec![
        b.clone(),
        hidden,
        a.clone(),
        folder,
        wrong,
        a.clone(),
        String::new(),
    ]);
    assert_eq!(actual, vec![b, a.clone(), a]);
    assert_eq!(skipped, 4);
}

#[test]
fn scan_is_batched_and_cancellable_and_reports_invalid_roots() {
    let tmp = tempdir().unwrap();
    for i in 0..(BATCH * 2 + 1) {
        file(tmp.path(), &format!("{i}.mp4"));
    }
    let mut batches = vec![];
    scan(tmp.path(), || false, |files| batches.push(files.len())).unwrap();
    assert_eq!(batches, vec![BATCH, BATCH, 1]);
    let seen = Cell::new(0);
    scan(
        tmp.path(),
        || seen.get() > 0,
        |files| seen.set(seen.get() + files.len()),
    )
    .unwrap();
    assert_eq!(seen.get(), BATCH);
    assert!(scan(&tmp.path().join("missing"), || false, |_| panic!()).is_err());
    assert!(scan(&tmp.path().join("1.mp4"), || false, |_| panic!()).is_err());
}

#[cfg(windows)]
#[test]
fn skips_windows_hidden_files() {
    use std::process::Command;
    let tmp = tempdir().unwrap();
    let hidden = file(tmp.path(), "hidden.mp4");
    let normal = file(tmp.path(), "normal.mp4");
    assert!(Command::new("attrib")
        .arg("+H")
        .arg(tmp.path().join("hidden.mp4"))
        .status()
        .unwrap()
        .success());
    let mut paths = Vec::new();
    scan(tmp.path(), || false, |files| paths.extend(files)).unwrap();
    assert_eq!(paths, vec![normal]);
    assert_eq!(temporary(vec![hidden]), (vec![], 1));
}

#[test]
fn reopen_restores_the_correct_directory_and_output_without_cross_writes() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("浏览 记录.sqlite3");
    let a = path(tmp.path(), "素材 A");
    let b = path(tmp.path(), "素材 B");
    let out = path(tmp.path(), "保存");
    let first = Bookmark {
        path: format!("{a}/one/同名.mp4"),
        millis: 6578,
        paused: true,
        mode: 2,
    };
    let second = Bookmark {
        path: format!("{b}/one/同名.mp4"),
        millis: 15,
        paused: false,
        mode: 1,
    };
    {
        let con = History::open(&db).unwrap();
        assert_eq!(con.settings().unwrap(), Settings::default());
        assert_eq!(con.select(&a).unwrap(), Bookmark::default());
        con.save(&a, &first).unwrap();
        con.output(&out).unwrap();
        con.select(&b).unwrap();
        con.save(&b, &second).unwrap();
        assert!(con.save(&a, &second).is_err());
    }
    let con = History::open(&db).unwrap();
    assert_eq!(
        con.settings().unwrap(),
        Settings {
            root: b.clone(),
            output: out
        }
    );
    assert_eq!(con.select(&b).unwrap(), second);
    assert_eq!(con.select(&a).unwrap(), first);
    let new = Bookmark {
        millis: 12345,
        ..first
    };
    con.save(&a, &new).unwrap();
    assert_eq!(con.select(&a).unwrap(), new);
}
