//! The texts of a song timed by its recording: see [`crate::sung`].

use super::{Refused, Shared, parse, saved, work};
use crate::sung::{Place, Question, lines, timed};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Json;
use tracing::warn;
use ws_api::prepare::sung::{Ask, Sung, Why};

pub async fn begin(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(ask): Json<Ask>,
) -> Result<Json<Sung>, Refused> {
    let board = shared.board;
    let state = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let song = parse(&saved(bench, &library, number)?)?;
        let Some(network) = bench.network() else {
            return Ok(Sung::Failed(Why::Network));
        };
        let sounding = bench.takes().sounding(&song, ask.zero);
        let sounding = sounding.map_err(Refused::Unheard)?;
        let (places, lines): (Vec<Place>, Vec<_>) =
            lines(&song, &ask.course, &sounding).into_iter().unzip();
        if lines.is_empty() {
            return Ok(Sung::Failed(Why::Texts));
        }
        let cuts = sounding.cuts.iter();
        let question = Question {
            network,
            sound: cuts
                .map(|cut| (cut.file.clone(), cut.from, cut.to))
                .collect(),
            lines,
        };
        let course = ask.course.clone();
        let then = move |found: Vec<_>| {
            let sung: Vec<_> = places.into_iter().zip(found).collect();
            timed(&course, &sung, &sounding)
        };
        let program = std::env::current_exe().map_err(|e| e.to_string())?;
        let begun = board.singing.begin(&program, number, (ask, question), then);
        Ok(begun.unwrap_or_else(|why| {
            warn!(song = number, why, "nobody can listen to a song");
            Sung::Failed(Why::Broken)
        }))
    });
    Ok(Json(state.await?))
}

pub async fn state(State(shared): State<Shared>, Path(number): Path<u16>) -> Json<Option<Sung>> {
    Json(shared.board.singing.state(number))
}

pub async fn end(State(shared): State<Shared>, Path(number): Path<u16>) -> StatusCode {
    shared.board.singing.end(number);
    StatusCode::NO_CONTENT
}
