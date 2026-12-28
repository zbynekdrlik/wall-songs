//! What the pages for preparation ask: which songs there are, one song with its phrases, how a
//! phrase would be with a change, and to save it. The page gets facts and sends changes; what a
//! song file means is known only here.
//!
//! A song is named by its number, and the file it belongs to is found by [`Bench`], so nothing
//! from outside leads out of the folder `songs`. A change has to say that it is JSON, which no
//! other web site can do from the browser of somebody here.

mod heard;
mod ideas;
pub mod looks;
mod sung;

use crate::backcloth::Band;
use crate::bench::{Behind, Bench, Film, OFF, Phrase, Stretch, alone, parse};
use crate::board::Board;
use crate::change::{self, apply, track};
use crate::choices::Choose;
use crate::event::Desk;
use crate::first::{self, First};
use crate::input::{Arrived, Inlet, Input, Tap};
use crate::library::{Library, Listed};
use crate::show;
use crate::sung::{Clips, clips};
use crate::takes::{self, Played};
use crate::texts::{BPM, key_of};
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tracing::info;
use ws_api::prepare::course::{self, Known};
use ws_api::prepare::ideas::{SILENT, Silent};
use ws_api::prepare::takes::{LACK, Lack, Takes};
use ws_api::prepare::{
    self as api, Alone, Begin, Draft, ELSEWHERE, Feel, File, Kind, Lit, Looked, Loops, Motion,
    Question, Shape, Songs, Spot, Used, film as names,
};
use ws_api::{ChosenBy, PowerState, Readiness};
use ws_model::{
    Background, Block, Blocks, Colour, Colours, Drawing, LedBy, Light, Over, SecondPlace, Song,
    Theme, Track, What,
};
use ws_rig::ableset::Passage;

/// Why something is not done.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// There is no such song.
    Missing(String),
    /// The file is not the one that is on the page: somebody else has written it.
    Stale,
    /// wall-songs is off: nothing is drawn.
    Off,
    /// The place that the question names cannot be heard.
    Unheard(Lack),
    /// The AI gives no drafts.
    Silent(Silent),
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
            Refused::Unheard(lack) => {
                let why = "there is no sound of this place";
                (StatusCode::UNPROCESSABLE_ENTITY, unheard(Some(lack)), why).into_response()
            }
            Refused::Silent(silent) => {
                let why = serde_json::to_string(&silent).ok();
                let why = why.map(|why| [(SILENT, why)]);
                (StatusCode::FAILED_DEPENDENCY, why, "there are no drafts").into_response()
            }
            Refused::Change(why) => {
                let text = why.to_string();
                // The page has words of its own for these.
                let spot = match why {
                    change::Refused::Elsewhere(track, number) => Some(Spot::Phrase(track, number)),
                    change::Refused::Backgrounds => Some(Spot::Backgrounds),
                    change::Refused::Course => Some(Spot::Course),
                    change::Refused::Parts => Some(Spot::Parts),
                    change::Refused::Look => Some(Spot::Look),
                    change::Refused::Wrong(_) => None,
                };
                let spot = spot.and_then(|spot| serde_json::to_string(&spot).ok());
                let elsewhere = spot.map(|spot| [(ELSEWHERE, spot)]);
                (StatusCode::UNPROCESSABLE_ENTITY, elsewhere, text).into_response()
            }
        }
    }
}

#[derive(Clone)]
struct Shared {
    board: Arc<Board>,
    bench: Arc<Bench>,
    inlet: Inlet,
    /// Held by whoever waits for the AI.
    asking: Arc<tokio::sync::Mutex<()>>,
}

/// `inlet` gets what is taken back of the choices of the operator.
pub fn router(board: Arc<Board>, bench: Arc<Bench>, inlet: Inlet) -> Router {
    Router::new()
        .route("/api/prepare/songs", get(songs))
        .route(
            "/api/prepare/songs/{number}",
            get(song).put(save).post(begin),
        )
        .route("/api/prepare/songs/{number}/look", post(look))
        .route("/api/prepare/songs/{number}/film", post(film))
        .route("/api/prepare/songs/{number}/takes", get(takes))
        .route("/api/prepare/songs/{number}/sound", post(sound))
        .route("/api/prepare/songs/{number}/course", get(course))
        .route("/api/prepare/songs/{number}/heard", get(heard::heard))
        .route("/api/prepare/songs/{number}/words", get(words))
        .route("/api/prepare/songs/{number}/stretch", post(stretch))
        .route(
            "/api/prepare/songs/{number}/sung",
            get(sung::state).post(sung::begin).delete(sung::end),
        )
        .route("/api/prepare/songs/{number}/ideas", post(ideas::ideas))
        .route("/api/prepare/film", post(film_behind))
        .route("/api/prepare/loops", get(loops))
        .route("/api/prepare/loops/{name}", get(small))
        .route("/api/prepare/drawings/{name}", get(drawing))
        .merge(looks::router())
        .with_state(Shared {
            board,
            bench,
            inlet,
            asking: Arc::default(),
        })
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
    let off = shared.board.state() == PowerState::Off;
    let songs = shared.board.event(|desk| Songs {
        off,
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

/// Nothing when somebody has asked for a newer film meanwhile. Where the sound of the place that
/// the question names cannot be heard, a drum is made up, and the answer says why.
async fn film(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Query(Turn { wait }): Query<Turn>,
    Json(question): Json<Question>,
) -> Result<Response, Refused> {
    // The turn is taken at once: a film that is being drawn ends now.
    let turn = shared.bench.turn(wait);
    let film = work(shared.bench, move |bench| {
        let (text, played) = asked(bench, number, &question, || bench.is_newest(turn))?;
        let phrase = Phrase {
            song: number,
            draft: Some(text),
            track: track(question.track),
            number: question.number,
            beat: None,
            behind: Behind::Lights(lights(&question.behind)?),
        };
        let lack = played.as_ref().and_then(|played| played.as_ref().err());
        let lack = lack.copied();
        let played = played.and_then(Result::ok);
        let film = bench.film(&phrase, played.as_ref(), question.whole, turn)?;
        Ok((film, lack))
    });
    let (film, lack) = film.await?;
    Ok((unheard(lack), sheet(film)).into_response())
}

/// The text of the song with the changes of a question, and how its phrase was played at the
/// place that the question names, unless nobody waits for that any more.
fn asked(
    bench: &Bench,
    number: u16,
    question: &Question,
    wanted: impl Fn() -> bool,
) -> Result<(String, Option<Result<Played, Lack>>), Refused> {
    let library = bench.open()?.1;
    let text = changed(bench, &library, number, &question.draft)?;
    let Some(at) = question.take else {
        return Ok((text, None));
    };
    let song = parse(&text)?;
    let track = track(question.track);
    let phrase = &song.track(track)[show::place(&song, track, question.number)?];
    let takes = bench.takes();
    let played = takes.hear(&library, &song, (track, phrase), at, wanted);
    Ok((text, played.transpose()))
}

fn unheard(lack: Option<Lack>) -> Option<[(&'static str, String); 1]> {
    let lack = serde_json::to_string(&lack?).ok()?;
    Some([(LACK, lack)])
}

async fn takes(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Query(Which { before }): Query<Which>,
) -> Result<Json<Takes>, Refused> {
    let takes = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let mut text = saved(bench, &library, number)?;
        if before {
            text = bench.read_of(&library, number, 1)?;
        }
        let song = parse(&text)?;
        Ok(bench.takes().list(&library, &song))
    });
    Ok(Json(takes.await?))
}

/// What is known of the whole song: its passages, and how it was played last.
async fn course(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
) -> Result<Json<Known>, Refused> {
    let passages = |desk: &mut Desk| desk.passages(number).map(<[_]>::to_vec);
    let passages = shared.board.event(passages).unwrap_or_default().into_iter();
    let passages = passages.map(|Passage { name, beat, .. }| course::Passage { name, beat });
    let passages = passages.collect();
    let heard = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let song = parse(&saved(bench, &library, number)?)?;
        Ok((bench.takes().course(&song), bench.network().is_some()))
    });
    let (heard, listens) = heard.await?;
    Ok(Json(Known {
        passages,
        heard,
        listens,
    }))
}

/// The sung words of the saved song, for the band's set.
async fn words(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
) -> Result<Json<Clips>, Refused> {
    let clips = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let mut song = parse(&saved(bench, &library, number)?)?;
        library.time(&mut song);
        Ok(clips(&song))
    });
    clips.await.map(Json)
}

/// Whoever asked is still there. Somebody who goes to another place of a song leaves a question
/// behind, and the graphics card must not draw for nobody.
struct Asker(Arc<AtomicBool>);

impl Drop for Asker {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Nothing when somebody has asked for a film meanwhile. It never ends the film of somebody else.
async fn stretch(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(asked): Json<api::Stretch>,
) -> Result<Response, Refused> {
    let turn = shared.bench.turn(true);
    let gone = Arc::new(AtomicBool::new(false));
    let _asker = Asker(gone.clone());
    let film = work(shared.bench, move |bench| {
        let wanted = || bench.is_newest(turn) && !gone.load(Ordering::Relaxed);
        if !wanted() {
            return Ok(None);
        }
        let library = bench.open()?.1;
        let api::Stretch {
            beat, count, rate, ..
        } = asked;
        let song = changed(bench, &library, number, &asked.draft)?;
        let playback = match asked.zero {
            Some(zero) => {
                let part = (beat, Stretch::seconds(count, rate.max(1)));
                let playback = bench.takes().playback(&parse(&song)?, zero, part);
                Some(playback.map_err(Refused::Unheard)?)
            }
            None => None,
        };
        let stretch = Stretch {
            song,
            beat,
            count,
            rate,
            playback,
        };
        Ok(bench.stretch(&stretch, wanted)?)
    });
    Ok(sheet(film.await?))
}

/// What the hall heard in the time of the film that the same question gives. It is the sound of
/// the band, so like a change it is only for whoever can say that the question is JSON: a player
/// on another web site cannot.
async fn sound(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(question): Json<Question>,
) -> Result<Response, Refused> {
    let wav = work(shared.bench, move |bench| {
        let (_, played) = asked(bench, number, &question, || true)?;
        let played = played.ok_or("the question names no place of a recording".to_string())?;
        Ok(played.map_err(Refused::Unheard)?.wav()?)
    });
    Ok(wave(wav.await?))
}

fn wave(wav: Vec<u8>) -> Response {
    let kind = [
        (header::CONTENT_TYPE, "audio/wav"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (kind, wav).into_response()
}

/// The film of a background that need not be in any song.
async fn film_behind(
    State(shared): State<Shared>,
    Query(Turn { wait }): Query<Turn>,
    Json(alone): Json<Alone>,
) -> Result<Response, Refused> {
    let turn = shared.bench.turn(wait);
    let film = work(shared.bench, move |bench| {
        let bpm = alone.bpm;
        if !(bpm.is_finite() && bpm > 0.0) {
            return Err(format!("the tempo is {bpm} beats a minute").into());
        }
        let colours = colours(&alone.colours)?;
        let band = Band { bpm, colours };
        Ok(bench.film_behind(&lights(&alone.loops)?, band, alone.whole, turn)?)
    });
    Ok(sheet(film.await?))
}

fn colours(named: &api::Colours) -> Result<Colours, Refused> {
    let colour = |text: &str| Colour::try_from(text.to_string()).map_err(|e| e.to_string());
    Ok(Colours {
        light: colour(&named.light)?,
        second: colour(&named.second)?,
        letters: colour(&named.letters)?,
    })
}

/// Lights as the page wants to see them; none at all is black.
fn lights(lights: &[Lit]) -> Result<Vec<Light>, Refused> {
    let one = Background {
        number: 1,
        loops: change::lights(lights)?,
        lights: None,
    };
    match one.problem().filter(|_| !one.loops.is_empty()) {
        Some(why) => Err(why.into()),
        None => Ok(one.loops),
    }
}

async fn loops(State(shared): State<Shared>) -> Json<Loops> {
    Json(shared.bench.films().loops())
}

/// The small picture of a loop. The page asks for it with the version of the file, so the browser
/// can keep it as long as it likes.
async fn small(State(shared): State<Shared>, Path(name): Path<String>) -> Response {
    let seen = shared.bench.films().seen(&name);
    match seen.as_deref() {
        Some(Ok(seen)) => jpeg(seen.jpeg.clone()),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn jpeg(jpeg: Vec<u8>) -> Response {
    let kind = [
        (header::CONTENT_TYPE, "image/jpeg"),
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
    ];
    (kind, jpeg).into_response()
}

/// The small picture of a drawing in the colours of a song. The page asks for it with its own
/// version: another one can draw it in another way.
async fn drawing(
    State(shared): State<Shared>,
    Path(name): Path<String>,
    Query(named): Query<api::Colours>,
) -> Result<Response, Refused> {
    let Some(drawing) = Drawing::named(&name) else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let colours = colours(&named)?;
    let drawn = work(shared.bench, move |bench| {
        Ok(bench.drawing(drawing, colours)?)
    });
    Ok(jpeg(drawn.await?))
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

/// The first version of a song of the event. The page says from what, so that no other web site can
/// ask for it.
async fn begin(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Json(Begin::Slides): Json<Begin>,
) -> Result<(StatusCode, Json<api::Song>), Refused> {
    let known = shared.board.event(|desk| {
        let slides = desk.presentation(number)?.clone();
        let song = desk
            .told()
            .songs
            .iter()
            .find(|song| song.number == number)?;
        let first = First {
            number,
            title: song.title.clone(),
            bpm: song.bpm.unwrap_or(BPM),
            slides: slides.pages.iter().map(|page| page.text.clone()).collect(),
        };
        Some((slides, first))
    });
    let unknown = || format!("nobody knows slides of song {number} in the next event");
    let (slides, first) = known.ok_or_else(unknown)?;
    let song = key_of(&slides);
    let begun = work(shared.bench, move |bench| {
        let choices = bench.choices();
        let mut chosen = ChosenBy::Nobody;
        let written = bench.rewrite(|library| {
            let saved = library.path_of(number);
            let saved = saved
                .map(|_| bench.read_of(library, number, 0))
                .transpose()?;
            let (motion, by) = library.moves_of(&choices, &slides);
            chosen = by;
            first::text(saved.as_deref(), &first, motion)?.ok_or(Refused::Stale)
        })?;
        info!(?written, ?chosen, "a song was begun from its slides");
        Ok((told(bench, number, false)?, chosen))
    });
    let (begun, chosen) = begun.await?;
    // A type for this very song would go before its phrases. They have it in the file now.
    if chosen == ChosenBy::Song {
        let choose = Choose {
            song: Some(song),
            name: None,
        };
        (shared.inlet)(Arrived {
            at: Instant::now(),
            input: Input::Tap(Tap::Type(choose)),
        });
    }
    Ok((StatusCode::CREATED, Json(begun)))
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
    let mut text = apply(&text, library.theme(), &draft.changes)?;
    if let Some(backgrounds) = &draft.backgrounds {
        if draft.course.is_some() {
            // The course that is still there can name one that goes now.
            let mut before = takes::steps(&parse(&text)?.course);
            let stays = |number| backgrounds.iter().any(|one| one.number == number);
            before.background.retain(|(_, number)| stays(*number));
            text = change::course(&text, &before)?;
        }
        text = change::backgrounds(&text, backgrounds)?;
    }
    if let Some(parts) = &draft.parts {
        // The page has their places by the band's set, so the file gets the others like that too.
        let mut song = parse(&text)?;
        if draft.course.is_none() && library.time(&mut song).is_some() {
            text = change::course(&text, &takes::steps(&song.course))?;
        }
        text = change::parts(&text, parts)?;
    }
    if let Some(course) = &draft.course {
        text = change::course(&text, course)?;
    }
    if let Some(look) = &draft.look {
        text = change::style::song(&text, library.theme(), look, draft.seen.as_ref())?;
    }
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
    let mut song = parse(&if before { older? } else { text })?;
    let by_set = library.time(&mut song);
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
                sung: phrase.sung.clone(),
                usual: phrase.motion.is_none(),
                motion: motion(&song, theme, phrase),
                shape: shape(&song, theme, of, place)?,
                own: change::style::named(&phrase.lock.sets()),
            });
        }
    }
    let fonts = looks::fonts(&library, std::slice::from_ref(&song));
    let known = song.library(theme);
    let motions = known.all().map(|(name, one)| Motion {
        name: name.into(),
        label: or(&one.label, name),
        about: or(&one.says, &one.about),
        feel: one.feel.map(|feel| match feel {
            ws_model::Feel::Calm => Feel::Calm,
            ws_model::Feel::Joyful => Feel::Joyful,
            ws_model::Feel::Strong => Feel::Strong,
            ws_model::Feel::Hard => Feel::Hard,
        }),
        kind: known.kind(name).map(kind),
        sung: one.is_sung(),
    });
    Ok(api::Song {
        number: song.number,
        title: song.title.clone(),
        bpm: song.bpm,
        version,
        has_before,
        phrases,
        motions: motions.collect(),
        backgrounds: backgrounds(&song),
        course: takes::steps(&song.course),
        by_set,
        parts: change::parts_of(&song),
        by_slides: song.led_by == LedBy::Presenter,
        second_below: song.second_place == SecondPlace::Below,
        look: change::style::own(theme, &song),
        event: change::style::told(theme),
        fonts,
        ideas: bench.ai().is_some(),
    })
}

fn backgrounds(song: &Song) -> Vec<api::Background> {
    let lit = |one: &Light| Lit {
        what: match &one.what {
            What::File(file) => api::What::File(file.clone()),
            What::Live(drawing) => api::What::Live(drawing.name().into()),
        },
        over: match one.over {
            Over::Add => api::Over::Add,
            Over::Screen => api::Over::Screen,
        },
        strength: one.strength,
        pulse: one.pulse,
    };
    let all = song.background.iter().map(|one| api::Background {
        number: one.number,
        loops: one.loops.iter().map(lit).collect(),
        lights: one.lights.clone(),
    });
    all.collect()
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
    change::used(song.uses(theme, phrase, None), song.bpm)
}

fn shape(song: &Song, theme: &Theme, track: Track, place: usize) -> Result<Shape, String> {
    let blocks = song.blocks(theme, track, place);
    let blocks = blocks.map_err(|e| e.to_string())?;
    let Blocks {
        length,
        named,
        dark,
        own,
    } = blocks;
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
        dark,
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
