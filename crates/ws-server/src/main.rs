//! `wall-songs`: see [`ws_server::command::USAGE`].
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use ws_engine::{Renderer, Scene};
use ws_midi::{Inputs, System};
use ws_server::choices::Choices;
use ws_server::clip::Clip;
use ws_server::command::{Command, USAGE, parse};
use ws_server::config::{Config, default_root};
use ws_server::cues::{Cues, Want};
use ws_server::input::{Arrived, Input};
use ws_server::library::Library;
use ws_server::notes::Source;
use ws_server::recording::Recording;
use ws_server::texts::Texts;
use ws_server::{Board, VERSION, engine, event, logs, notes, presenter, show, web};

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
        Command::Still { at, out, notes } => still(&root, at, &out, notes.as_deref()),
        Command::Clip(wanted) => clip(&root, &wanted),
        Command::Serve => serve(&root, None),
        Command::Replay(file) => Recording::read(&file).and_then(|recording| {
            let name = file.display().to_string();
            serve(&root, Some(Source::File(name, recording)))
        }),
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

fn still(root: &Path, at: f64, out: &Path, notes: Option<&Path>) -> Result<(), String> {
    let config = Config::load(root)?;
    let start = Instant::now();
    let now = start + Duration::try_from_secs_f64(at.max(0.0)).map_err(|e| e.to_string())?;
    let mut library = Library::open(root, &config)?;
    let mut cues = Cues::default();
    if let Some(file) = notes {
        let recording = Recording::read(file)?;
        let mut texts = ready(&recording, chosen(root));
        for (time, input) in recording.list {
            let at = start + time;
            if at > now || !texts.take(&input) {
                cues.push(Arrived { at, input });
            }
        }
        library.set_texts(&texts);
    }
    let index = library.index();
    cues.advance(now, &index);
    let want = cues.want(&index);
    let song = library.song(&want)?;
    let song = song.ok_or("there is no song: neither `song` in config.toml nor a note says one")?;
    let scene = match want {
        Want::Alone => show::alone(&song, at),
        _ if cues.black() => Scene::black(),
        _ => show::led(&song, &cues, &want, now),
    };
    let picture = Renderer::new(&song.content, config.width, config.height)
        .and_then(|mut renderer| renderer.still(&scene))
        .map_err(|e| e.to_string())?;
    let file = std::fs::File::create(out).map_err(|e| format!("{}: {e}", out.display()))?;
    picture
        .write_png(std::io::BufWriter::new(file))
        .map_err(|e| format!("{}: {e}", out.display()))
}

/// The texts of a file are there before it is played.
fn ready(recording: &Recording, choices: Choices) -> Texts {
    Texts {
        live: None,
        ahead: recording.texts.clone(),
        choices,
    }
}

fn clip(root: &Path, wanted: &Clip) -> Result<(), String> {
    let config = wanted.adapt(Config::load(root)?)?;
    let song = Library::open(root, &config)?.song(&Want::Alone)?;
    let song = song.ok_or("there is no song: config.toml names none, say which with --song")?;
    wanted.write(&song.content, &config)
}

/// The types of animation as the operator left them. A preview uses them too, but only the
/// service changes them.
fn chosen(root: &Path) -> Choices {
    Choices::read(root).unwrap_or_else(|e| {
        warn!(error = e, "nobody knows which types were chosen");
        Choices::default()
    })
}

#[tokio::main(worker_threads = 2)]
async fn serve(root: &Path, source: Option<Source>) -> Result<(), String> {
    let _logs = logs::start(root)?;
    info!(version = VERSION, root = %root.display(), "wall-songs starting");
    let done = run(root, source).await;
    match &done {
        Ok(()) => info!("wall-songs stopped"),
        Err(e) => error!(error = e, "wall-songs ends"),
    }
    done
}

async fn run(root: &Path, source: Option<Source>) -> Result<(), String> {
    // A broken file is reported by the engine on the page; for that the page needs a port.
    let config = Config::load(root).unwrap_or_default();
    let port = config.port;
    // What is played from a file comes from there alone.
    let live = source.is_none();
    let source = source.unwrap_or_else(|| Source::Port(config.midi.port.clone()));
    let choices = chosen(root);
    let texts = match &source {
        Source::File(_, recording) => ready(recording, choices.clone()),
        Source::Port(_) => ready(&Recording::default(), choices.clone()),
    };
    // The port comes first: a second wall-songs must end here, before it sends a second stream.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| format!("port {port} cannot be used, is wall-songs running already? {e}"))?;
    let board = Arc::new(Board::default());
    let (notes, heard) = notes::start(source, root, choices, &board)?;
    let running = engine::start(root.to_path_buf(), board.clone(), heard, texts)
        .map_err(|e| e.to_string())?;
    let inlet = notes.inlet();
    let ahead = |texts| {
        if live {
            let (at, input) = (Instant::now(), Input::Ahead(texts));
            inlet(Arrived { at, input });
        }
    };
    let slides = async {
        match live {
            true => presenter::follow(&config.presenter, &inlet, &board).await,
            false => std::future::pending().await,
        }
    };
    info!(port, "the page is served");
    let stopped = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            error!(error = %e, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };
    let web = web::router(board.clone(), inlet.clone());
    tokio::select! {
        served = async { axum::serve(listener, web).await } => {
            served.map_err(|e| e.to_string())?;
        }
        never = event::follow(&config, &board, ahead) => match never {},
        never = slides => match never {},
        () = stopped => {}
    }
    drop(notes);
    drop(running);
    Ok(())
}
