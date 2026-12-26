mod library;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
    }
    extern "Rust" {
        fn use_media_tools(directory: &QString);
        fn hdr_frame(path: &QString, time: f64) -> Result<QByteArray>;
    }
    extern "RustQt" {
        #[qobject]
        #[qproperty(i32, pending)]
        #[qproperty(i32, decisions)]
        #[qproperty(i32, progress)]
        #[qproperty(QString, message)]
        #[qproperty(QString, result)]
        type ClipQueue = super::Queue;

        #[qinvokable]
        fn capture(
            self: Pin<&mut Self>,
            path: &QString,
            root: &QString,
            time: f64,
            copy: bool,
        ) -> bool;
        #[qinvokable]
        fn capture_range(
            self: Pin<&mut Self>,
            path: &QString,
            root: &QString,
            start: f64,
            end: f64,
        ) -> bool;
        #[qinvokable]
        fn configure_export(
            self: Pin<&mut Self>,
            compatible_sdr: bool,
            hardware: bool,
            smart: bool,
            output: i32,
            track: i32,
        );
        #[qinvokable]
        fn configure_recovery(self: Pin<&mut Self>, video: i32, automatic: bool, rescue: bool);
        #[qinvokable]
        fn discard(self: Pin<&mut Self>);
        #[qinvokable]
        fn submit(self: Pin<&mut Self>, folder: &QString) -> bool;
        #[qinvokable]
        fn choose(self: Pin<&mut Self>, id: i32, encode: bool);
        #[qinvokable]
        fn retry(self: Pin<&mut Self>, id: i32, folder: &QString);
        #[qinvokable]
        fn cancel(self: Pin<&mut Self>, id: i32);
        #[qinvokable]
        fn cancel_all(self: Pin<&mut Self>);
        #[qinvokable]
        fn clear_finished(self: Pin<&mut Self>);
        #[qinvokable]
        fn recover(self: Pin<&mut Self>, key: &QString, record: &QString);

        #[qsignal]
        fn updated(self: Pin<&mut Self>, row: QString);
        #[qsignal]
        fn removed(self: Pin<&mut Self>, id: i32);
        #[qsignal]
        fn journal(self: Pin<&mut Self>, key: QString, record: QString);
    }
    impl cxx_qt::Threading for ClipQueue {}
}

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use framedeck_core::task::{
    Choice, Context, Job, Mode, Outcome, Output, Range, Stage, CANCELLED, SECOND,
};
use serde_json::json;

fn use_media_tools(directory: &QString) {
    framedeck_core::use_media_tools(directory.to_string().into());
}

fn hdr_frame(path: &QString, time: f64) -> Result<cxx_qt_lib::QByteArray, String> {
    let bytes = framedeck_core::clip::hdr_frame(path.to_string().into(), time)?;
    Ok(cxx_qt_lib::QByteArray::from(bytes.as_slice()))
}
use std::{
    collections::{BTreeMap, VecDeque},
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Queued,
    Probing,
    Writing,
    Checking,
    Cancelling,
    Decide,
    Failed,
    Done,
    Cancelled,
    Interrupted,
}
impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Queued => "等待中",
            Self::Probing => "探测切点",
            Self::Writing => "写入中",
            Self::Checking => "校验中",
            Self::Cancelling => "正在取消",
            Self::Decide => "待选择",
            Self::Failed => "失败",
            Self::Done => "已完成",
            Self::Cancelled => "已取消",
            Self::Interrupted => "上次中断",
        }
    }
    fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

struct Task {
    key: String,
    job: Job,
    status: Status,
    pct: i32,
    method: String,
    notice: String,
    choice: Option<Choice>,
    ranges: Option<(Range, Range)>,
    error: String,
    output: String,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn time(us: i64) -> String {
    framedeck_core::clip::stamp(us).replace('-', ":")
}
fn interval(range: Range) -> String {
    format!(
        "{} – {}   ·   {:.3} 秒",
        time(range.start),
        time(range.end),
        range.length() as f64 / SECOND as f64
    )
}

impl Task {
    fn new(key: String, job: Job) -> Self {
        Self {
            key,
            job,
            status: Status::Queued,
            pct: 0,
            method: String::new(),
            notice: String::new(),
            choice: None,
            ranges: None,
            error: String::new(),
            output: String::new(),
        }
    }
    fn row(&self, id: i32) -> QString {
        let job = &self.job;
        let choice = self.choice.as_ref();
        let actual = self
            .ranges
            .map(|v| v.1)
            .or_else(|| choice.and_then(|c| c.aligned));
        let request = self
            .ranges
            .map(|v| v.0)
            .or_else(|| choice.map(|c| c.request))
            .or(match job.mode {
                Mode::Precise(r) => Some(r),
                _ => None,
            });
        let decision = self.status == Status::Decide;
        let operation = match job.mode {
            Mode::Precise(_) if job.compatible_sdr => "精剪 · 兼容 SDR",
            Mode::Precise(_) => "精剪",
            Mode::Copy => "复制原文件",
            Mode::Quick => "快速片段",
            Mode::Short => "短片重编码",
            Mode::Extended => "原编码快剪",
        };
        let operation = if job.mode == Mode::Copy {
            operation.to_owned()
        } else {
            format!(
                "{operation} · {}",
                std::path::Path::new(&self.output)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or(job.output.extension())
                    .to_ascii_uppercase()
            )
        };
        let (description, detail) = self.error.split_once(" · ").unwrap_or((&self.error, ""));
        let row = json!({
            "taskId":id,"name":job.source.file_name().unwrap_or_default().to_string_lossy(),
            "source":job.source,"folder":job.folder,"output":self.output,
            "operation":operation,"method":self.method,"notice":self.notice,"status":self.status.label(),"pct":self.pct,
            "size":format!("{:.1} MB",job.bytes() as f64/1048576.0),
            "copying":job.mode==Mode::Copy,
            "request":request.map(interval).unwrap_or_default(),
            "actual":actual.map(interval).unwrap_or_default(),
            "longSeconds":actual.map(|r|format!("{:.2}",r.length() as f64/SECOND as f64)).unwrap_or_default(),
            "shortSeconds":request.map(|r|format!("{:.2}",r.length() as f64/SECOND as f64)).unwrap_or_default(),
            "problem":if decision {choice.map_or("",|c|c.reason.as_str())} else {description},
            "detail":detail,"canEncode":decision && choice.is_some_and(|c|c.can_encode),
            "canExtend":decision && actual.is_some(),
            "decision":decision,"done":self.status==Status::Done,"failed":self.status==Status::Failed,
            "retryable":matches!(self.status,Status::Failed|Status::Cancelled|Status::Interrupted),
            "cancelable":!self.status.finished() && self.status!=Status::Cancelling,
            "interrupted":self.status==Status::Interrupted,
            "working":matches!(self.status, Status::Writing|Status::Checking|Status::Probing|Status::Cancelling)
        });
        qs(&row.to_string())
    }
}

#[derive(Default)]
pub struct Queue {
    pending: i32,
    decisions: i32,
    progress: i32,
    message: QString,
    result: QString,
    frozen: Option<Job>,
    last_id: i32,
    tasks: BTreeMap<i32, Task>,
    waiting: VecDeque<i32>,
    running: Option<(i32, Arc<AtomicBool>)>,
}

impl ffi::ClipQueue {
    fn capture(
        self: Pin<&mut Self>,
        path: &QString,
        root: &QString,
        time: f64,
        copy: bool,
    ) -> bool {
        let base = root.to_string();
        self.freeze(Job::capture(
            path.to_string().into(),
            (!base.is_empty()).then(|| base.into()),
            time,
            copy,
        ))
    }
    fn capture_range(
        self: Pin<&mut Self>,
        path: &QString,
        root: &QString,
        start: f64,
        end: f64,
    ) -> bool {
        let base = root.to_string();
        self.freeze(Job::capture_range(
            path.to_string().into(),
            (!base.is_empty()).then(|| base.into()),
            start,
            end,
        ))
    }
    fn configure_export(
        mut self: Pin<&mut Self>,
        compatible_sdr: bool,
        hardware: bool,
        smart: bool,
        output: i32,
        track: i32,
    ) {
        if let Some(job) = self.as_mut().rust_mut().frozen.as_mut() {
            job.compatible_sdr = compatible_sdr;
            job.hardware = hardware;
            job.smart = smart;
            job.output = match output {
                1 => Output::Mkv,
                2 => Output::Webm,
                _ => Output::Mp4,
            };
            job.track = (track >= -1).then_some(track);
        }
    }
    fn configure_recovery(mut self: Pin<&mut Self>, video: i32, automatic: bool, rescue: bool) {
        if let Some(job) = self.as_mut().rust_mut().frozen.as_mut() {
            job.video = (video >= 0).then_some(video);
            job.automatic = automatic;
            job.rescue = rescue;
        }
    }
    fn freeze(mut self: Pin<&mut Self>, result: Result<Job, String>) -> bool {
        self.as_mut().discard();
        match result {
            Ok(job) => {
                self.rust_mut().frozen = Some(job);
                true
            }
            Err(e) => {
                self.set_message(qs(&e));
                false
            }
        }
    }
    fn discard(self: Pin<&mut Self>) {
        self.rust_mut().frozen = None;
    }

    fn submit(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        let Some(mut job) = self.as_mut().rust_mut().frozen.take() else {
            return false;
        };
        if let Err(e) = job.destination(folder.to_string().into()) {
            self.set_message(qs(&e));
            return false;
        }
        let id = self.rust().last_id + 1;
        let key = format!(
            "{}-{}-{id}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        self.as_mut().rust_mut().last_id = id;
        self.as_mut()
            .rust_mut()
            .tasks
            .insert(id, Task::new(key, job));
        self.enqueue(id);
        true
    }

    fn recover(mut self: Pin<&mut Self>, key: &QString, record: &QString) {
        let Some(job) = Job::restore(&record.to_string()) else {
            return;
        };
        let id = self.rust().last_id + 1;
        let mut task = Task::new(key.to_string(), job);
        task.status = Status::Interrupted;
        task.error = "请先核对目标目录是否已有成品，确认后手动重试".into();
        self.as_mut().rust_mut().last_id = id;
        self.as_mut().rust_mut().tasks.insert(id, task);
        self.as_mut().publish(id);
        self.set_message(qs("上次有未完成的任务，请在任务列表中核对"));
    }

    fn publish(mut self: Pin<&mut Self>, id: i32) {
        let row = self.rust().tasks[&id].row(id);
        let q = self.rust();
        let choices = q
            .tasks
            .values()
            .filter(|t| t.status == Status::Decide)
            .count() as i32;
        let pending = choices + q.waiting.len() as i32 + i32::from(q.running.is_some());
        let pct = q
            .running
            .as_ref()
            .map_or(0, |(active, _)| q.tasks[active].pct);
        self.as_mut().updated(row);
        self.as_mut().set_progress(pct);
        self.as_mut().set_decisions(choices);
        self.set_pending(pending);
    }

    fn persist(self: Pin<&mut Self>, id: i32) {
        let task = &self.rust().tasks[&id];
        if task.job.root.is_none() {
            return;
        }
        let key = qs(&task.key);
        let record = if task.status.finished() {
            String::new()
        } else {
            task.job.record().unwrap_or_default()
        };
        self.journal(key, qs(&record));
    }

    fn enqueue(mut self: Pin<&mut Self>, id: i32) {
        {
            let mut q = self.as_mut().rust_mut();
            let task = q.tasks.get_mut(&id).unwrap();
            task.status = Status::Queued;
            task.pct = 0;
            task.method.clear();
            task.notice.clear();
            task.error.clear();
            task.ranges = None;
            task.choice = None;
            q.waiting.push_back(id);
        }
        self.as_mut().persist(id);
        self.as_mut().publish(id);
        let count = *self.pending();
        self.as_mut()
            .set_message(qs(&format!("已加入队列  ·  {count} 项")));
        self.start_next();
    }

    fn choose(mut self: Pin<&mut Self>, id: i32, short: bool) {
        {
            let mut q = self.as_mut().rust_mut();
            let Some(task) = q.tasks.get_mut(&id) else {
                return;
            };
            let Some(c) = &task.choice else { return };
            if task.status != Status::Decide
                || (short && !c.can_encode)
                || (!short && c.aligned.is_none())
            {
                return;
            }
            task.job.mode = if short { Mode::Short } else { Mode::Extended };
        }
        self.enqueue(id);
    }

    fn retry(mut self: Pin<&mut Self>, id: i32, folder: &QString) {
        {
            let mut q = self.as_mut().rust_mut();
            let Some(task) = q.tasks.get_mut(&id) else {
                return;
            };
            if !matches!(
                task.status,
                Status::Interrupted | Status::Cancelled | Status::Failed
            ) {
                return;
            }
            let path = folder.to_string();
            if !path.is_empty() && task.job.destination(path.into()).is_err() {
                return;
            }
        }
        self.enqueue(id);
    }

    fn cancel(mut self: Pin<&mut Self>, id: i32) {
        {
            let mut q = self.as_mut().rust_mut();
            let running = q.running.as_ref().is_some_and(|(i, cancel)| {
                if *i == id {
                    cancel.store(true, Ordering::Release);
                    true
                } else {
                    false
                }
            });
            q.waiting.retain(|i| *i != id);
            let Some(task) = q.tasks.get_mut(&id) else {
                return;
            };
            if task.status.finished() {
                return;
            }
            task.status = if running {
                Status::Cancelling
            } else {
                Status::Cancelled
            };
            task.choice = None;
            task.error.clear();
        }
        self.as_mut().persist(id);
        self.publish(id);
    }

    fn cancel_all(mut self: Pin<&mut Self>) {
        let ids: Vec<_> = self
            .rust()
            .tasks
            .iter()
            .filter(|(_, t)| !t.status.finished() && t.status != Status::Interrupted)
            .map(|(&i, _)| i)
            .collect();
        for id in ids {
            self.as_mut().cancel(id);
        }
    }

    fn clear_finished(mut self: Pin<&mut Self>) {
        let ids: Vec<_> = self
            .rust()
            .tasks
            .iter()
            .filter(|(_, t)| t.status.finished())
            .map(|(&i, _)| i)
            .collect();
        for id in ids {
            self.as_mut().rust_mut().tasks.remove(&id);
            self.as_mut().removed(id);
        }
    }

    fn stage(mut self: Pin<&mut Self>, id: i32, stage: Stage) {
        {
            let mut q = self.as_mut().rust_mut();
            let Some(task) = q.tasks.get_mut(&id) else {
                return;
            };
            if task.status == Status::Cancelling {
                return;
            }
            match stage {
                Stage::Method(method) => task.method = method,
                Stage::Notice(s) => task.notice = s,
                Stage::Probing => task.status = Status::Probing,
                Stage::Range(request, actual) => task.ranges = Some((request, actual)),
                Stage::Writing(p) => {
                    task.status = Status::Writing;
                    task.pct = p;
                }
                Stage::Checking => task.status = Status::Checking,
            }
        }
        self.publish(id);
    }

    fn complete(mut self: Pin<&mut Self>, id: i32, result: Result<Outcome, String>) {
        let mut saved = None;
        let message;
        {
            let mut q = self.as_mut().rust_mut();
            let cancelled = q
                .running
                .take()
                .is_some_and(|(_, flag)| flag.load(Ordering::Acquire));
            let t = q.tasks.get_mut(&id).unwrap();
            match result {
                Ok(Outcome::Saved(path)) => {
                    t.status = Status::Done;
                    t.pct = 100;
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    message = if t.notice.is_empty() {
                        format!("已保存  {name}")
                    } else {
                        format!("已保存 · {}  {name}", t.notice)
                    };
                    t.output = path.to_string_lossy().replace('\\', "/");
                    saved = Some(qs(&t.output));
                }
                _ if cancelled => {
                    t.status = Status::Cancelled;
                    message = CANCELLED.into();
                }
                Ok(Outcome::Decide(c)) => {
                    t.status = Status::Decide;
                    message = c.reason.clone();
                    t.choice = Some(c);
                }
                Err(error) => {
                    t.status = Status::Failed;
                    message = error.split(" · ").next().unwrap_or("任务失败").into();
                    t.error = error;
                }
            }
        }
        if let Some(file) = saved {
            self.as_mut().set_result(file);
        }
        self.as_mut().set_message(qs(&message));
        self.as_mut().persist(id);
        self.as_mut().publish(id);
        self.start_next();
    }

    fn start_next(mut self: Pin<&mut Self>) {
        if self.rust().running.is_some() {
            return;
        }
        let Some(id) = self.as_mut().rust_mut().waiting.pop_front() else {
            return;
        };
        let job = self.rust().tasks[&id].job.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.as_mut().rust_mut().running = Some((id, cancel.clone()));
        let ui = self.qt_thread();
        thread::spawn(move || {
            let report = |stage| {
                let _ = ui.queue(move |q| q.stage(id, stage));
            };
            let outcome = job.execute(&Context {
                cancel: &cancel,
                report: &report,
            });
            let _ = ui.queue(move |q| q.complete(id, outcome));
        });
    }
}
