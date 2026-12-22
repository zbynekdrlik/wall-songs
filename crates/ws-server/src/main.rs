//! `wall-songs`: see [`ws_server::command::USAGE`].
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime};
use tracing::{error, info};
use ws_engine::Renderer;
use ws_midi::{Inputs, System};
use ws_server::clip::Clip;
use ws_server::command::{Command, USAGE, parse};
use ws_server::config::Config;
use ws_server::cues::Cues;
use ws_server::hearing::{Hearing, Source as Sound};
use ws_server::library::Library;
use ws_server::notes::Source;
use ws_server::recording::Recording;
use ws_server::run::Run;
use ws_server::{Board, VERSION, ears, engine, notes, resume, web};
use ws_sound::Recorded;
use ws_wire::default_root;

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
        Command::Version => print(VERSION),
        Command::Ports => System.names().and_then(|names| print(&names.join("\n"))),
        Command::Still {
            at,
            out,
            notes,
            sound,
        } => Run::read(notes.as_deref(), sound.as_deref())
            .and_then(|run| still(&root, run, at, &out)),
        Command::Clip(wanted) => clip(&root, &wanted),
        Command::Serve => serve(&root, None),
        Command::Replay { notes, sound } => replay(&root, &notes, sound.as_deref()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn print(text: &str) -> Result<(), String> {
    writeln!(std::io::stdout(), "{text}").map_err(|e| e.to_string())
}

fn still(root: &Path, mut run: Run, at: f64, out: &Path) -> Result<(), String> {
    let config = Config::load(root)?;
    let song = Library::open(root, &config)?.song(run.go_to(at)?)?;
    let song = song.ok_or("there is no song: neither `song` in config.toml nor a note says one")?;
    let picture = Renderer::new(&song.content, config.width, config.height)
        .and_then(|mut renderer| renderer.still(&run.scene(&song)))
        .map_err(|e| e.to_string())?;
    let file = std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    picture
        .write_png(std::io::BufWriter::new(file))
        .map_err(|e| format!("{}: {e}", out.display()))
}

fn clip(root: &Path, wanted: &Clip) -> Result<(), String> {
    let config = wanted.adapt(Config::load(root)?)?;
    let mut library = Library::open(root, &config)?;
    wanted.write(&mut library, &config)
}

fn replay(root: &Path, notes: &Path, sound: Option<&Path>) -> Result<(), String> {
    let start = Arc::new(OnceLock::new());
    let sound = match sound {
        Some(file) => Sound::File(Recorded::read(file)?, start.clone()),
        None => Sound::Nothing,
    };
    let source = Source::File {
        name: notes.display().to_string(),
        notes: Recording::read(notes)?,
        start,
    };
    serve(root, Some((source, sound)))
}

#[tokio::main(worker_threads = 2)]
async fn serve(root: &Path, files: Option<(Source, Sound)>) -> Result<(), String> {
    // wgpu tells a lot about itself at `info`.
    let quiet = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";
    let _logs = ws_logs::start(root, "wall-songs", quiet)?;
    info!(version = VERSION, root = %root.display(), "wall-songs starting");
    let done = run(root, files).await;
    match &done {
        Ok(()) => info!("wall-songs stopped"),
        Err(e) => error!(error = e, "wall-songs ends"),
    }
    done
}

async fn run(root: &Path, files: Option<(Source, Sound)>) -> Result<(), String> {
    // A broken file is reported by the engine on the page; for that the page needs a port.
    let config = Config::load(root).unwrap_or_default();
    let port = config.port;
    // The port comes first: a second wall-songs must end here, before it sends a second stream.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| format!("port {port} cannot be used, is wall-songs running already? {e}"))?;
    let board = Arc::new(Board::default());
    let (ears, cues, (source, sound)) = match files {
        // A file has its own beginning.
        Some(files) => (None, Cues::default(), files),
        None => {
            let (ears, news) = ears::start(port, root, &board).map_err(|e| e.to_string())?;
            let cues = resume::cues(root, Instant::now(), SystemTime::now());
            let live = (Source::Port(config.midi.port), Sound::Band(news));
            (Some(ears), cues, live)
        }
    };
    let hearing = Hearing::new(sound);
    let (notes, heard) = notes::start(source, root, &board)?;
    let running = engine::start(root.to_path_buf(), board.clone(), cues, heard, hearing)
        .map_err(|e| e.to_string())?;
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
    drop(notes);
    drop(running);
    drop(ears);
    Ok(())
}
