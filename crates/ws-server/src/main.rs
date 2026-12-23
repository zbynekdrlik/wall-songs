//! `wall-songs`: see [`ws_server::command::USAGE`].
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;
use std::net::Ipv4Addr;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tracing::{error, info, warn};
use ws_engine::Renderer;
use ws_midi::{Inputs, System};
use ws_server::choices::Choices;
use ws_server::clip::Clip;
use ws_server::command::{Command, USAGE, parse};
use ws_server::config::Config;
use ws_server::engine::Outside;
use ws_server::hearing::{Hearing, Source as Sound};
use ws_server::input::{Arrived, Input};
use ws_server::library::Library;
use ws_server::notes::Source;
use ws_server::recording::Recording;
use ws_server::report::Service;
use ws_server::resume::{self, Before};
use ws_server::run::Run;
use ws_server::texts::Texts;
use ws_server::{Board, VERSION, ears, engine, event, link, notes, presenter, web};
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
        } => Run::read(notes.as_deref(), sound.as_deref(), chosen(&root))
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
    let mut library = Library::open(root, &config)?;
    run.go_to(at, &mut library)?;
    let song = library.song(run.want())?;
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
    wanted.write(&mut library, &config, chosen(root))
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

/// The types of animation as the operator left them. A preview uses them too, but only the
/// service changes them.
fn chosen(root: &Path) -> Choices {
    Choices::read(root).unwrap_or_else(|e| {
        warn!(error = e, "nobody knows which types were chosen");
        Choices::default()
    })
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

/// With a broken file everything but the engine works by its defaults: nobody would follow
/// AbleSet, Presenter or the computer with Ableton, and nobody would tell. So the program ends
/// once the file is repaired, and the task that watches over it starts it again.
async fn readable(root: &Path) {
    while Config::load(root).is_err() {
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn run(root: &Path, files: Option<(Source, Sound)>) -> Result<(), String> {
    // A broken file is reported by the engine on the page; for that the page needs a port.
    let loaded = Config::load(root);
    let broken = loaded.is_err();
    let config = loaded.unwrap_or_default();
    let port = config.port;
    // What is played from a file comes from there alone.
    let live = files.is_none();
    let choices = chosen(root);
    // The port comes first: a second wall-songs must end here, before it sends a second stream.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| format!("port {port} cannot be used, is wall-songs running already? {e}"))?;
    let board = Arc::new(Board::default());
    let (ears, (source, sound)) = match files {
        Some(files) => (None, files),
        None => {
            let (ears, news) = ears::start(port, root, &board).map_err(|e| e.to_string())?;
            let port_of_notes = Source::Port(config.midi.port.clone());
            (Some(ears), (port_of_notes, Sound::Band(news)))
        }
    };
    // A file has its own beginning.
    let (before, texts) = match &source {
        Source::File { notes, .. } => {
            let texts = Texts::recorded(notes, choices.clone());
            (Vec::new(), texts)
        }
        Source::Port(_) => {
            let Before { list, live } = resume::before(root, Instant::now(), SystemTime::now());
            let (ahead, choices) = (Vec::new(), choices.clone());
            let texts = Texts {
                live,
                ahead,
                choices,
            };
            (list, texts)
        }
    };
    let (notes, arriving) = notes::start(source, root, choices, &board)?;
    let outside = Outside::new(arriving, before, texts, Hearing::new(sound));
    let running =
        engine::start(root.to_path_buf(), board.clone(), outside).map_err(|e| e.to_string())?;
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
    let web = {
        let service = Service::new(config.machine.clone());
        web::router(board.clone(), service, inlet.clone(), root.to_path_buf())
    };
    // The notes of a file come from no other computer.
    let sender = config.midi.from.as_ref().filter(|_| live);
    tokio::select! {
        served = async { axum::serve(listener, web).await } => {
            served.map_err(|e| e.to_string())?;
        }
        never = event::follow(&config, &board, ahead) => match never {},
        never = slides => match never {},
        never = link::follow(sender, &board) => match never {},
        () = stopped => {}
        () = readable(root), if broken && live => {
            info!("config.toml can be read now, the next start takes it");
        }
    }
    drop(notes);
    drop(running);
    drop(ears);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::write;
    use tokio::time::timeout;

    #[tokio::test]
    async fn a_broken_configuration_is_waited_for_until_it_is_repaired() {
        let root = std::env::temp_dir().join(format!("wall-songs-repaired-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("config.toml");
        write(&file, "fps = \"many\"").unwrap();
        let mut waiting = std::pin::pin!(readable(&root));
        let early = timeout(Duration::from_millis(200), &mut waiting).await;
        assert!(early.is_err(), "it is still broken");
        write(&file, "fps = 50").unwrap();
        timeout(Duration::from_secs(20), waiting).await.unwrap();
        std::fs::remove_dir_all(&root).unwrap();
    }
}
