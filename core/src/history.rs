//! One worker owns this connection. Temporary entries never cross the persistence boundary.
use crate::task::Job;
use rusqlite::{params, Connection, OptionalExtension, Result};
use std::{
    path::{Component, Path, PathBuf},
    time::Duration,
};

#[derive(Debug, Default, PartialEq)]
pub struct Bookmark {
    pub path: String,
    pub millis: i64,
    pub paused: bool,
    pub mode: i32,
}

#[derive(Debug, Default, PartialEq)]
pub struct Settings {
    pub root: String,
    pub output: String,
}

pub struct History(Connection, Option<PathBuf>);

impl History {
    pub fn open(file: &Path) -> Result<Self> {
        Self::open_scoped(file, None)
    }

    pub fn open_scoped(file: &Path, base: Option<PathBuf>) -> Result<Self> {
        let db = Connection::open(file)?;
        db.busy_timeout(Duration::from_secs(2))?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                root TEXT NOT NULL DEFAULT '',
                output TEXT NOT NULL DEFAULT ''
            );
            INSERT OR IGNORE INTO settings(id) VALUES (1);
            CREATE TABLE IF NOT EXISTS unfinished (
                id TEXT PRIMARY KEY,
                job TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                root TEXT PRIMARY KEY,
                path TEXT NOT NULL,
                millis INTEGER NOT NULL CHECK (millis >= 0),
                paused INTEGER NOT NULL,
                mode INTEGER NOT NULL CHECK (mode BETWEEN 0 AND 2)
            );",
        )?;
        Ok(Self(db, base))
    }

    // Store locations inside the portable directory relative to the executable.
    // External paths (including old absolute records) never change drive implicitly.
    fn store_path(&self, path: &str) -> String {
        if let Some(base) = &self.1 {
            if let Ok(tail) = Path::new(path).strip_prefix(base) {
                if safe_tail(tail) {
                    return format!("@app/{}", tail.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        path.to_owned()
    }

    fn load_path(&self, path: String) -> String {
        let Some(tail) = path.strip_prefix("@app/") else {
            return path;
        };
        let Some(base) = &self.1 else {
            return String::new();
        };
        if !safe_tail(Path::new(tail)) {
            return String::new();
        }
        let full = if tail.is_empty() {
            base.clone()
        } else {
            base.join(tail)
        };
        full.to_string_lossy().replace('\\', "/")
    }

    pub fn track(&self, id: &str, job: Option<&crate::task::Job>) -> Result<()> {
        if let Some(job) = job.filter(|j| j.root.is_some()) {
            let mut local = job.clone();
            map_locations(&mut local, |path| self.store_path(&path));
            let record = local.record().expect("directory task");
            self.0.execute(
                "INSERT OR REPLACE INTO unfinished (id,job) VALUES (?1,?2)",
                [id, &record],
            )?;
        } else {
            self.0.execute("DELETE FROM unfinished WHERE id=?1", [id])?;
        }
        Ok(())
    }

    pub fn unfinished(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .0
            .prepare("SELECT id,job FROM unfinished ORDER BY rowid")?;
        let rows = stmt.query_map([], |r| {
            let mut record: String = r.get(1)?;
            if let Ok(mut job) = serde_json::from_str::<Job>(&record) {
                map_locations(&mut job, |path| self.load_path(path));
                record = job.record().unwrap_or_default();
            }
            Ok((r.get(0)?, record))
        })?;
        rows.collect()
    }

    pub fn settings(&self) -> Result<Settings> {
        self.0
            .query_row("SELECT root,output FROM settings WHERE id=1", [], |r| {
                Ok(Settings {
                    root: self.load_path(r.get(0)?),
                    output: self.load_path(r.get(1)?),
                })
            })
    }

    pub fn output(&self, path: &str) -> Result<()> {
        self.0.execute(
            "UPDATE settings SET output=?1 WHERE id=1",
            [self.store_path(path)],
        )?;
        Ok(())
    }

    pub fn select(&self, root: &str) -> Result<Bookmark> {
        let root = self.store_path(root);
        self.0
            .execute("UPDATE settings SET root=?1 WHERE id=1", [&root])?;
        Ok(self
            .0
            .query_row(
                "SELECT path,millis,paused,mode FROM bookmarks WHERE root=?1",
                [root],
                |r| {
                    Ok(Bookmark {
                        path: self.load_path(r.get(0)?),
                        millis: r.get(1)?,
                        paused: r.get(2)?,
                        mode: r.get(3)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn save(&self, root: &str, mark: &Bookmark) -> Result<()> {
        let base = Path::new(root);
        if !base.is_absolute() || !Path::new(&mark.path).starts_with(base) {
            return Err(rusqlite::Error::InvalidPath(mark.path.clone().into()));
        }
        self.0.execute(
            "INSERT INTO bookmarks (root,path,millis,paused,mode) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(root) DO UPDATE SET path=excluded.path,millis=excluded.millis,
             paused=excluded.paused,mode=excluded.mode",
            params![
                self.store_path(root),
                self.store_path(&mark.path),
                mark.millis,
                mark.paused,
                mark.mode
            ],
        )?;
        Ok(())
    }
}

fn safe_tail(tail: &Path) -> bool {
    tail.components().all(|c| matches!(c, Component::Normal(_)))
}

fn map_locations(job: &mut Job, map: impl Fn(String) -> String) {
    for path in [&mut job.source, &mut job.folder]
        .into_iter()
        .chain(&mut job.root)
    {
        *path = map(path.to_string_lossy().into_owned()).into();
    }
}
