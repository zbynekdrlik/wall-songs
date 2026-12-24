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
use axum::routing::{get, put};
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
use ws_wire::wall::{EVERY, Order, PATH, SILENCE, Told};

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
    /// The configuration has sources for the wall.
    there: bool,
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
        self.there.then(|| ws_api::Wall {
            wish: self.wish,
            waits: self.wish != self.order,
            shows: told.shows,
            receivers: told.receivers,
            error: told.error,
        })
    }
}

/// Whoever watches hears about every change at once.
#[derive(Debug, Default)]
pub struct Wall {
    state: Mutex<State>,
    order: watch::Sender<Show>,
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
        set(&self.order, state.order);
        set(&self.page, state.page());
    }

    /// Whether the configuration has sources for the wall.
    pub fn is_there(&self, there: bool) {
        self.change(Instant::now(), |state| state.there = there);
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
}

pub fn router(board: Arc<Board>, root: PathBuf) -> Router {
    let root = Arc::new(root);
    Router::new()
        // Who switches is on this computer.
        .route(PATH, get(meet))
        .route_layer(from_fn(at_home))
        .route("/api/wall", put(choose))
        .route_layer(from_fn(only_our_pages))
        .with_state(Ways { board, root })
}

/// The state of the wall after it.
async fn choose(
    Shared(Ways { board, root }): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    Json(wish): Json<Wish>,
) -> Result<Response, Refused> {
    if board.wall.page().borrow().is_none() {
        let why = "the configuration has no sources for the wall: [wall]";
        return Err(Refused::Wrong(why.into()));
    }
    let kept = spawn_blocking(move || keep_wish(&root, wish)).await;
    let kept = kept.map_err(|e| e.to_string()).flatten();
    kept.map_err(Refused::Failed)?;
    info!(show = ?wish.show, %from, "somebody chose what the wall shows");
    board.wall.wish(wish, Instant::now());
    let wall = board.wall.page().borrow().clone();
    Ok((StatusCode::ACCEPTED, Json(wall)).into_response())
}

async fn meet(
    upgrade: WebSocketUpgrade,
    Shared(Ways { board, .. }): Shared<Ways>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
) -> Response {
    if !from.ip().is_loopback() {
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
        let show = *order.borrow_and_update();
        let order = match serde_json::to_string(&Order { show }) {
            Ok(order) => order,
            Err(e) => return e.to_string(),
        };
        if let Err(e) = socket.send(Message::text(order)).await {
            return e.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn told(shows: Show) -> Option<Told> {
        Some(Told {
            shows: Some(shows),
            receivers: [2, 1],
            error: None,
        })
    }

    #[test]
    fn the_wall_gets_wall_songs_when_somebody_wants_it_and_it_goes_out_steadily() {
        let wall = Wall::default();
        let start = Instant::now();
        let order = |seconds: f64, goes_out| {
            wall.look(goes_out, start + Duration::from_secs_f64(seconds));
            *wall.order.borrow()
        };
        assert_eq!(order(0.0, true), Show::Resolume);
        assert_eq!(order(20.0, true), Show::Resolume, "nobody wants it");
        let wish = |show, seconds| {
            wall.wish(Wish { show }, start + Duration::from_secs(seconds));
            *wall.order.borrow()
        };
        // It has gone out for long enough before the tap.
        assert_eq!(wish(Show::WallSongs, 21), Show::WallSongs);
        assert_eq!(wish(Show::Resolume, 22), Show::Resolume);
        assert_eq!(wish(Show::WallSongs, 23), Show::WallSongs);
        assert_eq!(order(24.0, true), Show::WallSongs);
        // The first break takes it away, and only a steady stream gets it back.
        assert_eq!(order(25.0, false), Show::Resolume);
        assert_eq!(order(26.0, true), Show::Resolume);
        assert_eq!(order(35.9, true), Show::Resolume);
        assert_eq!(order(35.95, false), Show::Resolume);
        assert_eq!(order(36.0, true), Show::Resolume);
        assert_eq!(order(45.9, true), Show::Resolume);
        assert_eq!(order(46.0, true), Show::WallSongs);
    }

    #[test]
    fn the_page_knows_what_is_wished_for_and_what_is_shown() {
        let wall = Wall::default();
        let start = Instant::now();
        let mut page = wall.page();
        assert_eq!(*page.borrow(), None);
        let wish = Wish {
            show: Show::WallSongs,
        };
        wall.wish(wish, start);
        assert!(!page.has_changed().unwrap(), "there are no sources");
        wall.is_there(true);
        assert!(page.has_changed().unwrap());
        let now = |page: &mut watch::Receiver<Option<ws_api::Wall>>| {
            page.borrow_and_update().clone().unwrap()
        };
        let expected = ws_api::Wall {
            wish: Show::WallSongs,
            waits: true,
            ..ws_api::Wall::default()
        };
        assert_eq!(now(&mut page), expected);
        wall.told(told(Show::Resolume));
        let there = now(&mut page);
        assert_eq!(
            (there.shows, there.receivers),
            (Some(Show::Resolume), [2, 1])
        );
        assert!(there.waits);
        wall.told(told(Show::Resolume));
        assert!(!page.has_changed().unwrap(), "nothing new");
        wall.look(true, start);
        wall.look(true, start + STEADY);
        assert!(!now(&mut page).waits);
        let error = Some("no NDI".to_string());
        wall.told(Some(Told {
            error: error.clone(),
            ..Told::default()
        }));
        let broken = now(&mut page);
        assert_eq!((broken.shows, broken.error), (None, error));
        wall.told(None);
        assert_eq!(now(&mut page).error, None);
    }

    #[test]
    fn the_wish_lasts_in_a_file() {
        let root = Folder::new("wall-wish");
        assert_eq!(left(&root.0), Ok(Wish::default()));
        for show in [Show::WallSongs, Show::Resolume] {
            keep_wish(&root.0, Wish { show }).unwrap();
            assert_eq!(left(&root.0), Ok(Wish { show }));
        }
        root.write(FILE, "{\"show\":\"arena\"}");
        let nonsense = left(&root.0).unwrap_err();
        std::fs::remove_file(root.0.join(FILE)).unwrap();
        std::fs::create_dir(root.0.join(FILE)).unwrap();
        for error in [
            nonsense,
            left(&root.0).unwrap_err(),
            keep_wish(&root.0, Wish::default()).unwrap_err(),
        ] {
            assert!(error.starts_with("wall.json: "), "{error}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_streams_end_after_the_wall_has_left_them() {
        let wall = Arc::new(Wall::default());
        wall.is_there(true);
        let start = Instant::now();
        let show = Show::WallSongs;
        wall.wish(Wish { show }, start);
        wall.look(true, start);
        wall.look(true, start + STEADY);
        wall.told(told(show));
        // The switch needs a moment.
        let switch = tokio::spawn({
            let (wall, mut order) = (wall.clone(), wall.order.subscribe());
            async move {
                order
                    .wait_for(|show| *show == Show::Resolume)
                    .await
                    .unwrap();
                tokio::time::sleep(LEAVE / 2).await;
                wall.told(told(Show::Resolume));
            }
        });
        let before = tokio::time::Instant::now();
        wall.leave().await;
        assert_eq!(before.elapsed(), LEAVE / 2);
        switch.await.unwrap();
        // It is not there any more, or it does nothing.
        wall.leave().await;
        assert_eq!(before.elapsed(), LEAVE / 2, "nothing to wait for");
        wall.told(told(show));
        wall.leave().await;
        assert!(before.elapsed() >= LEAVE + LEAVE / 2);
        wall.told(None);
        let before = tokio::time::Instant::now();
        wall.leave().await;
        assert_eq!(before.elapsed(), Duration::ZERO);
    }
}
