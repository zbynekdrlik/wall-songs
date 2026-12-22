//! `wall-songs-tray.exe`: the icon next to the clock. Its Exit ends only the icon; the service
//! draws on.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod shell;

#[cfg(windows)]
fn main() {
    shell::run();
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("wall-songs-tray runs only on Windows");
    std::process::ExitCode::FAILURE
}
