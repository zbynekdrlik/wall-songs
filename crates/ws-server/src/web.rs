//! The pages, the state for them, and the taps of the operator. A tap goes into the same queue as
//! the notes; nothing else here can change what is drawn. Beside them are the tools for an AI
//! ([`mcp`](crate::mcp)) and what the pages for preparation ask ([`prepare`](crate::prepare));
//! both write the song files.

use crate::bench::Bench;
use crate::board::Board;
use crate::glimpse;
use crate::hall;
use crate::input::{Arrived, Inlet, Input};
use crate::live::{Shown, meaning};
use crate::mcp;
use crate::prepare;
use crate::report::Service;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Request, State};
use axum::http::uri::Authority;
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use rust_embed::RustEmbed;
use serde::Serialize;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tracing::{debug, info, warn};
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
    let prepare = prepare::router(board.clone(), bench.clone(), inlet.clone());
    let told = Router::new()
        .route("/api/ws", get(follow))
        .route("/api/live/ws", get(follow_live))
        .route("/api/live/picture", get(picture))
        .route("/api/live/sound", get(listen))
        .route_layer(from_fn(only_our_pages));
    Router::new()
        .route_service("/mcp", mcp::service(board.clone(), bench))
        // Only what is above.
        .route_layer(from_fn(at_home))
        .merge(told)
        .route("/api/status", get(status))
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

/// The tools for an AI write songs and have no login, so they are only for the network of the site.
/// The pages can be read from the internet as well, through a tunnel that asks who comes; it leaves
/// the public name in `Host`. Under such a name there are no tools here.
pub async fn at_home(request: Request, next: Next) -> Response {
    let host = named(&request);
    if host.as_ref().is_some_and(|host| is_near(host.host())) {
        return next.run(request).await;
    }
    warn!(
        ?host,
        "the tools for an AI are only for the network of the site"
    );
    StatusCode::NOT_FOUND.into_response()
}

/// The service only under names of ours: those of a local network, and the `public` one. A name of
/// somebody else can lead to this computer too, and the browser of a person in the hall would then
/// let the pages of that name ask here whatever they like.
pub fn under_our_names(web: Router, public: Option<String>) -> Router {
    let public: Option<Arc<str>> = public.map(Arc::from);
    web.layer(from_fn(move |request: Request, next: Next| {
        let public = public.clone();
        async move {
            // Every browser says a name. Who says none is a program.
            let is_named = request.headers().contains_key(header::HOST);
            let host = named(&request);
            let is_ours = host.as_ref().is_some_and(|host| {
                let host = host.host();
                let public = public.as_deref();
                is_near(host) || public.is_some_and(|public| public.eq_ignore_ascii_case(host))
            });
            if is_ours || !is_named {
                return next.run(request).await;
            }
            warn!(
                ?host,
                path = request.uri().path(),
                "asked under a foreign name"
            );
            let why = "this is not one of our names; the public one is `tls.name` in config.toml";
            (StatusCode::MISDIRECTED_REQUEST, why).into_response()
        }
    }))
}

/// What a WebSocket tells is for our own pages and for programs, and so are the switches of the wall
/// and of the lights. A
/// browser would let any page that somebody in the hall has open read it, and only says in `Origin`
/// where that page is from.
pub async fn only_our_pages(request: Request, next: Next) -> Response {
    if is_our_page(&request) {
        return next.run(request).await;
    }
    let from = request.headers().get(header::ORIGIN);
    let path = request.uri().path();
    warn!(?from, path, "a foreign page is refused");
    (StatusCode::FORBIDDEN, "only our own pages can do this").into_response()
}

/// Whether the page is from the name that it asks. A program has no page and says nothing.
fn is_our_page(request: &Request) -> bool {
    let header = |name| Some(request.headers().get(name)?.to_str().unwrap_or_default());
    let Some(origin) = header(header::ORIGIN) else {
        return true;
    };
    let page = origin.split_once("://").map(|(_, page)| page);
    page.zip(header(header::HOST))
        .is_some_and(|(page, host)| page.eq_ignore_ascii_case(host))
}

/// The name that somebody asks for.
fn named(request: &Request) -> Option<Authority> {
    let host = request.headers().get(header::HOST)?;
    host.to_str().ok()?.parse().ok()
}

/// Whether a name can only be one of a local network: an address, a name without a dot, or one
/// with an ending that the internet does not have.
fn is_near(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let address = host.trim_start_matches('[').trim_end_matches(']');
    address.parse::<IpAddr>().is_ok()
        || !host.contains('.')
        || [".lan", ".local"].iter().any(|end| host.ends_with(end))
}

async fn status(State(shared): State<Shared>) -> Response {
    let report = shared.service.report(shared.board.status());
    Json(report).into_response()
}

async fn follow(
    upgrade: WebSocketUpgrade,
    headers: HeaderMap,
    State(shared): State<Shared>,
) -> Response {
    // Under which name: that is how it is seen whether the page works from the internet.
    info!(host = ?headers.get(header::HOST), "a page follows the state");
    upgrade.on_upgrade(|socket| push(socket, shared))
}

async fn follow_live(upgrade: WebSocketUpgrade, State(shared): State<Shared>) -> Response {
    let shown = shared.board.watch();
    upgrade.on_upgrade(|socket| push_live(socket, shown))
}

async fn listen(upgrade: WebSocketUpgrade, State(shared): State<Shared>) -> Response {
    upgrade.on_upgrade(|socket| hall::play(socket, shared.board))
}

/// What goes to the wall now, small, as a JPEG. The page asks again and again: one that is hidden or
/// on a slow line asks less, and nothing waits for it.
async fn picture(State(shared): State<Shared>) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    match glimpse::now(shared.board).await {
        Some(jpeg) => (headers, jpeg).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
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

/// The same as `GET /api/status`, every second and when something changes on the wall or in the lights: whoever
/// tapped wants to see it at once.
async fn push(mut socket: WebSocket, shared: Shared) {
    let mut tick = tokio::time::interval(EVERY);
    let mut wall = shared.board.wall.page();
    let mut lights = shared.board.lights.page();
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            changed = wall.changed() => if changed.is_err() { return },
            changed = lights.changed() => if changed.is_err() { return },
            // A page says nothing, but its goodbye and its pings arrive here.
            message = socket.recv() => match message {
                Some(Ok(_)) => continue,
                _ => return,
            },
        }
        let report = shared.service.report(shared.board.status());
        if !say(&mut socket, Some(&report)).await {
            return;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_name_is_told_from_one_of_the_site() {
        for near in [
            "songs",
            "SONGS.lan",
            "songs.lan.",
            "songs.local",
            "10.0.0.7",
            "[::1]",
        ] {
            assert!(is_near(near), "{near}");
        }
        for far in [
            "songs.example.com",
            "lan.example",
            "songs.lan.example.com",
            "10.0.0.7.example",
        ] {
            assert!(!is_near(far), "{far}");
        }
    }
}
