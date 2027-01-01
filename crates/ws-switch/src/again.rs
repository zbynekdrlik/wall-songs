//! Has the service started again when it is gone (zbynekdrlik/wall-songs#136). Its task in Windows
//! looks only once a minute whether it runs. Elsewhere systemd starts it after a second.

/// The task of the installer (`installer/app.ps1`).
#[cfg(windows)]
const TASK: &str = r"\wall-songs\wall-songs engine";

/// Nothing happens when it runs already, or when the installer has turned its task off. Nobody
/// waits for it here.
#[cfg(windows)]
pub fn start() {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use tracing::{info, warn};

    const NO_WINDOW: u32 = 0x0800_0000;
    let run = || {
        let mut command = Command::new("schtasks.exe");
        command
            .args(["/run", "/tn", TASK])
            .creation_flags(NO_WINDOW);
        match command.output() {
            Ok(done) if done.status.success() => info!("Windows is asked to start the service"),
            Ok(done) => {
                let why = String::from_utf8_lossy(&done.stderr);
                warn!(why = why.trim(), "Windows does not start the service");
            }
            Err(e) => warn!(error = %e, "Windows cannot be asked to start the service"),
        }
    };
    if let Err(e) = std::thread::Builder::new().name("again".into()).spawn(run) {
        warn!(error = %e, "nobody starts the service");
    }
}

#[cfg(not(windows))]
pub fn start() {}
