//! One log file a day in `<root>/logs`, kept for a month.

use std::io::Write;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;

const KEPT_DAYS: usize = 30;

/// Writing happens on a thread of its own, so a slow disk does not hold up a picture. What is
/// still waiting is written when the guard is dropped.
pub fn start(root: &Path) -> Result<WorkerGuard, String> {
    let directory = root.join("logs");
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", directory.display());
    std::fs::create_dir_all(&directory).map_err(|e| failed(&e))?;
    let files = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("wall-songs")
        .filename_suffix("log")
        .max_log_files(KEPT_DAYS)
        .build(&directory)
        .map_err(|e| failed(&e))?;
    let (writer, guard) = tracing_appender::non_blocking(files);
    // wgpu tells a lot about itself at `info`.
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"));
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(filter)
        .with_writer(writer)
        .init();
    log_panics(directory.join("panic.log"));
    Ok(guard)
}

/// In a release build a panic ends the process at once and the log thread with it, so its text
/// goes straight to a file.
fn log_panics(path: std::path::PathBuf) {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let line = format!(
            "{:?} v{} {panic}\n",
            std::time::SystemTime::now(),
            crate::VERSION
        );
        let written = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        if let Err(e) = written {
            eprintln!("{}: {e}", path.display());
        }
        usual(panic);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_leaves_its_text_and_the_version_in_a_file() {
        let path = std::env::temp_dir().join(format!("ws-panic-{}.log", std::process::id()));
        log_panics(path.clone());
        let ended = std::thread::spawn(|| panic!("only a test")).join();
        assert!(ended.is_err());
        let told = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(
            told.contains("only a test") && told.contains(crate::VERSION),
            "{told}"
        );
    }
}
