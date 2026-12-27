//! Cancellable media processes. Drain both pipes while keeping diagnostic data bounded.
use crate::task::{Context, Result, Stage};
use std::{
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicI64, Ordering},
        OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

static MEDIA_TOOLS: OnceLock<PathBuf> = OnceLock::new();

/// Set once by the desktop entry point, before the first media worker starts.
/// Only standalone Rust examples/tests without a configured directory use PATH.
pub fn use_media_tools(directory: PathBuf) {
    assert!(directory.is_absolute() && directory.parent().is_some());
    MEDIA_TOOLS.set(directory).expect("media tools already set");
}

fn media_command(name: &str) -> Command {
    #[cfg(target_os = "macos")]
    if let Some(tools) = MEDIA_TOOLS.get() {
        // The supervisor's stdin is a lifetime pipe. Even a forced GUI exit
        // closes the writer, so it can reap the process before it writes more.
        let mut cmd = Command::new(tools.parent().unwrap().join("FrameDeckWatch"));
        cmd.arg(name).stdin(Stdio::piped());
        return cmd;
    }
    let mut cmd = match MEDIA_TOOLS.get() {
        Some(root) => {
            let dir = if name == "FrameDeck" {
                root.parent().unwrap()
            } else {
                root
            };
            Command::new(dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        }
        None => Command::new(name),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null());
    cmd
}

pub fn tool(name: &str) -> Command {
    let mut cmd = media_command(name);
    cmd.args(["-v", "error"]);
    cmd
}

pub(crate) fn decoder() -> Option<Command> {
    // Never look up a second player on PATH.
    MEDIA_TOOLS.get()?.parent()?;
    let mut cmd = media_command("FrameDeck");
    cmd.arg("--decode-fragment");
    Some(cmd)
}

fn stop(child: &mut std::process::Child) {
    #[cfg(target_os = "macos")]
    if child.stdin.take().is_some() {
        // Give the supervisor time to kill and wait for its child.
        for _ in 0..100 {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn collect(mut input: impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut data = Vec::new();
    input.by_ref().take(limit as u64).read_to_end(&mut data)?;
    std::io::copy(&mut input, &mut std::io::sink())?;
    Ok(data)
}

// Close the last handle with the parent even on a forced exit. If the environment
// already confines us to a non-nestable job, direct cancellation still works.
#[cfg(windows)]
fn child_lifetime(child: &std::process::Child) -> Option<std::os::windows::io::OwnedHandle> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::*;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // The two borrowed handles and limits buffer remain valid through both calls.
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return None;
        }
        let job = OwnedHandle::from_raw_handle(raw);
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            std::ptr::from_ref(&limits).cast(),
            std::mem::size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return None;
        }
        Some(job)
    }
}

pub fn run(cmd: &mut Command, hint: &str, length: Option<i64>, cx: &Context) -> Result<Vec<u8>> {
    cx.check()?;
    let mut child = cmd
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "无法启动 {}，请检查 FrameDeck 是否完整 · {e}",
                Path::new(cmd.get_program())
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            )
        })?;
    #[cfg(windows)]
    let _lifetime = child_lifetime(&child);
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let elapsed = AtomicI64::new(0);
    thread::scope(|scope| {
        let read = scope.spawn(|| {
            if length.is_none() {
                return collect(out, 16 * 1024 * 1024);
            }
            for line in BufReader::new(out).lines() {
                if let Some(t) = line?
                    .strip_prefix("out_time_us=")
                    .and_then(|n| n.parse().ok())
                {
                    elapsed.store(t, Ordering::Relaxed);
                }
            }
            Ok(Vec::new())
        });
        let errors = scope.spawn(|| collect(err, 8192));
        let mut last_progress = Instant::now();
        let mut previous_time = 0;
        let mut last = 0;
        let status = loop {
            let polled = child.try_wait();
            if let Ok(Some(status)) = polled {
                break status;
            }
            let time = elapsed.load(Ordering::Relaxed);
            if time > previous_time {
                previous_time = time;
                last_progress = Instant::now();
            }
            if cx.cancelled()
                || polled.is_err()
                || last_progress.elapsed() > Duration::from_secs(300)
            {
                stop(&mut child);
                cx.check()?;
                return Err("媒体处理超时或子进程失去响应，请检查磁盘或文件后重试".into());
            }
            if let Some(total) = length {
                let pct = (time.saturating_mul(100) / total.max(1)).clamp(0, 99) as i32;
                if pct > last {
                    (cx.report)(Stage::Writing(pct));
                    last = pct;
                }
            }
            thread::sleep(Duration::from_millis(20));
        };
        let stderr = errors.join().ok().and_then(|v| v.ok()).unwrap_or_default();
        let data = read
            .join()
            .ok()
            .and_then(|v| v.ok())
            .ok_or("读取媒体处理结果失败")?;
        cx.check()?;
        let reason = String::from_utf8_lossy(&stderr);
        let diagnostic = reason.to_ascii_lowercase();
        if status.success()
            && (diagnostic.contains("non-monoton")
                || diagnostic.contains("out of order")
                || diagnostic.contains("invalid dts")
                || diagnostic.contains("changing to"))
        {
            return Err("封装时出现解码时间戳修正".into());
        }
        if !status.success() {
            let label = if diagnostic.starts_with("framedeck: missing tool") {
                "无法启动媒体工具，请检查 FrameDeck 是否完整"
            } else if reason.contains("No space left") || reason.contains("Disk full") {
                crate::task::NO_SPACE
            } else if diagnostic.contains("permission denied")
                || diagnostic.contains("access is denied")
                || diagnostic.contains("i/o error")
            {
                "读写失败，请检查访问权限和磁盘"
            } else {
                hint
            };
            return Err(format!(
                "{label} · {}",
                reason.lines().next().unwrap_or("媒体处理失败")
            ));
        }
        if data.len() >= 16 * 1024 * 1024 {
            return Err("探测结果过大，无法确认安全切点".into());
        }
        Ok(data)
    })
}

pub fn probe<T: serde::de::DeserializeOwned>(
    path: &Path,
    args: &[&str],
    cx: &Context,
) -> Result<T> {
    let bytes = run(
        tool("ffprobe").args(["-of", "json"]).args(args).arg(path),
        "无法读取视频，请检查文件和访问权限",
        None,
        cx,
    )?;
    serde_json::from_slice(&bytes).map_err(|_| "视频缺少可用的时间信息".into())
}
