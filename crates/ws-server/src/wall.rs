//! Which program the wall shows, Resolume or wall-songs (zbynekdrlik/wall-songs#23). Here is what
//! somebody chose, and whether wall-songs is fit for it; `wall-songs-switch` beside the service
//! does it. When this program ends, the wall has Resolume.

use crate::board::Board;
use crate::switch::Refused;
use crate::web::{at_home, only_our_pages};
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State as Shared};
use axum::http::StatusCode;
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post, put};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::spawn_blocking;
use tokio::time::{interval, timeout};
use tracing::{info, warn};
use ws_api::Show;
use ws_wire::file::replace;
use ws_wire::wall::{EVERY, Names, Order, PATH, SILENCE, Told};

/// The streams have to go out for so long without a break before the wall gets them. So a
/// program that fails again and again does not make the wall jump.
const STEADY: Duration = Duration::from_secs(10);
/// How often is looked whether they do.
const LOOK: Duration = Duration::from_millis(100);
/// The picture waits at most so long for the wall to leave it.
const LEAVE: Duration = Duration::from_millis(500);

const FILE: &str = "wall.json";

/// What somebody chose, in the file as in the question of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    show: Show,
}

/// Without a file nobody has chosen anything.
fn left(root: &Path) -> Result<Wish, String> {
    match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{FILE}: {e}")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Wish::default()),
        Err(e) => Err(format!("{FILE}: {e}")),
    }
}

fn keep_wish(root: &Path, wish: Wish) -> Result<(), String> {
    let text = serde_json::to_string(&wish).map_err(|e| e.to_string())?;
    replace(&root.join(FILE), &text).map_err(|e| format!("{FILE}: {e}"))
}

#[derive(Debug, Clone, Default)]
struct State {
    /// The sources for the wall in the configuration that is at work.
    names: Option<Names>,
    wish: Show,
    /// Since when both streams go out without a break.
    since: Option<Instant>,
    /// What the switch is told to show.
    order: Show,
    /// What it said last; `None` while it is not there.
    told: Option<Told>,
}

impl State {
    fn decide(&mut self, now: Instant) {
        let steady = |since| now.saturating_duration_since(since) >= STEADY;
        self.order = match self.wish {
            Show::WallSongs if self.since.is_some_and(steady) => Show::WallSongs,
            Show::WallSongs | Show::Resolume => Show::Resolume,
        };
    }

    fn page(&self) -> Option<ws_api::Wall> {
        let told = self.told.clone().unwrap_or_default();
        self.names.as_ref().map(|_| ws_api::Wall {
            wish: self.wish,
            waits: self.wish != self.order,
            shows: told.shows,
            resolume: told.resolume,
            ours: Some(self.since.is_some()),
            direct: told.direct,
            receivers: told.receivers,
            error: told.error,
        })
    }
}

/// Whoever watches hears about every change at once.
#[derive(Debug, Default)]
pub struct Wall {
    state: Mutex<State>,
    order: watch::Sender<Order>,
    page: watch::Sender<Option<ws_api::Wall>>,
}

impl Wall {
    fn change(&self, now: Instant, change: impl FnOnce(&mut State)) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let before = state.order;
        change(&mut state);
        state.decide(now);
        if state.order != before {
            info!(show = ?state.order, wish = ?state.wish, "the wall");
        }
        let (show, names) = (state.order, state.names.clone());
        set(&self.order, Order { show, names });
        set(&self.page, state.page());
    }

    /// The sources that the configuration has for the wall.
    pub fn sources(&self, names: Option<Names>) {
        self.change(Instant::now(), |state| state.names = names);
    }

    fn wished(&self) -> Wish {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        Wish { show: state.wish }
    }

    fn wish(&self, wish: Wish, now: Instant) {
        self.change(now, |state| state.wish = wish.show);
    }

    /// Whether the streams go out now.
    fn look(&self, goes_out: bool, now: Instant) {
        self.change(now, |state| {
            state.since = goes_out.then(|| state.since.unwrap_or(now));
        });
    }

    fn told(&self, told: Option<Told>) {
        self.change(Instant::now(), |state| state.told = told);
    }

    pub fn page(&self) -> watch::Receiver<Option<ws_api::Wall>> {
        self.page.subscribe()
    }

    /// The streams are about to end: the wall leaves them first, so nobody sees it.
    pub async fn leave(&self) {
        self.look(false, Instant::now());
        let mut page = self.page();
        let ours = |wall: &Option<ws_api::Wall>| {
            let shows = wall.as_ref().and_then(|wall| wall.shows);
            shows == Some(Show::WallSongs)
        };
        let left = timeout(LEAVE, page.wait_for(|wall| !ours(wall))).await;
        if left.is_err() {
            warn!("the streams end while the wall still has them");
        }
    }
}

fn set<T: PartialEq>(sender: &watch::Sender<T>, new: T) {
    sender.send_if_modified(|before| {
        let changed = *before != new;
        *before = new;
        changed
    });
}

/// Watches the streams for the wall as long as the program runs.
pub async fn keep(board: &Board, root: &Path) -> Infallible {
    let wish = left(root).unwrap_or_else(|e| {
        warn!(error = e, "the wall has Resolume");
        Wish::default()
    });
    board.wall.wish(wish, Instant::now());
    let mut look = interval(LOOK);
    loop {
        look.tick().await;
        let now = Instant::now();
        board.wall.look(board.goes_out(now), now);
    }
}

#[derive(Clone)]
struct Ways {
    board: Arc<Board>,
    root: Arc<PathBuf>,
    /// One choice is written after the other.
    writes: Arc<Mutex<()>>,
}

pub fn router(board: Arc<Board>, root: PathBuf) -> Router {
    let ways = Ways {
        board,
        root: Arc::new(root),
        writes: Arc::default(),
    };
    Router::new()
        // Who switches is on this computer.
        .route(PATH, get(meet))
        .route("/api/wall/leave", post(leave))
        .route_layer(from_fn(at_home))
        .route("/api/wall", put(choose))
        .route_layer(from_fn(only_our_pages))
        .with_state(ways)
}

/// The state of the wall after it.
async fn choose(
    Shared(ways): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Json(wish): Json<Wish>,
) -> Result<Response, Refused> {
    let board = ways.board.clone();
    let wall = &board.wall;
    if wall.page().borrow().is_none() {
        let why = "the configuration has no sources for the wall: [wall]";
        return Err(Refused::Wrong(why.into()));
    }
    info!(show = ?wish.show, %from, "somebody chose what the wall shows");
    // The wall comes first: a full disk must not keep a program on it.
    wall.wish(wish, Instant::now());
    // Whoever asked may go away meanwhile. So the turn belongs to the writing, not to the question.
    let write = move || {
        let _turn = ways.writes.lock().unwrap_or_else(PoisonError::into_inner);
        keep_wish(&ways.root, ways.board.wall.wished())
    };
    let kept = spawn_blocking(write).await;
    let kept = kept.map_err(|e| e.to_string()).flatten();
    kept.map_err(|e| Refused::Failed(format!("the wall follows, but not after a restart: {e}")))?;
    let wall = wall.page().borrow().clone();
    Ok((StatusCode::ACCEPTED, Json(wall)).into_response())
}

fn is_here(from: &SocketAddr) -> bool {
    from.ip().is_loopback()
}

/// For whoever is about to end this program without asking it. The answer comes when the wall is
/// gone from the streams; it stays away for [`STEADY`].
async fn leave(
    Shared(Ways { board, .. }): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
) -> StatusCode {
    if !is_here(&from) {
        return StatusCode::FORBIDDEN;
    }
    info!("somebody is about to end this program, the wall leaves its streams");
    board.wall.leave().await;
    StatusCode::NO_CONTENT
}

async fn meet(
    upgrade: WebSocketUpgrade,
    Shared(Ways { board, .. }): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
) -> Response {
    if !is_here(&from) {
        warn!(%from, "somebody else wants to switch the wall");
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(async move |socket| {
        info!("the switch is there");
        let why = lead(socket, &board.wall).await;
        board.wall.told(None);
        warn!(why, "the switch is not there");
    })
}

/// Tells the switch what to show for as long as it is there. Returns why it is over.
async fn lead(mut socket: WebSocket, wall: &Wall) -> String {
    let mut order = wall.order.subscribe();
    let mut tick = interval(EVERY);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            changed = order.changed() => if let Err(e) = changed {
                return e.to_string();
            },
            _ = tick.tick() => if heard.elapsed() > SILENCE {
                return "it is silent".into();
            },
            message = socket.recv() => {
                heard = Instant::now();
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                        Ok(told) => wall.told(Some(told)),
                        Err(e) => return format!("{text:?}: {e}"),
                    },
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return e.to_string(),
                    None => return "it has ended".into(),
                }
                continue;
            }
        }
        let text = serde_json::to_string(&*order.borrow_and_update());
        let order = match text {
            Ok(order) => order,
            Err(e) => return e.to_string(),
        };
        if let Err(e) = socket.send(Message::text(order)).await {
            return e.to_string();
        }
    }
}

#[cfg(test)]
mod tests;
