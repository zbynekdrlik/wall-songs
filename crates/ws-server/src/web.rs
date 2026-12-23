//! The pages, the state for them, and the taps of the operator. A tap goes into the same queue as
//! the notes; nothing else here can change what is drawn. Beside them are the tools for an AI
//! ([`mcp`](crate::mcp)) and what the pages for preparation ask ([`prepare`](crate::prepare));
//! both write the song files.

use crate::bench::Bench;
use crate::board::Board;
use crate::input::{Arrived, Inlet, Input};
use crate::live::{Shown, meaning};
use crate::mcp;
use crate::prepare;
use crate::report::Service;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use rust_embed::RustEmbed;
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tracing::{debug, info};
use ws_api::{PowerState, Tap};

/// How often a page gets the state, or at least a sign that the service is there.
const EVERY: Duration = Duration::from_secs(1);

/// The page as Trunk built it.
#[derive(RustEmbed)]
#[folder = "../ws-ui/dist"]
struct Page;

#[derive(Clone)]
struct Shared {
    board: Arc<Board>,
    service: Arc<Service>,
    inlet: Inlet,
}

pub fn router(board: Arc<Board>, service: Arc<Service>, inlet: Inlet, bench: Arc<Bench>) -> Router {
    let page = || async { file("index.html") };
    // The bench is the same for both, so that a change by hand and one by an AI are written one
    // after another and the version before is kept each time.
    let prepare = prepare::router(board.clone(), bench.clone());
    Router::new()
        .route_service("/mcp", mcp::service(board.clone(), bench))
        .route("/api/status", get(status))
        .route("/api/ws", get(follow))
        .route("/api/live/ws", get(follow_live))
        .route("/api/live/tap", post(tap))
        .route("/", get(page))
        .route("/live", get(page))
        .route("/prepare", get(page))
        .route("/prepare/{number}", get(page))
        .route(
            "/{*path}",
            get(|Path(path): Path<String>| async move { file(&path) }),
        )
        .with_state(Shared {
            board,
            service,
            inlet,
        })
        .merge(prepare)
}

async fn status(State(shared): State<Shared>) -> Response {
    let report = shared.service.report(shared.board.status());
    Json(report).into_response()
}

async fn follow(upgrade: WebSocketUpgrade, State(shared): State<Shared>) -> Response {
    upgrade.on_upgrade(|socket| push(socket, shared))
}

async fn follow_live(upgrade: WebSocketUpgrade, State(shared): State<Shared>) -> Response {
    let shown = shared.board.watch();
    upgrade.on_upgrade(|socket| push_live(socket, shown))
}

/// `Json` takes only what says that it is JSON. No other web site can send that from the browser
/// of an operator.
async fn tap(State(shared): State<Shared>, Json(tap): Json<Tap>) -> Response {
    let at = Instant::now();
    let meaning = match shared.board.state() {
        PowerState::On => meaning(tap, &shared.board.watch().borrow()),
        PowerState::Off => Err("wall-songs is off".into()),
    };
    match meaning {
        Ok(tap) => {
            let input = Input::Tap(tap);
            (shared.inlet)(Arrived { at, input });
            StatusCode::NO_CONTENT.into_response()
        }
        Err(why) => {
            info!(why, "a tap that is not possible any more");
            (StatusCode::CONFLICT, why).into_response()
        }
    }
}

/// The same as `GET /api/status`, every second.
async fn push(mut socket: WebSocket, shared: Shared) {
    let mut tick = tokio::time::interval(EVERY);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let report = shared.service.report(shared.board.status());
                if !say(&mut socket, Some(&report)).await {
                    return;
                }
            }
            // A page says nothing, but its goodbye and its pings arrive here.
            message = socket.recv() => if !matches!(message, Some(Ok(_))) { return },
        }
    }
}

/// Everything at once and again at every change. An empty message says that nothing changed and
/// the service is there.
async fn push_live(mut socket: WebSocket, mut shown: watch::Receiver<Shown>) {
    let mut tick = tokio::time::interval(EVERY);
    shown.mark_changed();
    loop {
        let live = tokio::select! {
            changed = shown.changed() => match changed {
                Ok(()) => Some(shown.borrow_and_update().live.clone()),
                Err(_) => return,
            },
            _ = tick.tick() => None,
            message = socket.recv() => match message {
                Some(Ok(_)) => continue,
                _ => return,
            },
        };
        if !say(&mut socket, live.as_ref()).await {
            return;
        }
    }
}

/// `false` when nobody is there any more.
async fn say(socket: &mut WebSocket, what: Option<&impl Serialize>) -> bool {
    let text = what.map_or(Ok(String::new()), serde_json::to_string);
    let text = match text {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(error = %e, "the state cannot be written as JSON");
            return false;
        }
    };
    let sent = socket.send(Message::text(text)).await;
    if let Err(e) = &sent {
        debug!(error = %e, "a page went away");
    }
    sent.is_ok()
}

fn file(path: &str) -> Response {
    match Page::get(path) {
        // A new version has to be seen at once after an update, so the browser asks each time.
        Some(file) => (
            [
                (header::CONTENT_TYPE, file.metadata.mimetype().to_string()),
                (header::CACHE_CONTROL, "no-cache".to_string()),
            ],
            file.data,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "nič tu nie je").into_response(),
    }
}
