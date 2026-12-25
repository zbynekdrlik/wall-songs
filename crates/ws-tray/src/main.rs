//! `wall-songs-tray.exe`: the icon next to the clock. Its Exit ends only the icon; the service
//! draws on.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use tracing::{error, info, warn};
    use ws_api::Status;
    use ws_tray::address::{local, port_of, shared};
    use ws_tray::view::{SIZE, colour, view};
    use wstack_tray::{Picture, Shown, Tray, ask, copy, open, own_address};

    let folder = |name| std::env::var_os(name).map_or_else(PathBuf::new, PathBuf::from);
    let logs = folder("LOCALAPPDATA").join("wall-songs").join("logs");
    let files = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("tray")
        .filename_suffix("log")
        .max_log_files(30)
        .build(&logs);
    // Without a log the icon is still useful.
    if let Ok(files) = files {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(files))
            .init();
    }
    info!(version = env!("CARGO_PKG_VERSION"), "tray starting");

    let config = folder("ProgramData").join("wall-songs").join("config.toml");
    // Read each time, because it can change.
    let port = move || port_of(&std::fs::read_to_string(&config).unwrap_or_default());
    let shown = |status: Option<&Status>| {
        let view = view(status);
        Shown {
            picture: Picture::draw(SIZE, |x, y| colour(&view, x, y)),
            line: view.line,
        }
    };
    let (asked, opened, copied) = (port.clone(), port.clone(), port);
    let mut told = None;
    let look = move || {
        let status = ask::<Status>(&format!("{}api/status", local(asked())));
        let problem = status.as_ref().err().map(ToString::to_string);
        if problem != told {
            if let Some(error) = &problem {
                warn!(error, "no state from the service");
            }
            told = problem;
        }
        shown(status.ok().as_ref())
    };
    let ended = Tray::new("wall-songs-tray", shown(None))
        .line("Otvoriť wall-songs", move || open(&local(opened())))
        .line("Kopírovať URL", move || {
            copy(&shared(own_address(), copied()));
        })
        .gap()
        .end("Koniec (iba ikona)")
        .run(look);
    match ended {
        Ok(why) => {
            info!(?why, "the tray ends, the service goes on");
            ExitCode::SUCCESS
        }
        Err(error) => {
            error!(%error, "the tray ends");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("wall-songs-tray runs only on Windows");
    std::process::ExitCode::FAILURE
}
