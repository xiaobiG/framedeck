//! Repeatable CLI for S0 diagnostics. Same implementation as the QML button.
use framedeck_core::clip::Job;
use std::{env, path::PathBuf, time::Instant};

fn main() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("missing video")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let folder = PathBuf::from(args.next().ok_or("missing destination")?)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    for value in args {
        let at = value
            .to_string_lossy()
            .parse::<f64>()
            .map_err(|e| e.to_string())?;
        let started = Instant::now();
        let job = Job::new(path.clone(), folder.clone(), at)?;
        let queued = started.elapsed();
        let output = job.run()?;
        println!(
            "t={at} queued={queued:?} elapsed={:?} {}",
            started.elapsed(),
            output.display()
        );
    }
    Ok(())
}
