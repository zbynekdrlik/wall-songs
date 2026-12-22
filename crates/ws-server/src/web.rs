//! The page and the state for it, which cannot change what is drawn, and beside them the tools for
//! an AI ([`mcp`](crate::mcp)).

use crate::board::Board;
use crate::mcp;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use rust_embed::RustEmbed;
use std::sync::Arc;
use std::time::Duration;
use tracing::debug;
use ws_api::Status;

/// How often a page gets the state.
const EVERY: Duration = Duration::from_secs(1);

/// The page as Trunk built it.
#[derive(RustEmbed)]
#[folder = "../ws-ui/dist"]
struct Page;

pub fn router(board: Arc<Board>, root: std::path::PathBuf) -> Router {
    Router::new()
        .route_service("/mcp", mcp::service(board.clone(), root))
        .route("/api/status", get(status))
        .route("/api/ws", get(live))
        .route("/", get(|| async { file("index.html") }))
        .route(
            "/{*path}",
            get(|Path(path): Path<String>| async move { file(&path) }),
        )
        .with_state(board)
}

async fn status(State(board): State<Arc<Board>>) -> Json<Status> {
    Json(board.status())
}

async fn live(upgrade: WebSocketUpgrade, State(board): State<Arc<Board>>) -> Response {
    upgrade.on_upgrade(|socket| push(socket, board))
}

async fn push(mut socket: WebSocket, board: Arc<Board>) {
    let mut tick = tokio::time::interval(EVERY);
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let status = board.status();
                let text = match serde_json::to_string(&status) {
                    Ok(text) => text,
                    Err(e) => {
                        tracing::error!(error = %e, "the state cannot be written as JSON");
                        return;
                    }
                };
                if let Err(e) = socket.send(Message::text(text)).await {
                    debug!(error = %e, "a page went away");
                    return;
                }
            }
            // A page says nothing, but its goodbye and its pings arrive here.
            message = socket.recv() => if !matches!(message, Some(Ok(_))) { return },
        }
    }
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
