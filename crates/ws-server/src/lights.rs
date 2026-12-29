//! The colour scene of the lights goes with the background of the song (zbynekdrlik/wall-songs#83).
//! The engine says at which picture another background begins ([`Follower`]); a task here tells it
//! to the lights ([`ws_rig::lights`]), so the picture never waits for them.
//!
//! The hand at the lights comes first: a scene is started once, when its background begins, and
//! never again while that is on.
//!
//! The tempo of the song goes the same way ([`beat`]).

pub mod beat;

use crate::behind::{Asked, Behind};
use crate::board::Board;
use crate::config::LightsConfig;
use crate::switch::Refused;
use crate::web::only_our_pages;
use axum::Router;
use axum::extract::{ConnectInfo, State as Shared};
use axum::middleware::from_fn;
use axum::response::Json;
use axum::routing::{get, put};
use beat::Beat;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::convert::Infallible;
use std::future::pending;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, watch};
use tokio::task::spawn_blocking;
use tokio::time::{sleep, timeout};
use tracing::{debug, info, warn};
use ws_api::{LightsWish, Scene};
use ws_rig::lights::{Answer, By, Lights as Client, Now};
use ws_wire::file::replace;

/// So long after the background a scene may still begin. Later it would be a change of its own.
const LATE: Duration = Duration::from_secs(2);
/// Between two tries to start one.
const AGAIN: Duration = Duration::from_millis(250);
const PATIENCE: Patience = Patience {
    look: Duration::from_secs(2),
    silence: Duration::from_secs(5),
    list: Duration::from_secs(30),
};

const FILE: &str = "lights.json";
/// The scenes that the lights told last: a song is prepared while the lights are off.
const SCENES: &str = "lights-scenes.json";

#[derive(Debug, Clone, Copy)]
struct Patience {
    /// How often is asked which scene is on.
    look: Duration,
    /// Without an answer for so long the lights are not there.
    silence: Duration,
    /// How often the list of the scenes is read: the people at the lights change it seldom.
    list: Duration,
}

/// What the lights are to do now.
#[derive(Debug, Clone, PartialEq)]
pub struct Begin {
    scene: String,
    fade: Duration,
    /// When its background began: the same scene can begin again.
    at: Instant,
}

/// What was behind the texts at the last picture: which background, whether it was calm, and its
/// scene.
type Seen = (Option<Behind>, bool, Option<String>);

/// Finds the pictures at which a scene has to begin.
#[derive(Debug, Default)]
pub struct Follower {
    before: Option<Seen>,
    /// The one that was started last.
    scene: Option<String>,
}

impl Follower {
    /// `Some` when the lights are to do something else than at the picture before, with what that
    /// is. `begins` says that the background comes at once: it begins its song, or the band begins
    /// again or has jumped.
    ///
    /// What is on at the first picture was on before this program started: the lights have it, or
    /// somebody has changed them since.
    pub fn step(&mut self, asked: &Asked, begins: bool, at: Instant) -> Option<Option<Begin>> {
        let (on, is_calm, scene) = (asked.on(), asked.is_calm(), asked.scene());
        let same =
            |(before, calm, had): &Seen| (*before, *calm, had.as_deref()) == (on, is_calm, scene);
        if self.before.as_ref().is_some_and(same) {
            return None;
        }
        let scene = scene.map(String::from);
        let Some((was, was_calm, _)) = self.before.replace((on, is_calm, scene.clone())) else {
            self.scene = scene;
            return None;
        };
        // The band can also jump to another background of its song: that is no new beginning.
        let begins = begins && (was_calm || was.map(|was| was.song) != on.map(|on| on.song));
        // Nothing has to begin any more. What the lights have stays.
        let Some(scene) = scene.filter(|_| !is_calm) else {
            return Some(None);
        };
        if !begins && self.scene.as_ref() == Some(&scene) {
            return None;
        }
        self.scene = Some(scene.clone());
        let fade = asked.fade();
        Some(Some(Begin { scene, fade, at }))
    }
}

/// What the task has to do.
#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    /// Somebody lets the songs change the lights.
    on: bool,
    begin: Option<Begin>,
}

impl Default for Wanted {
    fn default() -> Wanted {
        Wanted {
            on: true,
            begin: None,
        }
    }
}

impl Wanted {
    fn now(&self) -> Option<Begin> {
        self.begin.clone().filter(|_| self.on)
    }
}

#[derive(Debug, Default)]
struct State {
    /// The configuration has an address of the lights.
    is_there: bool,
    now: Option<Now>,
    closed: bool,
    error: Option<String>,
    scenes: Vec<Scene>,
}

/// On the board. Whoever watches hears about every change at once.
#[derive(Debug, Default)]
pub struct Lights {
    wanted: watch::Sender<Wanted>,
    beat: watch::Sender<Option<Beat>>,
    state: Mutex<State>,
    page: watch::Sender<Option<ws_api::Lights>>,
}

impl Lights {
    /// The engine's side: it only says it, and never waits.
    pub fn begin(&self, begin: Option<Begin>) {
        self.wanted.send_modify(|wanted| wanted.begin = begin);
    }

    /// The lights are to go by this, or by nothing any more: also said by the engine.
    pub fn go_by(&self, beat: Option<Beat>) {
        self.beat.send_replace(beat);
    }

    /// Whether the songs change the lights.
    pub fn is_on(&self) -> bool {
        self.wanted.borrow().on
    }

    /// Their program is closed, so nothing of them can change.
    fn are_closed(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.closed
    }

    fn turn(&self, on: bool) {
        self.wanted.send_modify(|wanted| wanted.on = on);
        self.change(|_| {});
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        change(&mut state);
        let page = state.is_there.then(|| {
            let now = state.now.as_ref();
            ws_api::Lights {
                on: self.is_on(),
                allowed: now.map(|now| now.enabled),
                scene: now.and_then(|now| now.name.clone().or_else(|| now.id.clone())),
                ours: now.is_some_and(|now| now.id.is_some() && now.by == By::WallSongs),
                tempo: now
                    .and_then(|now| now.tempo)
                    .map(|tempo| ws_api::LightsTempo {
                        bpm: tempo.bpm,
                        ours: tempo.by == By::WallSongs,
                    }),
                closed: state.closed,
                error: state.error.clone(),
            }
        });
        self.page.send_if_modified(|before| {
            let changed = *before != page;
            *before = page;
            changed
        });
    }

    /// Nobody follows the lights any more.
    pub fn clear(&self) {
        self.begin(None);
        self.go_by(None);
        self.change(|state| *state = State::default());
    }

    /// `None` when there are none.
    pub fn page(&self) -> watch::Receiver<Option<ws_api::Lights>> {
        self.page.subscribe()
    }

    /// All that a background can name, as the lights told them last.
    pub fn scenes(&self) -> Vec<Scene> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.scenes.clone()
    }
}

/// Follows the lights and starts their scenes until this is dropped.
pub async fn follow(config: &LightsConfig, root: &Path, board: &Board) -> Infallible {
    follow_with(config, PATIENCE, root, board).await
}

async fn follow_with(
    config: &LightsConfig,
    patience: Patience,
    root: &Path,
    board: &Board,
) -> Infallible {
    let client = config.url.as_deref().map(Client::new);
    if client.is_some() {
        let scenes = known(root).unwrap_or_else(|e| {
            warn!(error = e, "nobody knows the scenes until the lights answer");
            Vec::new()
        });
        board.lights.change(|state| {
            state.is_there = true;
            state.scenes = scenes;
        });
    }
    match client {
        None => pending().await,
        Some(Err(error)) => {
            warn!(error, "the lights cannot be asked");
            board.lights.change(|state| state.error = Some(error));
            pending().await
        }
        Some(Ok(client)) => {
            let news = Notify::new();
            let (start, keep, look) = (
                start(&client, board, &news),
                keep_time(&client, board, &news),
                look(&client, patience, root, board, &news),
            );
            tokio::select! {
                never = start => never,
                never = keep => never,
                never = look => never,
            }
        }
    }
}

/// Starts what the engine wants, the newest one alone.
async fn start(client: &Client, board: &Board, news: &Notify) -> Infallible {
    let mut wanted = board.lights.wanted.subscribe();
    let mut before = wanted.borrow_and_update().now();
    while wanted.changed().await.is_ok() {
        let now = wanted.borrow_and_update().now();
        if now == before {
            continue;
        }
        before.clone_from(&now);
        let Some(begin) = now else {
            continue;
        };
        if !board.wall.is_for_us() {
            info!(
                scene = begin.scene,
                "the wall has Resolume, the lights stay"
            );
            continue;
        }
        tokio::select! {
            () = go_over(client, board, &begin) => news.notify_one(),
            // It may be over, or something else has to begin. Is it still the same, it is tried on.
            _ = wanted.changed() => {
                wanted.mark_changed();
                before = None;
            }
        }
    }
    // The board is gone, and so is everybody else.
    pending().await
}

async fn go_over(client: &Client, board: &Board, begin: &Begin) {
    let Begin { scene, fade, at } = begin;
    let answer = || async { client.start(scene, *fade).await.map(Some) };
    match insist(&board.lights, answer).await {
        Said::Taken => {
            let after_ms = at.elapsed().as_millis();
            info!(scene, ?fade, after_ms, "the lights go over");
        }
        Said::Off => info!(scene, "the people at the lights keep them"),
        Said::Unknown => warn!(scene, "the lights do not take scenes"),
        Said::Never(why) => warn!(scene, why, "the lights stay as they are"),
        Said::Closed => debug!(scene, "the program of the lights is closed"),
        Said::TooLate(why) => {
            warn!(
                scene,
                why, "the lights stay as they are, it is too late now"
            );
        }
    }
}

/// Gives the lights the tempo that the engine says last. When somebody lets the songs change them
/// again in the middle of a song, they get it then.
async fn keep_time(client: &Client, board: &Board, news: &Notify) -> Infallible {
    let mut beat = board.lights.beat.subscribe();
    let mut wanted = board.lights.wanted.subscribe();
    let mut before = None;
    loop {
        let on = wanted.borrow_and_update().on;
        let now = beat.borrow_and_update().filter(|_| on);
        if now != before {
            before = now;
            if let Some(now) = now.filter(|_| board.wall.is_for_us()) {
                tokio::select! {
                    () = go_by(client, board, &now) => news.notify_one(),
                    // Something else is played, or somebody has just turned it off.
                    _ = beat.changed() => beat.mark_changed(),
                    () = turned_off(&mut wanted) => wanted.mark_changed(),
                }
            }
        }
        let is_there = tokio::select! {
            news = beat.changed() => news.is_ok(),
            news = wanted.changed() => news.is_ok(),
        };
        if !is_there {
            break;
        }
    }
    // The board is gone, and so is everybody else.
    pending().await
}

async fn turned_off(wanted: &mut watch::Receiver<Wanted>) {
    // Without a board there is nobody who could still turn it off.
    let _ = wanted.wait_for(|wanted| !wanted.on).await;
}

async fn go_by(client: &Client, board: &Board, beat: &Beat) {
    let Beat { song, bpm, .. } = *beat;
    let answer = || client.tempo(bpm, beat.next_one(Instant::now()));
    match insist(&board.lights, answer).await {
        Said::Taken => info!(song, bpm, "the lights have the tempo"),
        Said::Off => info!(song, "the people at the lights keep their tempo"),
        Said::Unknown => info!(song, "the lights do not take a tempo yet"),
        Said::Closed => debug!(song, "the program of the lights is closed"),
        Said::Never(why) | Said::TooLate(why) => {
            warn!(song, bpm, why, "the lights do not have the tempo");
        }
    }
}

/// What the lights said in the end.
enum Said {
    Taken,
    Off,
    /// Their service is too old to know what was asked for.
    Unknown,
    Never(String),
    /// It is known that their program is closed, so nobody has to be warned.
    Closed,
    TooLate(String),
}

/// Asks for something until the lights say yes or no, as long as it is not too late for it.
async fn insist<F>(lights: &Lights, answer: impl Fn() -> F) -> Said
where
    F: Future<Output = Result<Option<Answer>, String>>,
{
    let mut why = String::new();
    let tries = async {
        loop {
            why = match answer().await {
                Ok(Some(Answer::Taken)) => return Said::Taken,
                Ok(Some(Answer::Off)) => return Said::Off,
                Ok(Some(Answer::Never(why))) => return Said::Never(why),
                Ok(None) => return Said::Unknown,
                Ok(Some(Answer::NotNow(why))) | Err(why) => why,
            };
            sleep(AGAIN).await;
        }
    };
    match timeout(LATE, tries).await {
        Ok(said) => said,
        Err(_) if lights.are_closed() => Said::Closed,
        Err(_) => Said::TooLate(why),
    }
}

/// Reads which scene is on and which ones there are.
async fn look(
    client: &Client,
    patience: Patience,
    root: &Path,
    board: &Board,
    news: &Notify,
) -> Infallible {
    let mut answered = Instant::now();
    let mut list: Option<Instant> = None;
    loop {
        let is_old = list.is_none_or(|at| at.elapsed() >= patience.list);
        let told = async {
            let now = client.now().await?;
            let scenes = match &now {
                Some(_) if is_old => client.scenes().await?,
                _ => None,
            };
            Ok::<_, String>((now, scenes))
        };
        match told.await {
            Ok((now, scenes)) => {
                answered = Instant::now();
                board.lights.change(|state| {
                    if state.error.take().is_some() {
                        info!("the lights answer again");
                    }
                    (state.closed, state.now) = (now.is_none(), now);
                });
                if let Some(scenes) = scenes {
                    list = Some(answered);
                    let scenes: Vec<Scene> = scenes.into_iter().map(scene).collect();
                    if scenes != board.lights.scenes() {
                        info!(count = scenes.len(), "the scenes of the lights");
                        if let Err(error) = remember(root, &scenes) {
                            warn!(error, "the scenes are known only until the next start");
                        }
                        board.lights.change(|state| state.scenes = scenes);
                    }
                }
            }
            Err(why) if answered.elapsed() >= patience.silence => board.lights.change(|state| {
                if state.error.is_none() {
                    warn!(why, "the lights do not answer");
                }
                (state.closed, state.now, state.error) = (false, None, Some(why));
            }),
            Err(_) => {}
        }
        tokio::select! {
            () = sleep(patience.look) => {}
            () = news.notified() => {}
        }
    }
}

fn scene(scene: ws_rig::lights::Scene) -> Scene {
    let ws_rig::lights::Scene {
        id,
        name,
        base,
        effect,
    } = scene;
    Scene {
        id,
        name,
        base,
        effect,
    }
}

/// Without a file nobody has turned it off.
fn left(root: &Path) -> Result<bool, String> {
    let wish: Option<LightsWish> = read(root, FILE)?;
    Ok(wish.is_none_or(|wish| wish.on))
}

fn keep(root: &Path, on: bool) -> Result<(), String> {
    write(root, FILE, &LightsWish { on })
}

fn known(root: &Path) -> Result<Vec<Scene>, String> {
    Ok(read(root, SCENES)?.unwrap_or_default())
}

fn remember(root: &Path, scenes: &[Scene]) -> Result<(), String> {
    write(root, SCENES, scenes)
}

/// `None` without the file.
fn read<T: DeserializeOwned>(root: &Path, name: &str) -> Result<Option<T>, String> {
    match std::fs::read_to_string(root.join(name)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{name}: {e}")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

fn write(root: &Path, name: &str, what: &(impl Serialize + ?Sized)) -> Result<(), String> {
    let text = serde_json::to_string(what).map_err(|e| e.to_string())?;
    replace(&root.join(name), &text).map_err(|e| format!("{name}: {e}"))
}

#[derive(Clone)]
struct Ways {
    board: Arc<Board>,
    root: Arc<PathBuf>,
    /// One choice is written after the other.
    writes: Arc<Mutex<()>>,
}

/// Takes what was chosen before this start, and the taps from now on.
pub fn router(board: Arc<Board>, root: PathBuf) -> Router {
    let on = left(&root).unwrap_or_else(|e| {
        // Rather lights that stay as they are than some that change against somebody's will.
        warn!(error = e, "the songs do not change the lights");
        false
    });
    board.lights.turn(on);
    let ways = Ways {
        board,
        root: Arc::new(root),
        writes: Arc::default(),
    };
    Router::new()
        .route("/api/lights", put(choose))
        .route("/api/lights/scenes", get(scenes))
        .route_layer(from_fn(only_our_pages))
        .with_state(ways)
}

async fn scenes(Shared(ways): Shared<Ways>) -> Json<Vec<Scene>> {
    Json(ways.board.lights.scenes())
}

/// The state of the lights after it. When they are let again in the middle of a song, they go over
/// to what the song wants now.
async fn choose(
    Shared(ways): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Json(LightsWish { on }): Json<LightsWish>,
) -> Result<Json<Option<ws_api::Lights>>, Refused> {
    let board = ways.board.clone();
    if board.lights.page().borrow().is_none() {
        let why =
            "nobody follows the lights: wall-songs is off, or the configuration has no [lights]";
        return Err(Refused::Wrong(why.into()));
    }
    info!(on, %from, "somebody chose whether the songs change the lights");
    board.lights.turn(on);
    let write = move || {
        let _turn = ways.writes.lock().unwrap_or_else(PoisonError::into_inner);
        keep(&ways.root, ways.board.lights.is_on())
    };
    let kept = spawn_blocking(write).await;
    let kept = kept.map_err(|e| e.to_string()).flatten();
    kept.map_err(|e| Refused::Failed(format!("it counts, but not after a restart: {e}")))?;
    let lights = board.lights.page().borrow().clone();
    Ok(Json(lights))
}

#[cfg(test)]
mod tests;
