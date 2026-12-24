//! What every service of the rig can be asked besides its status (dcontroller,
//! `docs/rig-service-contract.md`, version 2): its settings with their schema and what can be
//! chosen, and to be off or on. An error is `{"error": "<key> ..."}`.
//!
//! There is no login, like everywhere in the network of the site. But any page of the internet
//! could be led here in the browser of somebody there, so a page can do no more than turn it on.
//! Browsers say where a page comes from (`Origin`), programs do not.

use crate::config::Config;
use crate::settings;
use crate::switch::{Refused, Switch};
use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, put};
use rig_service::{PowerState, etag, state_from_json};
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::task::spawn_blocking;
use tracing::{info, warn};
use ws_midi::{Inputs, System};
use ws_wire::recording;

const JSON: (header::HeaderName, &str) = (header::CONTENT_TYPE, "application/json");

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        let (status, why) = match self {
            Refused::Busy => (StatusCode::CONFLICT, "another change is being made".into()),
            Refused::Blind => {
                let why = "If-Match is missing: the ETag of the configuration that was read";
                (StatusCode::PRECONDITION_REQUIRED, why.into())
            }
            Refused::Stale => {
                let why = "the configuration has changed since it was read";
                (StatusCode::PRECONDITION_FAILED, why.into())
            }
            Refused::Wrong(why) => (StatusCode::BAD_REQUEST, why),
            Refused::Failed(why) => (StatusCode::INTERNAL_SERVER_ERROR, why),
            Refused::Page => {
                let why = "a page can only turn it on, the rest is for programs";
                (StatusCode::FORBIDDEN, why.into())
            }
        };
        (status, Json(json!({ "error": why }))).into_response()
    }
}

pub fn router(switch: Arc<Switch>) -> Router {
    Router::new()
        .route("/api/state", put(turn))
        .route("/api/recording", put(record))
        .route("/api/config", get(config).put(configure))
        .route("/api/schema", get(async || ([JSON], settings::SCHEMA)))
        .route("/api/sources", get(sources))
        .with_state(switch)
}

fn is_page(headers: &HeaderMap) -> bool {
    headers.contains_key(header::ORIGIN)
}

/// The status after the change.
async fn turn(
    State(switch): State<Arc<Switch>>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let to = state_from_json(&String::from_utf8_lossy(&body));
    let done = match to {
        Ok(PowerState::Off) if is_page(&headers) => Err(Refused::Page),
        Ok(to) => switch.turn(to, from).await,
        Err(why) => Err(Refused::Wrong(why)),
    };
    done.inspect_err(|why| warn!(?why, %from, "the switch is refused"))?;
    Ok((StatusCode::ACCEPTED, Json(switch.report())).into_response())
}

/// For how long the real sound of the songs is recorded from now on.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    /// 0 ends it.
    minutes: u64,
}

/// Nobody forgets a recording for longer than this.
const LONGEST: u64 = 12 * 60;

/// The status shows a second later how it goes.
async fn record(
    State(switch): State<Arc<Switch>>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let done = match serde_json::from_slice(&body) {
        _ if is_page(&headers) => Err(Refused::Page),
        Ok(Record { minutes }) if minutes <= LONGEST => {
            let recorded = spawn_blocking(move || wish(switch.root(), minutes, from)).await;
            recorded.unwrap_or_else(|e| Err(Refused::Failed(e.to_string())))
        }
        Ok(_) => Err(Refused::Wrong(format!("minutes: at most {LONGEST}"))),
        Err(e) => Err(Refused::Wrong(format!("what to record: {e}"))),
    };
    let until = done.inspect_err(|why| warn!(?why, %from, "the recording is refused"))?;
    Ok((StatusCode::ACCEPTED, Json(json!({ "until": until }))).into_response())
}

/// Writes down for the ears until when they record. Returns it in seconds since 1970.
fn wish(root: &Path, minutes: u64, from: SocketAddr) -> Result<u64, Refused> {
    let (_, config) = Config::written(root).map_err(Refused::Failed)?;
    if !config.sound.is_some_and(|sound| !sound.record.is_empty()) {
        let why = "the configuration has no channels for it: `record` in [sound]";
        return Err(Refused::Wrong(why.into()));
    }
    let until = SystemTime::now() + Duration::from_secs(60 * minutes);
    recording::write(root, until).map_err(Refused::Failed)?;
    info!(minutes, %from, "the sound of the songs is recorded");
    let since = until.duration_since(SystemTime::UNIX_EPOCH);
    since
        .map(|since| since.as_secs())
        .map_err(|e| Refused::Failed(e.to_string()))
}

async fn config(State(switch): State<Arc<Switch>>) -> Result<Response, Refused> {
    let read = move || {
        let (_, config) = Config::written(switch.root())?;
        settings::told(&config)
    };
    let told = spawn_blocking(read).await.map_err(|e| e.to_string());
    Ok(tagged(told.flatten().map_err(Refused::Failed)?))
}

async fn configure(
    State(switch): State<Arc<Switch>>,
    ConnectInfo(from): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, Refused> {
    let is_for = headers.get(header::IF_MATCH);
    let is_for = is_for.map(|tag| String::from_utf8_lossy(tag.as_bytes()).into_owned());
    let done = match serde_json::from_slice(&body) {
        _ if is_page(&headers) => Err(Refused::Page),
        Ok(body) => switch.configure(body, is_for, from).await,
        Err(e) => Err(Refused::Wrong(format!("the configuration is no JSON: {e}"))),
    };
    let told = done.inspect_err(|why| warn!(?why, %from, "the configuration is refused"))?;
    Ok(tagged(told))
}

/// The configuration with the tag that a change of it has to name.
fn tagged(told: String) -> Response {
    ([JSON, (header::ETAG, &etag(&told))], told).into_response()
}

async fn sources(State(switch): State<Arc<Switch>>) -> Result<Response, Refused> {
    let read = move || settings::sources(switch.root(), System.names());
    let sources = spawn_blocking(read).await;
    let sources = sources.map_err(|e| Refused::Failed(e.to_string()))?;
    Ok(Json(sources).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn every_refusal_has_its_number_and_its_reason() {
        for (refused, number, reason) in [
            (Refused::Busy, 409, "another change"),
            (Refused::Blind, 428, "If-Match"),
            (Refused::Stale, 412, "has changed"),
            (Refused::Wrong("fps: x".into()), 400, "fps: x"),
            (Refused::Failed("disk".into()), 500, "disk"),
            (Refused::Page, 403, "only turn it on"),
        ] {
            let answer = refused.into_response();
            assert_eq!(answer.status().as_u16(), number);
            let body = axum::body::to_bytes(answer.into_body(), 1_000).await;
            let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
            assert!(body["error"].as_str().unwrap().contains(reason), "{body}");
        }
    }
}
