//! Local video discovery. Paths sent to Qt use '/' on Windows, including UNC roots.
use std::{
    fs::{self, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const TYPES: &[&str] = &[
    "mp4", "m4v", "mkv", "mov", "webm", "avi", "ts", "mts", "m2ts", "mpg", "mpeg", "flv", "wmv",
    "ogv", "3gp", "3g2", "vob", "asf", "mxf", "f4v", "divx", "m2v", "mjpeg", "rm", "rmvb",
];
pub const BATCH: usize = 64;

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub skipped: usize,
    pub unreadable: usize,
}

fn excluded(name: &str) -> bool {
    name.starts_with('.')
        || [
            "__MACOSX",
            "$RECYCLE.BIN",
            "System Volume Information",
            "Thumbs.db",
            "Desktop.ini",
        ]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name))
}

fn special(meta: &Metadata) -> bool {
    if meta.is_symlink() {
        return true;
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        if meta.st_flags() & libc::UF_HIDDEN != 0 {
            return true;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Hidden, system and reparse points (including directory junctions).
        if meta.file_attributes() & (0x2 | 0x4 | 0x400) != 0 {
            return true;
        }
    }
    false
}

fn video(path: &Path, meta: &Metadata, explicit: bool) -> io::Result<bool> {
    if !meta.is_file() || meta.len() == 0 {
        return Ok(false);
    }
    if let Some(ext) = path.extension() {
        if ext
            .to_str()
            .is_some_and(|ext| TYPES.iter().any(|s| s.eq_ignore_ascii_case(ext)))
        {
            return Ok(true);
        }
        if !explicit {
            return Ok(false);
        }
    }
    // Sniff unknown extensions on explicit drops without opening every
    // unrelated file when recursively enumerating a directory.
    let mut header = [0; 512];
    let n = fs::File::open(path)?.read(&mut header)?;
    Ok(infer::is_video(&header[..n]))
}

fn display_path(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    Some(if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    })
}

/// Only file names are filtered for explicit files. A hidden parent may be user-selected.
pub fn temporary(paths: Vec<String>) -> (Vec<String>, usize) {
    let count = paths.len();
    let accepted: Vec<String> = paths
        .into_iter()
        .filter_map(|input| {
            let path = Path::new(&input);
            if !path.is_absolute() || excluded(path.file_name()?.to_str()?) {
                return None;
            }
            let meta = fs::symlink_metadata(path).ok()?;
            if special(&meta) || !video(path, &meta, true).ok()? {
                return None;
            }
            display_path(path)
        })
        .collect();
    let skipped = count - accepted.len();
    (accepted, skipped)
}

/// Iterate without following child links. Sort each directory separately; don't wait
/// for the full tree before showing results. Cancellation also applies within a folder.
pub fn scan(
    root: &Path,
    cancelled: impl Fn() -> bool,
    mut deliver: impl FnMut(Vec<String>),
) -> io::Result<Report> {
    if !root.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "absolute path required",
        ));
    }
    let mut pending = vec![root.to_path_buf()];
    let mut report = Report::default();
    let mut batch = Vec::with_capacity(BATCH);
    let mut last_batch: Option<Instant> = None;
    while let Some(directory) = pending.pop() {
        if cancelled() {
            return Ok(report);
        }
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(err) if directory == root => return Err(err),
            Err(_) => {
                report.unreadable += 1;
                continue;
            }
        };
        let mut children: Vec<PathBuf> = Vec::new();
        let mut files = Vec::new();
        for entry in entries {
            if cancelled() {
                return Ok(report);
            }
            let Ok(entry) = entry else {
                report.unreadable += 1;
                continue;
            };
            if excluded(&entry.file_name().to_string_lossy()) {
                report.skipped += 1;
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                report.unreadable += 1;
                continue;
            };
            if special(&meta) {
                report.skipped += 1;
            } else if meta.is_dir() {
                children.push(entry.path());
            } else {
                let path = entry.path();
                match video(&path, &meta, false) {
                    Ok(true) => match display_path(&path) {
                        Some(path) => files.push(path),
                        None => report.unreadable += 1,
                    },
                    Ok(false) => report.skipped += 1,
                    Err(_) => report.unreadable += 1,
                }
            }
        }
        children.sort();
        pending.extend(children.into_iter().rev());
        files.sort();
        for path in files {
            if cancelled() {
                return Ok(report);
            }
            batch.push(path);
            if batch.len() == BATCH {
                deliver(std::mem::replace(&mut batch, Vec::with_capacity(BATCH)));
                last_batch = Some(Instant::now());
            }
        }
        // Show the first folder promptly, then coalesce small subdirectories.
        if !batch.is_empty()
            && last_batch.is_none_or(|t| t.elapsed() >= Duration::from_millis(50))
            && !cancelled()
        {
            deliver(std::mem::replace(&mut batch, Vec::with_capacity(BATCH)));
            last_batch = Some(Instant::now());
        }
    }
    // Flush even if the last subdirectory was unreadable.
    if !batch.is_empty() && !cancelled() {
        deliver(batch);
    }
    Ok(report)
}
