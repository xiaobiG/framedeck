//! Measure the same precise export with the application's own media tools.
use framedeck_core::task::{Context, Job, Outcome, Stage};
use std::{cell::RefCell, env, path::PathBuf, sync::atomic::AtomicBool, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() < 6 {
        return Err("usage: compare TOOLS SOURCE DIRECTORY A B software|hardware|smart ...".into());
    }
    framedeck_core::use_media_tools(PathBuf::from(&args[0]).canonicalize()?);
    let source = PathBuf::from(&args[1]).canonicalize()?;
    let folder = PathBuf::from(&args[2]).canonicalize()?;
    let a = args[3].to_string_lossy().parse()?;
    let b = args[4].to_string_lossy().parse()?;
    for mode in &args[5..] {
        let mode = mode.to_str().ok_or("invalid mode")?;
        if !matches!(mode, "software" | "hardware" | "smart") {
            return Err("unknown mode".into());
        }
        let methods = RefCell::new(Vec::new());
        let start = Instant::now();
        let mut job = Job::capture_range(source.clone(), None, a, b)?;
        job.destination(folder.clone())?;
        job.smart = mode == "smart";
        job.hardware = mode != "software";
        let result = job.execute(&Context {
            cancel: &AtomicBool::new(false),
            report: &|stage| {
                if let Stage::Method(text) = stage {
                    methods.borrow_mut().push(text);
                }
            },
        })?;
        let elapsed = start.elapsed();
        let Outcome::Saved(file) = result else {
            return Err("unexpected confirmation".into());
        };
        println!(
            "{}",
            serde_json::json!({
                "mode": mode, "methods": methods.into_inner(), "seconds": elapsed.as_secs_f64(),
                "file": file.file_name().unwrap().to_string_lossy(), "bytes": file.metadata()?.len()
            })
        );
    }
    Ok(())
}
