//! `wall-songs`: see [`ws_server::command::USAGE`].
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use tracing::{error, info};
use ws_engine::Renderer;
use ws_server::clip::Clip;
use ws_server::command::{Command, USAGE, parse};
use ws_server::config::{Config, default_root};
use ws_server::show::Show;
use ws_server::{Board, VERSION, engine, logs, web};

fn main() -> ExitCode {
    let arguments = match parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(e) => {
            eprintln!("{e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let root = arguments.root.unwrap_or_else(default_root);
    let done = match arguments.command {
        Command::Version => writeln!(std::io::stdout(), "{VERSION}").map_err(|e| e.to_string()),
        Command::Still { at, out } => still(&root, at, &out),
        Command::Clip(wanted) => clip(&root, &wanted),
        Command::Serve => serve(&root),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn still(root: &Path, at: f64, out: &Path) -> Result<(), String> {
    let config = Config::load(root)?;
    let show = Show::load(&config, root)?;
    let picture = Renderer::new(show.content(), config.width, config.height)
        .and_then(|mut renderer| renderer.still(&show.scene(at)))
        .map_err(|e| e.to_string())?;
    let file = std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    picture
        .write_png(std::io::BufWriter::new(file))
        .map_err(|e| format!("{}: {e}", out.display()))
}

fn clip(root: &Path, wanted: &Clip) -> Result<(), String> {
    let config = wanted.adapt(Config::load(root)?)?;
    wanted.write(Show::load(&config, root)?.content(), &config)
}

#[tokio::main(worker_threads = 2)]
async fn serve(root: &Path) -> Result<(), String> {
    let _logs = logs::start(root)?;
    info!(version = VERSION, root = %root.display(), "wall-songs starting");
    let done = run(root).await;
    match &done {
        Ok(()) => info!("wall-songs stopped"),
        Err(e) => error!(error = e, "wall-songs ends"),
    }
    done
}

async fn run(root: &Path) -> Result<(), String> {
    // A broken file is reported by the engine on the page; for that the page needs a port.
    let port = Config::load(root).unwrap_or_default().port;
    // The port comes first: a second wall-songs must end here, before it sends a second stream.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| format!("port {port} cannot be used, is wall-songs running already? {e}"))?;
    let board = Arc::new(Board::default());
    let running = engine::start(root.to_path_buf(), board.clone()).map_err(|e| e.to_string())?;
    info!(port, "the page is served");
    let stopped = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            error!(error = %e, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        served = async { axum::serve(listener, web::router(board)).await } => {
            served.map_err(|e| e.to_string())?;
        }
        () = stopped => {}
    }
    drop(running);
    Ok(())
}
