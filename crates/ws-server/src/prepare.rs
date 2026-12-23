//! What the pages for preparation ask: which songs there are, one song with its phrases, how a
//! phrase would be with a change, and to save it. The page gets facts and sends changes; what a
//! song file means is known only here.
//!
//! A song is named by its number, and the file it belongs to is found by [`Bench`], so nothing
//! from outside leads out of the folder `songs`. A change has to say that it is JSON, which no
//! other web site can do from the browser of somebody here.

use crate::bench::{Bench, Film, OFF, Phrase, alone, parse};
use crate::board::Board;
use crate::change::{self, apply, track};
use crate::library::{Library, Listed};
use crate::show;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;
use tracing::info;
use ws_api::Readiness;
use ws_api::prepare::{
    self as api, Draft, ELSEWHERE, Feel, File, Kind, Looked, Motion, Question, Shape, Songs, Used,
    film as names,
};
use ws_model::{Block, Blocks, Song, Theme, Track};

/// Why something is not done.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// There is no such song.
    Missing(String),
    /// The file is not the one that is on the page: somebody else has written it.
    Stale,
    /// wall-songs is off: nothing is drawn.
    Off,
    Change(change::Refused),
}

impl From<String> for Refused {
    fn from(why: String) -> Refused {
        match why == OFF {
            true => Refused::Off,
            false => Refused::Change(why.into()),
        }
    }
}

impl From<change::Refused> for Refused {
    fn from(why: change::Refused) -> Refused {
        Refused::Change(why)
    }
}

impl IntoResponse for Refused {
    fn into_response(self) -> Response {
        info!(why = ?self, "the page for preparation is refused");
        match self {
            Refused::Missing(why) => (StatusCode::NOT_FOUND, why).into_response(),
            Refused::Stale => (StatusCode::CONFLICT, "the file has changed since").into_response(),
            Refused::Off => (StatusCode::SERVICE_UNAVAILABLE, OFF).into_response(),
            Refused::Change(why) => {
                let text = why.to_string();
                // The page has words of its own for this one.
                let elsewhere = match why {
                    change::Refused::Elsewhere(track, number) => {
                        let phrase = serde_json::to_string(&(track, number)).ok();
                        phrase.map(|phrase| [(ELSEWHERE, phrase)])
                    }
                    change::Refused::Wrong(_) => None,
                };
                (StatusCode::UNPROCESSABLE_ENTITY, elsewhere, text).into_response()
            }
        }
    }
}

#[derive(Clone)]
struct Shared {
    board: Arc<Board>,
    bench: Arc<Bench>,
}

pub fn router(board: Arc<Board>, bench: Arc<Bench>) -> Router {
    Router::new()
        .route("/api/prepare/songs", get(songs))
        .route("/api/prepare/songs/{number}", get(song).put(save))
        .route("/api/prepare/songs/{number}/look", post(look))
        .route("/api/prepare/songs/{number}/film", post(film))
        .with_state(Shared { board, bench })
}

/// Files and the graphics card take their time: not on the threads of the page.
async fn work<T: Send + 'static>(
    bench: Arc<Bench>,
    work: impl FnOnce(&Bench) -> Result<T, Refused> + Send + 'static,
) -> Result<T, Refused> {
    let done = tokio::task::spawn_blocking(move || work(&bench)).await;
    done.map_err(|e| e.to_string())?
}

async fn songs(State(shared): State<Shared>) -> Result<Json<Songs>, Refused> {
    let listed = work(shared.bench, |bench| Ok(bench.list()?)).await?;
    let songs = shared.board.event(|desk| Songs {
        event: desk.told().clone(),
        files: files(listed, |number| desk.readiness(number)),
    });
    Ok(Json(songs))
}

#[derive(Deserialize)]
struct Which {
    /// The version before the one that is there.
    #[serde(default)]
    before: bool,
}

async fn song(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Query(Which { before }): Query<Which>,
) -> Result<Json<api::Song>, Refused> {
    let song = work(shared.bench, move |bench| told(bench, number, before));
    Ok(Json(song.await?))
}

async fn look(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(question): Json<Question>,
) -> Result<Json<Looked>, Refused> {
    let looked = work(shared.bench, move |bench| looked(bench, number, &question));
    Ok(Json(looked.await?))
}

#[derive(Deserialize)]
struct Turn {
    /// The film that is being drawn may be finished first.
    #[serde(default)]
    wait: bool,
}

/// Nothing when somebody has asked for a newer film meanwhile.
async fn film(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Query(Turn { wait }): Query<Turn>,
    Json(question): Json<Question>,
) -> Result<Response, Refused> {
    // The turn is taken at once: a film that is being drawn ends now.
    let turn = shared.bench.turn(wait);
    let film = work(shared.bench, move |bench| {
        let text = changed(bench, &bench.open()?.1, number, &question.draft)?;
        let phrase = Phrase {
            song: number,
            draft: Some(text),
            track: track(question.track),
            number: question.number,
            beat: None,
        };
        Ok(bench.film(&phrase, turn)?)
    });
    Ok(sheet(film.await?))
}

async fn save(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(draft): Json<Draft>,
) -> Result<Json<api::Song>, Refused> {
    let saved = work(shared.bench, move |bench| {
        let written = bench.rewrite(|library| changed(bench, library, number, &draft))?;
        info!(?written, "a song was changed by hand");
        told(bench, number, false)
    });
    Ok(Json(saved.await?))
}

fn sheet(film: Option<Film>) -> Response {
    let Some(film) = film else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let [width, height] = film.size;
    let facts = [
        (names::COUNT, film.count),
        (names::COLUMNS, film.columns),
        (names::WIDTH, width),
        (names::HEIGHT, height),
        (names::RATE, film.rate),
    ];
    let facts = facts.map(|(name, value)| (HeaderName::from_static(name), value.to_string()));
    let kind = [
        (header::CONTENT_TYPE, "image/jpeg"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (facts, kind, film.jpeg).into_response()
}

/// The song files that say which song they are, each song once.
fn files(listed: Vec<Listed>, readiness: impl Fn(u16) -> Readiness) -> Vec<File> {
    let mut files: Vec<File> = Vec::new();
    for one in listed {
        let Some(number) = one.number else { continue };
        match files.iter_mut().find(|file| file.number == number) {
            // The one that can be read counts, as it does for the notes.
            Some(file) if file.title.is_none() => file.title = one.title,
            Some(_) => {}
            None => files.push(File {
                number,
                title: one.title,
                readiness: readiness(number),
            }),
        }
    }
    files.sort_by_key(|file| file.number);
    files
}

/// Another text is another version.
fn version(text: &str) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(text.as_bytes());
    format!("{:016x}", hasher.finish())
}

/// The text of a song file with changes.
fn changed(
    bench: &Bench,
    library: &Library,
    number: u16,
    draft: &Draft,
) -> Result<String, Refused> {
    let mut text = saved(bench, library, number)?;
    if version(&text) != draft.version {
        return Err(Refused::Stale);
    }
    if draft.before {
        text = bench.read_of(library, number, 1)?;
    }
    let text = apply(&text, library.theme(), &draft.changes)?;
    if parse(&text)?.number != number {
        return Err(format!("this is not song {number}").into());
    }
    Ok(text)
}

fn saved(bench: &Bench, library: &Library, number: u16) -> Result<String, Refused> {
    if library.path_of(number).is_none() {
        return Err(Refused::Missing(format!(
            "there is no file of song {number}"
        )));
    }
    Ok(bench.read_of(library, number, 0)?)
}

/// A song as the page shows it; with `before` the version before the one that is saved.
fn told(bench: &Bench, number: u16, before: bool) -> Result<api::Song, Refused> {
    let library = bench.open()?.1;
    let text = saved(bench, &library, number)?;
    let version = version(&text);
    let older = bench.read_of(&library, number, 1);
    let has_before = older.is_ok();
    let song = parse(&if before { older? } else { text })?;
    let theme = library.theme();
    let mut phrases = Vec::new();
    for (of, named) in [
        (Track::Main, api::Track::Main),
        (Track::Second, api::Track::Second),
    ] {
        for (place, phrase) in song.track(of).iter().enumerate() {
            phrases.push(api::Phrase {
                track: named,
                number: phrase.number,
                text: phrase.text.clone(),
                beats: phrase.beats,
                usual: phrase.motion.is_none(),
                motion: motion(&song, theme, phrase),
                shape: shape(&song, theme, of, place)?,
            });
        }
    }
    let library = song.library(theme);
    let motions = library.all().map(|(name, one)| Motion {
        name: name.into(),
        label: or(&one.label, name),
        about: or(&one.says, &one.about),
        feel: one.feel.map(|feel| match feel {
            ws_model::Feel::Calm => Feel::Calm,
            ws_model::Feel::Joyful => Feel::Joyful,
            ws_model::Feel::Strong => Feel::Strong,
            ws_model::Feel::Hard => Feel::Hard,
        }),
        kind: library.kind(name).map(kind),
    });
    Ok(api::Song {
        number: song.number,
        title: song.title.clone(),
        bpm: song.bpm,
        version,
        has_before,
        phrases,
        motions: motions.collect(),
    })
}

/// The text, or the other one when it is empty.
fn or(text: &str, other: &str) -> String {
    (if text.is_empty() { other } else { text }).into()
}

fn kind(kind: ws_model::Kind) -> Kind {
    match kind {
        ws_model::Kind::Comes => Kind::Comes,
        ws_model::Kind::Lasts => Kind::Lasts,
        ws_model::Kind::Leaves => Kind::Leaves,
    }
}

fn motion(song: &Song, theme: &Theme, phrase: &ws_model::Phrase) -> Vec<Used> {
    let uses = song.uses(theme, phrase, None).0.iter().enumerate();
    let used = uses.map(|(was, used)| Used {
        was: Some(was),
        name: used.name.clone(),
        strength: used.strength,
        speed: used.speed,
        delay: used.delay.beats(song.bpm),
    });
    used.collect()
}

fn shape(song: &Song, theme: &Theme, track: Track, place: usize) -> Result<Shape, String> {
    let blocks = song.blocks(theme, track, place);
    let Blocks { length, named, own } = blocks.map_err(|e| e.to_string())?;
    let beats = |seconds: f64| seconds * song.bpm / 60.0;
    let block = |block: Block| api::Block {
        from: beats(block.from),
        to: beats(block.to),
        kind: kind(block.kind),
        shifts: block.shifts,
    };
    Ok(Shape {
        length: beats(length),
        blocks: named.into_iter().map(|one| one.map(block)).collect(),
        own: own.map(block),
    })
}

/// A phrase as it would be.
fn looked(bench: &Bench, number: u16, question: &Question) -> Result<Looked, Refused> {
    let library = bench.open()?.1;
    let song = parse(&changed(bench, &library, number, &question.draft)?)?;
    let track = track(question.track);
    let place = show::place(&song, track, question.number)?;
    let shape = shape(&song, library.theme(), track, place)?;
    let notes = library.check(alone(song, track, place))?.notes;
    info!(
        song = number,
        phrase = question.number,
        ?notes,
        "a phrase was looked at"
    );
    Ok(Looked { shape, notes })
}

#[cfg(test)]
mod tests;
