//! `wall-songs`: see [`ws_server::command::USAGE`].
#![cfg_attr(windows, windows_subsystem = "windows")]

use axum::Router;
use std::convert::Infallible;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use tracing::{error, info};
use ws_engine::Renderer;
use ws_midi::{Inputs, System};
use ws_server::bench::Bench;
use ws_server::choices::Choices;
use ws_server::clip::Clip;
use ws_server::command::{Command, USAGE, parse};
use ws_server::config::{Config, TlsConfig};
use ws_server::library::Library;
use ws_server::report::Service;
use ws_server::run::Run;
use ws_server::switch::Switch;
use ws_server::work::Files;
use ws_server::{Board, VERSION, contract, lights, secrets, sung, wall, web};
use ws_wire::default_root;
use wstack_https::{Site, Token};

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
        Command::Words => sung::answer(std::io::stdin().lock(), std::io::stdout().lock()),
        Command::CloudflareToken => given()
            .and_then(|token| secrets::store(&root).keep_token(&token))
            .and_then(|()| print("the token is kept")),
        Command::AiKey => given()
            .and_then(|key| secrets::keep_ai_key(&root, &key))
            .and_then(|()| print("the key is kept")),
        Command::Still {
            at,
            out,
            notes,
            sound,
        } => Run::read(notes.as_deref(), sound.as_deref(), Choices::left(&root))
            .and_then(|run| still(&root, run, at, &out)),
        Command::Clip(wanted) => clip(&root, &wanted),
        Command::Serve => serve(&root, None),
        Command::Replay { notes, sound } => serve(&root, Some(Files { notes, sound })),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// What must not be among the arguments, where every user of the computer sees it.
fn given() -> Result<Token, String> {
    Token::read(std::io::stdin().lock())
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
    wanted.write(&mut library, &config, Choices::left(root))
}

#[tokio::main(worker_threads = 2)]
async fn serve(root: &Path, files: Option<Files>) -> Result<(), String> {
    // wgpu tells a lot about itself at `info`.
    let quiet = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";
    let folder = root.join("logs");
    let begun = wstack_log::start("wall-songs", VERSION, Some(&folder), quiet);
    let log = Arc::new(begun.map_err(|e| e.to_string())?);
    info!(root = %root.display(), "wall-songs starting");
    let board = Arc::new(Board::default());
    guard(&board, root, log.clone())?;
    let done = run(root, files, board).await;
    match &done {
        Ok(()) => info!("wall-songs stopped"),
        Err(e) => error!(error = e, "wall-songs ends"),
    }
    log.flush();
    done
}

/// Ends the program when a picture hangs. Nothing is asked to end before: what it would wait for
/// is what stands still.
fn guard(board: &Board, root: &Path, log: Arc<wstack_log::Log>) -> Result<(), String> {
    let (guard, root) = (board.guard.clone(), root.to_path_buf());
    let watch = move || {
        let name = guard.keep(&root);
        error!("wall-songs begins anew, for these stand still: {name}");
        log.flush();
        std::process::abort();
    };
    let thread = std::thread::Builder::new().name("guard".into());
    thread.spawn(watch).map(drop).map_err(|e| e.to_string())
}

/// With a broken file everything but the engine works by its defaults: nobody would follow
/// AbleSet, Presenter or the computer with Ableton, and nobody would tell. So the program ends
/// once the file is repaired, and the task that watches over it starts it again.
async fn readable(root: &Path) {
    while Config::load(root).is_err() {
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// The page under its public name, too, when the configuration has one. An error there ends nothing
/// else; a panic ends the whole service, as everywhere (`panic` in Cargo.toml).
async fn public(root: &Path, tls: Option<TlsConfig>, web: Router, board: Arc<Board>) -> Infallible {
    match tls {
        None => std::future::pending().await,
        Some(TlsConfig { name, port }) => {
            let address = (Ipv4Addr::UNSPECIFIED, port).into();
            let tell = move |https| board.https(https);
            let site = Site {
                name,
                address,
                app: "wall-songs".into(),
                no_token: "there is no token of Cloudflare: `wall-songs cloudflare-token` takes it"
                    .into(),
            };
            wstack_https::serve(site, secrets::store(root), web, tell).await
        }
    }
}

async fn run(root: &Path, files: Option<Files>, board: Arc<Board>) -> Result<(), String> {
    // A broken file is reported by the engine on the page; for that the page needs a port.
    let loaded = Config::load(root);
    // What is played from a file needs nobody to follow.
    let ends = loaded.is_err() && files.is_none();
    let config = loaded.unwrap_or_default();
    let (port, tls) = (config.port, config.tls.clone());
    // The port comes first: a second wall-songs must end here, before it sends a second stream.
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .await
        .map_err(|e| format!("port {port} cannot be used, is wall-songs running already? {e}"))?;
    let service = Arc::new(Service::default());
    let bench = Arc::new(Bench::new(root.into()));
    let switch = {
        let (board, bench, service) = (board.clone(), bench.clone(), service.clone());
        Switch::new(root.into(), files, board, bench, service)
    };
    switch.begin(config).await?;
    let web = web::router(board.clone(), service, switch.inlet(), bench);
    let web = web.merge(contract::router(switch.clone()));
    let web = web.merge(wall::router(board.clone(), root.into()));
    let web = web.merge(lights::router(board.clone(), root.into()));
    let web = web::under_our_names(web, tls.as_ref().map(|tls| tls.name.clone()));
    let public = public(root, tls, web.clone(), board.clone());
    let web = web.into_make_service_with_connect_info::<SocketAddr>();
    info!(port, "the page is served");
    let stopped = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            error!(error = %e, "cannot listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        served = async { axum::serve(listener, web).await } => {
            served.map_err(|e| e.to_string())?;
        }
        () = stopped => {}
        never = switch.mend() => match never {},
        never = public => match never {},
        never = wall::keep(&board, root) => match never {},
        never = wall::texts::follow(&board.wall) => match never {},
        () = readable(root), if ends => {
            info!("config.toml can be read now, the next start takes it");
        }
    }
    switch.end().await;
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

    /// The test starts itself as the program that hangs.
    #[test]
    fn a_picture_that_hangs_ends_the_program_and_the_log_says_which() {
        const HANGS: &str = "WALL_SONGS_TEST_HANGS";
        if let Some(root) = std::env::var_os(HANGS) {
            let root = Path::new(&root);
            let log = wstack_log::start("hangs", VERSION, Some(&root.join("logs")), "info");
            let board = Board::default();
            let heart = board.guard.heart("the sending of TXT");
            heart.beat();
            guard(&board, root, Arc::new(log.unwrap())).unwrap();
            std::thread::sleep(Duration::from_secs(20));
            return;
        }
        let root = std::env::temp_dir().join(format!("wall-songs-hangs-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut program = std::process::Command::new(std::env::current_exe().unwrap());
        let name = "tests::a_picture_that_hangs_ends_the_program_and_the_log_says_which";
        program.args(["--exact", name]).env(HANGS, &root);
        let ended = program.output().unwrap();
        assert!(!ended.status.success(), "{ended:?}");
        assert!(root.join("ends.json").exists(), "the next start knows");
        let logs = std::fs::read_dir(root.join("logs")).unwrap();
        let log = logs.map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap());
        let (log, why) = (
            log.collect::<String>(),
            "these stand still: the sending of TXT",
        );
        assert!(log.contains(why), "{log}");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
