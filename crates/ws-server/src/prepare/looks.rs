//! The page for the style of the event: what it is, which songs say something else, how they would
//! look with another one, and to save it. The tools for an AI use the same.

use super::{Refused, Shared, Turn, Which, sheet, version, work};
use crate::bench::{Bench, Film};
use crate::board::Board;
use crate::change::{self, track};
use crate::library::Library;
use crate::texts::song_of;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hasher};
use tracing::info;
use ws_api::prepare::{
    EventStyle, Font, POSTERS, Poster, Posters, StyleDraft, Styled, Track as Named,
};
use ws_model::{Phrase, Song, Theme, Track};
use ws_rig::presenter::Presentation;

/// Of a longer text there is not more to see.
const ENOUGH: usize = 16;

pub(super) fn router() -> Router<Shared> {
    Router::new()
        .route("/api/prepare/style", get(style).put(save))
        .route("/api/prepare/style/look", post(look))
        .route("/api/prepare/fonts/{file}", get(font))
}

/// A song of the event, with its slides when Presenter has some.
type Coming = (u16, Option<Presentation>);

/// The songs of the event in its order; none when nobody knows them.
pub fn coming(board: &Board) -> Vec<Coming> {
    board.event(|desk| {
        let songs = desk.told().songs.iter();
        let songs = songs.map(|song| (song.number, desk.presentation(song.number).cloned()));
        songs.collect()
    })
}

/// A song with the text that it brings to the wall: that of its file, or its slides.
fn song(library: &Library, number: u16, slides: Option<&Presentation>) -> Option<Song> {
    let file = library.written(number);
    match file.filter(|song| song.main.len() + song.second.len() > 0) {
        Some(song) => Some(song.clone()),
        None => {
            let motion = &library.theme().types[0].motion;
            let song = song_of(slides?, file, motion, &[], &[]);
            (!song.main.is_empty()).then_some(song)
        }
    }
}

/// The songs of the event, each once, or all files when there is no event.
fn songs(library: &Library, coming: &[Coming]) -> Vec<Song> {
    let mut seen = BTreeSet::new();
    let songs: Vec<Song> = coming
        .iter()
        .filter(|(number, _)| seen.insert(*number))
        .filter_map(|(number, slides)| song(library, *number, slides.as_ref()))
        .collect();
    if !songs.is_empty() {
        return songs;
    }
    let numbers: BTreeSet<u16> = library.list().iter().filter_map(|one| one.number).collect();
    let songs = numbers.into_iter();
    songs
        .filter_map(|number| song(library, number, None))
        .collect()
}

fn styled(song: &Song) -> Styled {
    let all = [(Named::Main, &song.main), (Named::Second, &song.second)];
    let all = all
        .into_iter()
        .flat_map(|(track, phrases)| phrases.iter().map(move |phrase| (track, phrase)));
    let all: Vec<(Named, &Phrase)> = all.collect();
    let mut own = song.style.sets();
    for (_, phrase) in &all {
        own.extend(phrase.lock.sets());
    }
    // The first of those that have enough letters to see.
    let best = |own: bool| {
        let such = all.iter().rev();
        let such = such.filter(|(_, phrase)| phrase.lock.sets().is_empty() != own);
        let best = such.max_by_key(|(_, phrase)| phrase.letter_count().min(ENOUGH));
        best.map(|(track, phrase)| (*track, phrase.number))
    };
    Styled {
        number: song.number,
        title: song.title.clone(),
        own: change::style::named(&own),
        shown: [false, true].into_iter().filter_map(best).collect(),
    }
}

/// The pictures that show a song.
pub fn posters(song: &Styled) -> impl Iterator<Item = Poster> {
    let phrases = song.shown.iter();
    phrases.map(|(track, phrase)| Poster {
        song: song.number,
        track: *track,
        phrase: *phrase,
    })
}

/// A name for the file of a font: another file has another one.
fn name(data: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    hasher.write(data);
    format!("{:016x}", hasher.finish())
}

pub(super) fn fonts(library: &Library, songs: &[Song]) -> Vec<Font> {
    let phrases = songs
        .iter()
        .flat_map(|song| song.main.iter().chain(&song.second));
    let text: String = phrases.map(|phrase| phrase.text.as_str()).collect();
    // A style can turn all letters into capitals.
    let text = text.clone() + &text.to_uppercase();
    let fonts = library.fonts();
    let offers = fonts.offers().into_iter().filter_map(|offer| {
        let face = fonts.find(&offer.family, offer.weight)?;
        Some(Font {
            file: name(fonts.data(offer.file)?),
            missing: face.missing(&text).into_iter().collect(),
            family: offer.family,
            weight: offer.weight,
        })
    });
    offers.collect()
}

/// The style of the event for the page; with `before` the version before the one that counts.
pub fn told(bench: &Bench, coming: &[Coming], before: bool) -> Result<EventStyle, String> {
    let library = bench.open()?.1;
    let version = version(library.theme_text());
    let older = bench.theme(&library, 1);
    let has_before = older.is_ok();
    let style = match before {
        true => change::style::told(&read(&older?)?),
        false => change::style::told(library.theme()),
    };
    let songs = songs(&library, coming);
    Ok(EventStyle {
        version,
        has_before,
        style,
        fonts: fonts(&library, &songs),
        songs: songs.iter().map(styled).collect(),
    })
}

fn read(text: &str) -> Result<Theme, String> {
    Theme::from_toml(text).map_err(|e| e.to_string())
}

/// How phrases look in a style. Nothing when somebody has asked for a newer film meanwhile.
pub fn drawn(
    bench: &Bench,
    coming: &[Coming],
    theme: impl FnOnce(&Theme) -> Result<Theme, String>,
    phrases: &[Poster],
    turn: u64,
) -> Result<Option<Film>, String> {
    // Each of them takes the memory of its song.
    if phrases.is_empty() || phrases.len() > POSTERS {
        return Err(format!("{} pictures: 1 to {POSTERS}", phrases.len()));
    }
    let library = bench.open()?.1;
    let phrases = phrases.iter().map(|one| {
        let slides = coming.iter().find(|(number, _)| *number == one.song);
        let song = song(
            &library,
            one.song,
            slides.and_then(|(_, slides)| slides.as_ref()),
        );
        let song = song.ok_or_else(|| format!("song {} has no text", one.song))?;
        let track: Track = track(one.track);
        let place = crate::show::place(&song, track, one.phrase)?;
        Ok((song, track, place))
    });
    let phrases = phrases.collect::<Result<Vec<_>, String>>()?;
    let theme = theme(library.theme())?;
    bench.posters(&library.with_theme(theme), phrases, turn)
}

async fn style(
    State(shared): State<Shared>,
    Query(Which { before }): Query<Which>,
) -> Result<Json<EventStyle>, Refused> {
    let coming = coming(&shared.board);
    let told = work(shared.bench, move |bench| Ok(told(bench, &coming, before)?));
    Ok(Json(told.await?))
}

async fn look(
    State(shared): State<Shared>,
    Query(Turn { wait }): Query<Turn>,
    Json(Posters { style, phrases }): Json<Posters>,
) -> Result<Response, Refused> {
    let turn = shared.bench.turn(wait);
    let coming = coming(&shared.board);
    let film = work(shared.bench, move |bench| {
        let theme = |theme: &Theme| change::style::with(theme, &style);
        Ok(drawn(bench, &coming, theme, &phrases, turn)?)
    });
    Ok(sheet(film.await?))
}

/// The style that was on the page may be the version before the one that counts.
fn changed(bench: &Bench, library: &Library, draft: &StyleDraft) -> Result<String, Refused> {
    if version(library.theme_text()) != draft.version {
        return Err(Refused::Stale);
    }
    let text = bench.theme(library, u32::from(draft.before))?;
    Ok(change::style::style(&text, &draft.style)?)
}

async fn save(
    State(shared): State<Shared>,
    Json(draft): Json<StyleDraft>,
) -> Result<Json<EventStyle>, Refused> {
    let coming = coming(&shared.board);
    let saved = work(shared.bench, move |bench| {
        let written = bench.restyle(|library| changed(bench, library, &draft))?;
        info!(?written, "the style of the event was changed by hand");
        Ok(told(bench, &coming, false)?)
    });
    Ok(Json(saved.await?))
}

/// The page writes the name of a font in its own letters.
async fn font(State(shared): State<Shared>, Path(file): Path<String>) -> Result<Response, Refused> {
    let data = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let fonts = library.fonts();
        let offers = fonts.offers();
        let mut data = offers.iter().filter_map(|offer| fonts.data(offer.file));
        Ok(data.find(|data| name(data) == file).map(<[u8]>::to_vec))
    });
    let kind = [
        (header::CONTENT_TYPE, "font/sfnt"),
        (
            header::CACHE_CONTROL,
            "private, max-age=31536000, immutable",
        ),
    ];
    Ok(match data.await? {
        Some(data) => (kind, data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

#[cfg(test)]
mod tests;
