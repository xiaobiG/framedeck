#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    extern "RustQt" {
        #[qobject]
        type Library = super::Service;

        #[qinvokable]
        fn initialize(self: Pin<&mut Self>, database: &QString, base: &QString);
        #[qinvokable]
        fn browse(self: Pin<&mut Self>, root: &QString);
        #[qinvokable]
        fn add(self: Pin<&mut Self>, files: &QStringList, revision: i32);
        #[qinvokable]
        fn save(
            self: Pin<&mut Self>,
            root: &QString,
            path: &QString,
            seconds: f64,
            paused: bool,
            mode: i32,
        );
        #[qinvokable]
        fn destination(self: Pin<&mut Self>, folder: &QString);
        #[qinvokable]
        fn track(self: Pin<&mut Self>, id: &QString, record: &QString);
        #[qinvokable]
        fn finish(self: Pin<&mut Self>);

        #[qsignal]
        fn restored(self: Pin<&mut Self>, root: QString, output: QString, missing_output: bool);
        #[qsignal]
        fn bookmark(self: Pin<&mut Self>, path: QString, seconds: f64, paused: bool, mode: i32);
        #[qsignal]
        fn batch(self: Pin<&mut Self>, files: QStringList);
        #[qsignal]
        fn scanned(self: Pin<&mut Self>, skipped: i32, unreadable: i32, error: QString);
        #[qsignal]
        fn imported(self: Pin<&mut Self>, files: QStringList, skipped: i32, revision: i32);
        #[qsignal]
        fn warning(self: Pin<&mut Self>, description: QString);
        #[qsignal]
        fn interrupted(self: Pin<&mut Self>, id: QString, record: QString);
    }
    impl cxx_qt::Threading for Library {}
}

use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use framedeck_core::{
    history::{Bookmark, History},
    library,
};
use std::{
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
    thread,
};

type Ui = CxxQtThread<ffi::Library>;

enum Action {
    Browse(usize, String),
    Save(String, Bookmark),
    Output(String),
    Track(String, String),
}

#[derive(Default)]
pub struct Service {
    generation: Arc<AtomicUsize>,
    db: Option<Sender<Action>>,
    writer: Option<thread::JoinHandle<()>>,
    imports: Option<Sender<(Vec<String>, i32)>>,
}

fn list(files: Vec<String>) -> QStringList {
    files
        .into_iter()
        .map(|s| QString::from(s.as_str()))
        .collect()
}

fn warn(ui: &Ui, message: &'static str) {
    let _ = ui.queue(move |object| object.warning(QString::from(message)));
}

fn launch_scan(ui: Ui, generation: Arc<AtomicUsize>, id: usize, root: String, mark: Bookmark) {
    // Check both in the scanner and at delivery. Already queued batches can be stale.
    let _ = ui.queue(move |object| {
        if object.rust().generation.load(Ordering::Relaxed) == id {
            object.bookmark(
                QString::from(mark.path.as_str()),
                mark.millis as f64 / 1000.0,
                mark.paused,
                mark.mode,
            );
        }
    });
    thread::spawn(move || {
        let stale = || generation.load(Ordering::Relaxed) != id || ui.is_destroyed();
        let result = library::scan(Path::new(&root), stale, |files| {
            // Bound queued work even if the UI is busy or a dialog is open.
            // Only this detached scanner waits, never Qt or the SQLite worker.
            let (ack, delivered) = mpsc::channel();
            let _ = ui.queue(move |object| {
                if object.rust().generation.load(Ordering::Relaxed) == id {
                    object.batch(list(files));
                }
                let _ = ack.send(());
            });
            let _ = delivered.recv();
        });
        if stale() {
            return;
        }
        let _ = ui.queue(move |object| {
            if object.rust().generation.load(Ordering::Relaxed) != id {
                return;
            }
            match result {
                Ok(report) => object.scanned(
                    report.skipped as i32,
                    report.unreadable as i32,
                    QString::default(),
                ),
                Err(_) => object.scanned(0, 0, QString::from("目录已移动或不可读，请重新选择")),
            }
        });
    });
}

fn worker(
    ui: Ui,
    database: PathBuf,
    base: Option<PathBuf>,
    generation: Arc<AtomicUsize>,
    actions: mpsc::Receiver<Action>,
) {
    let db = History::open_scoped(&database, base).ok();
    let settings = db.as_ref().and_then(|d| d.settings().ok());
    if settings.is_none() {
        warn(&ui, "无法读取本地记录，本次仍可浏览视频");
    }
    let mut settings = settings.unwrap_or_default();
    let missing_output = !settings.output.is_empty() && !Path::new(&settings.output).is_dir();
    if missing_output {
        settings.output.clear();
        warn(&ui, "上次的片段目录不可用，下次保存时请重新选择");
    }
    let _ = ui.queue(move |object| {
        object.restored(
            QString::from(settings.root.as_str()),
            QString::from(settings.output.as_str()),
            missing_output,
        )
    });
    if let Some(records) = db.as_ref().and_then(|db| db.unfinished().ok()) {
        for (id, record) in records {
            let _ = ui.queue(move |object| {
                object.interrupted(QString::from(id.as_str()), QString::from(record.as_str()))
            });
        }
    }
    for action in actions {
        let result = match action {
            Action::Browse(id, root) => {
                if generation.load(Ordering::Relaxed) != id {
                    continue;
                }
                let mark = db.as_ref().and_then(|db| db.select(&root).ok());
                if db.is_some() && mark.is_none() {
                    warn(&ui, "无法恢复此目录的进度，将从第一条开始");
                }
                launch_scan(
                    ui.clone(),
                    generation.clone(),
                    id,
                    root,
                    mark.unwrap_or_default(),
                );
                continue;
            }
            Action::Save(root, mark) => db.as_ref().map(|db| db.save(&root, &mark)),
            Action::Output(path) => db.as_ref().map(|db| db.output(&path)),
            Action::Track(id, record) => db.as_ref().map(|db| {
                let job = framedeck_core::task::Job::restore(&record);
                db.track(&id, job.as_ref())
            }),
        };
        if let Some(Err(_)) = result {
            warn(&ui, "本地记录写入失败，请检查磁盘权限或空间");
        }
    }
}

impl ffi::Library {
    fn initialize(mut self: Pin<&mut Self>, database: &QString, base: &QString) {
        if self.rust().db.is_some() {
            return;
        }
        let file = PathBuf::from(database.to_string());
        let base = (!base.is_empty()).then(|| PathBuf::from(base.to_string()));
        let ui = self.qt_thread();
        let importer = ui.clone();
        let (tx, rx) = mpsc::channel();
        let (files, imports) = mpsc::channel();
        let generation = self.rust().generation.clone();
        let mut state = self.as_mut().rust_mut();
        state.db = Some(tx);
        state.imports = Some(files);
        state.writer = Some(thread::spawn(move || {
            worker(ui, file, base, generation, rx)
        }));
        // Process additions in the order in which they were dropped.
        thread::spawn(move || {
            for (paths, revision) in imports {
                let (accepted, skipped) = library::temporary(paths);
                if importer
                    .queue(move |object| object.imported(list(accepted), skipped as i32, revision))
                    .is_err()
                {
                    break;
                }
            }
        });
    }

    fn dispatch(&self, action: Action) {
        if let Some(db) = &self.rust().db {
            let _ = db.send(action);
        }
    }

    fn browse(self: Pin<&mut Self>, root: &QString) {
        let id = self.rust().generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.dispatch(Action::Browse(id, root.to_string()));
    }

    fn add(self: Pin<&mut Self>, files: &QStringList, revision: i32) {
        if let Some(tx) = &self.rust().imports {
            let _ = tx.send((files.iter().map(|s| s.to_string()).collect(), revision));
        }
    }

    fn save(
        self: Pin<&mut Self>,
        root: &QString,
        path: &QString,
        seconds: f64,
        paused: bool,
        mode: i32,
    ) {
        if !seconds.is_finite() || seconds < 0.0 {
            return;
        }
        self.dispatch(Action::Save(
            root.to_string(),
            Bookmark {
                path: path.to_string(),
                millis: (seconds * 1000.0).round() as i64,
                paused,
                mode,
            },
        ));
    }

    fn destination(self: Pin<&mut Self>, folder: &QString) {
        self.dispatch(Action::Output(folder.to_string()));
    }

    fn track(self: Pin<&mut Self>, id: &QString, record: &QString) {
        self.dispatch(Action::Track(id.to_string(), record.to_string()));
    }

    fn finish(mut self: Pin<&mut Self>) {
        let mut state = self.as_mut().rust_mut();
        state.generation.fetch_add(1, Ordering::Relaxed);
        state.imports.take();
        state.db.take();
        // Called after the Qt event loop. Drain pending SQLite writes before exit.
        if let Some(handle) = state.writer.take() {
            let _ = handle.join();
        }
    }
}
