//! Frozen job input. The worker never reads the current player, list or destination.
use crate::clip;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};
use tempfile::Builder;

pub type Result<T> = std::result::Result<T, String>;
pub const CANCELLED: &str = "已取消";
pub const CHANGED: &str = "源文件已被替换或修改，请重新打开文件再提交";
pub const NO_SPACE: &str = "目标磁盘空间不足，请更换目录后重试";
pub const SECOND: i64 = 1_000_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Output {
    #[default]
    Mp4,
    Mkv,
    Webm,
}

impl Output {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }

    pub fn muxer(self) -> &'static str {
        match self {
            Self::Mkv => "matroska",
            _ => self.extension(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Quick,
    Extended,
    Short,
    Precise(Range),
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub start: i64,
    pub end: i64,
}

impl Range {
    pub fn length(self) -> i64 {
        self.end - self.start
    }
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub request: Range,
    pub aligned: Option<Range>,
    pub can_encode: bool,
    pub reason: String,
}

#[derive(Debug)]
pub enum Outcome {
    Saved(PathBuf),
    Decide(Choice),
}

#[derive(Debug, Clone)]
pub enum Stage {
    Method(String),
    Notice(String),
    Probing,
    Range(Range, Range),
    Writing(i32),
    Checking,
}

pub struct Context<'a> {
    pub cancel: &'a AtomicBool,
    pub report: &'a dyn Fn(Stage),
}

impl Context<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
    pub fn check(&self) -> Result<()> {
        if self.cancelled() {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Identity {
    volume: u64,
    file: u64,
    bytes: u64,
    modified: SystemTime,
}

fn identify(file: &File) -> Result<Identity> {
    let meta = file.metadata().map_err(|_| "无法读取源文件属性")?;
    if !meta.is_file() || meta.len() == 0 {
        return Err("源文件为空或无效".into());
    }
    #[cfg(windows)]
    let (volume, id) = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // The borrowed handle lives through the call. Windows fills the output structure.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err("无法核对源文件身份".into());
        }
        (
            info.dwVolumeSerialNumber as u64,
            ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
        )
    };
    #[cfg(unix)]
    let (volume, id) = {
        use std::os::unix::fs::MetadataExt;
        (meta.dev(), meta.ino())
    };
    Ok(Identity {
        volume,
        file: id,
        bytes: meta.len(),
        modified: meta.modified().map_err(|_| "无法获取源文件修改时间")?,
    })
}

fn read_source(path: &Path) -> Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(1); // deny writes and replacement for the duration of this operation
    }
    opts.open(path)
        .map_err(|_| "源文件已移动、正在写入或无法读取，请重新打开".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub source: PathBuf,
    pub root: Option<PathBuf>,
    pub folder: PathBuf,
    pub at: i64,
    pub mode: Mode,
    // Interrupted S3 jobs retain their original H.264 SDR output contract.
    #[serde(default = "legacy_sdr")]
    pub compatible_sdr: bool,
    #[serde(default)]
    pub hardware: bool,
    #[serde(default)]
    pub smart: bool,
    #[serde(default)]
    pub output: Output,
    // Absolute ffprobe indices frozen when the shortcut was pressed. In
    // automatic mode these are preferences, in manual mode track is binding.
    #[serde(default)]
    pub track: Option<i32>,
    #[serde(default)]
    pub video: Option<i32>,
    // Older journal entries retain their explicit S5 choices.
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub rescue: bool,
    identity: Identity,
}

fn legacy_sdr() -> bool {
    true
}

impl Job {
    pub fn new(source: PathBuf, folder: PathBuf, position: f64) -> Result<Self> {
        let mut job = Self::capture(source, None, position, false)?;
        job.destination(folder)?;
        Ok(job)
    }

    pub fn capture(
        source: PathBuf,
        root: Option<PathBuf>,
        position: f64,
        copy: bool,
    ) -> Result<Self> {
        if !position.is_finite() || !(0.0..=1e9).contains(&position) || !source.is_absolute() {
            return Err("视频位置或路径无效".into());
        }
        let identity = identify(&read_source(&source)?)?;
        let job = Self {
            source,
            root,
            folder: PathBuf::new(),
            at: (position * SECOND as f64).round() as i64,
            compatible_sdr: false,
            hardware: false,
            smart: true,
            output: Output::default(),
            track: None,
            video: None,
            automatic: true,
            rescue: true,
            mode: if copy { Mode::Copy } else { Mode::Quick },
            identity,
        };
        job.relative()?;
        Ok(job)
    }

    pub fn capture_range(
        source: PathBuf,
        root: Option<PathBuf>,
        start: f64,
        end: f64,
    ) -> Result<Self> {
        let mut job = Self::capture(source, root, start, false)?;
        let end_us = (end * SECOND as f64).round() as i64;
        if !(0.0..=1e9).contains(&end) || end_us <= job.at {
            return Err("请将 B 点标在 A 点之后".into());
        }
        job.mode = Mode::Precise(Range {
            start: job.at,
            end: end_us,
        });
        Ok(job)
    }

    pub fn destination(&mut self, folder: PathBuf) -> Result<()> {
        if !folder.is_absolute() {
            return Err("请先选择保存目录".into());
        }
        self.folder = folder;
        Ok(())
    }

    pub fn bytes(&self) -> u64 {
        self.identity.bytes
    }

    // No temporary-list path is ever serialized to the recovery database.
    pub fn record(&self) -> Option<String> {
        self.root.as_ref()?;
        serde_json::to_string(self).ok()
    }

    pub fn restore(record: &str) -> Option<Self> {
        let mut job: Self = serde_json::from_str(record).ok()?;
        job.root.as_ref()?;
        job.relative().ok()?;
        if !job.source.is_absolute()
            || !job.folder.is_absolute()
            || !(0..=1_000_000_000 * SECOND).contains(&job.at)
        {
            return None;
        }
        if let Mode::Precise(r) = job.mode {
            if r.start != job.at || r.end <= r.start || r.end > 1_000_000_000 * SECOND {
                return None;
            }
        }
        // Confirm expanded boundaries again if a previous remux was interrupted.
        if job.mode == Mode::Extended {
            job.mode = Mode::Quick;
        }
        Some(job)
    }

    fn relative(&self) -> Result<&Path> {
        let Some(base) = &self.root else {
            return Ok(Path::new(""));
        };
        let relative = self
            .source
            .strip_prefix(base)
            .map_err(|_| "源文件不在当前目录中")?;
        if !base.is_absolute()
            || relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err("源文件相对路径无效".into());
        }
        relative.parent().ok_or_else(|| "源文件缺少名称".into())
    }

    fn target_dir(&self) -> Result<PathBuf> {
        if !self.folder.is_absolute() || !self.folder.is_dir() {
            return Err("目标目录已移动或无法访问，请更换目录后重试".into());
        }
        let mut dir = self.folder.clone();
        for part in self.relative()?.components() {
            dir.push(part);
            if let Err(err) = fs::create_dir(&dir) {
                if err.kind() != io::ErrorKind::AlreadyExists {
                    return Err(write_error(err));
                }
            }
            let meta = fs::symlink_metadata(&dir).map_err(write_error)?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    return Err("目标子目录为链接，请更换保存目录".into());
                }
            }
            if !meta.is_dir() || meta.is_symlink() {
                return Err("目标子目录被同名文件或链接占用".into());
            }
        }
        Ok(dir)
    }

    pub(crate) fn verified(&self) -> Result<File> {
        let input = read_source(&self.source)?;
        if identify(&input)? != self.identity {
            return Err(CHANGED.into());
        }
        Ok(input)
    }

    pub fn execute(&self, cx: &Context) -> Result<Outcome> {
        cx.check()?;
        let mut input = self.verified()?;
        let plan = if self.mode == Mode::Copy {
            None
        } else {
            (cx.report)(Stage::Probing);
            match clip::plan(self, cx)? {
                clip::Plan::Choose(choice) => return Ok(Outcome::Decide(choice)),
                clip::Plan::Write(export) => Some(export),
            }
        };
        cx.check()?;
        let folder = self.target_dir()?;
        let need = plan
            .as_ref()
            .map(|p| p.space_estimate(self))
            .unwrap_or(self.bytes());
        check_space(need, available(&folder))?;
        let mut temp = Builder::new()
            .prefix(".framedeck-")
            .suffix(".part")
            .tempfile_in(&folder)
            .map_err(write_error)?;
        (cx.report)(Stage::Writing(0));
        let name = if let Some(plan) = plan {
            plan.write(self, temp.path(), cx)?
        } else {
            let mut buf = vec![0u8; 1024 * 1024];
            let mut total = 0;
            let mut previous = 0;
            loop {
                cx.check()?;
                let n = input
                    .read(&mut buf)
                    .map_err(|_| "读取源文件失败，请检查源磁盘")?;
                if n == 0 {
                    break;
                }
                temp.write_all(&buf[..n]).map_err(write_error)?;
                total += n as u64;
                let pct = (total.saturating_mul(100) / self.bytes()).min(99) as i32;
                if pct > previous {
                    previous = pct;
                    (cx.report)(Stage::Writing(pct));
                }
            }
            (cx.report)(Stage::Checking);
            if total != self.bytes()
                || temp.as_file().metadata().map_err(write_error)?.len() != total
            {
                return Err("复制长度与原文件不符，请检查磁盘后重试".into());
            }
            self.source.file_name().ok_or("缺少源文件名")?.into()
        };
        temp.as_file().sync_all().map_err(write_error)?;
        self.verified()?;
        let stem = name.file_stem().unwrap_or_default().to_string_lossy();
        let ext = name
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        for n in 1..=9999 {
            cx.check()?;
            let target = if n == 1 {
                folder.join(&name)
            } else {
                folder.join(format!("{stem}-{n}{ext}"))
            };
            match temp.persist_noclobber(&target) {
                Ok(_) => return Ok(Outcome::Saved(target)),
                Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => temp = e.file,
                Err(e) => return Err(write_error(e.error)),
            }
        }
        Err("同名文件过多，请更换保存目录".into())
    }

    pub fn run(&self) -> Result<PathBuf> {
        let cx = Context {
            cancel: &AtomicBool::new(false),
            report: &|_| {},
        };
        match self.execute(&cx)? {
            Outcome::Saved(path) => Ok(path),
            Outcome::Decide(choice) => Err(choice.reason),
        }
    }
}

pub(crate) fn write_error(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::StorageFull
        || cfg!(windows) && matches!(e.raw_os_error(), Some(112 | 39))
    {
        NO_SPACE.into()
    } else {
        format!("目标目录不可写，请检查权限或更换目录 · {e}")
    }
}

fn check_space(need: u64, free: Option<u64>) -> Result<()> {
    if free.is_some_and(|n| n < need) {
        Err(NO_SPACE.into())
    } else {
        Ok(())
    }
}

#[cfg(windows)]
pub(crate) fn available(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<_> = folder
        .join("")
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut free = 0;
    // NUL-terminated folder and one valid output pointer, in bytes available to this user.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(target_os = "macos")]
pub(crate) fn available(folder: &Path) -> Option<u64> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let path = CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stats = MaybeUninit::<libc::statfs>::uninit();
    // Darwin statfs exposes 64-bit block counts even for very large volumes.
    // The path is NUL-terminated and the output is initialized on success.
    if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return None;
    }
    let stats = unsafe { stats.assume_init() };
    Some(stats.f_bavail.saturating_mul(u64::from(stats.f_bsize)))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn available(_: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_disk_is_reported_before_and_during_writes() {
        assert_eq!(check_space(1024, Some(1023)).unwrap_err(), NO_SPACE);
        assert_eq!(
            write_error(io::Error::from(io::ErrorKind::StorageFull)),
            NO_SPACE
        );
        #[cfg(windows)]
        assert_eq!(write_error(io::Error::from_raw_os_error(112)), NO_SPACE);
        #[cfg(target_os = "macos")]
        {
            let dir = tempfile::tempdir().unwrap();
            let free = available(dir.path()).unwrap();
            assert!(free > 0 && free < u64::MAX);
            assert_eq!(check_space(free + 1, Some(free)).unwrap_err(), NO_SPACE);
            assert!(available(&dir.path().join("missing")).is_none());
            assert_eq!(
                write_error(io::Error::from_raw_os_error(libc::ENOSPC)),
                NO_SPACE
            );
        }
        assert!(check_space(1024, Some(1024)).is_ok());
    }
}
