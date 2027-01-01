//! A song from any place on, as the wall would show it: the texts and what is behind them, led by
//! the course. The page plays it by the sound of the recording, a stretch after a stretch.

use super::{Bench, Cards, Cut, Film, RATE, Sheet, band, on_wall, parse, with_card};
use crate::backcloth::{Backcloth, Band, Hung, seen};
use crate::behind::BEGINS;
use crate::cues::Cues;
use crate::hearing::Sounds;
use crate::library::{Index, Library, Prepared};
use crate::show;
use crate::takes::Playback;
use crate::tempo::Tempo;
use film_source::is_photo;
use std::borrow::Cow;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};
use tracing::info;
use ws_api::prepare::STRETCH;
use ws_model::{Calm, Course, Flow, Light, Song, Step};

/// No song is longer, in beats.
const LAST: f64 = 10_000.0;

/// Which pictures of a song are wanted.
#[derive(Clone)]
pub struct Stretch {
    /// The whole text of the song, saved or not.
    pub song: String,
    /// The first picture is at this beat.
    pub beat: f64,
    pub count: u32,
    /// So many pictures are for a second.
    pub rate: u32,
    /// The pictures go in the tempo of that time and with its sound. Without it the tempo is that
    /// of the file, and a drum is made up.
    pub playback: Option<Arc<Playback>>,
}

impl Stretch {
    /// How long so many pictures are.
    pub fn seconds(count: u32, rate: u32) -> f64 {
        f64::from(count) / f64::from(rate)
    }
}

/// The last song that was looked at. Its letters are drawn once for all its stretches.
pub(super) struct Known {
    /// As its file and the band's set have it.
    written: Song,
    theme: Arc<str>,
    song: Arc<Prepared>,
}

/// How a song goes: the seconds are those since its beat 0.
struct Going {
    /// Beats a minute of the time, by which its places are counted.
    counted: f64,
    /// Beats a minute of the music. Who counts every second beat means the same tempo.
    bpm: f64,
    playback: Option<Arc<Playback>>,
}

impl Going {
    fn new(song: &Song, playback: Option<Arc<Playback>>) -> Going {
        let counted = playback.as_ref().map_or(song.bpm, |one| one.bpm);
        Going {
            counted,
            bpm: song.bpm * Tempo { bpm: counted }.faster_than(song.bpm),
            playback,
        }
    }

    fn second(&self, beat: f64) -> f64 {
        beat * 60.0 / self.counted
    }

    /// What is heard then. The made-up drum is on the beats of the song.
    fn sounds(&self, second: f64) -> Sounds {
        let heard = self.playback.as_ref().and_then(|one| one.sounds(second));
        heard.unwrap_or_else(|| show::made_up(second, self.bpm))
    }

    /// How far a drawing has come from one second to another, if that is a later one.
    fn flow(&self, from: f64, to: f64) -> Flow {
        let step = 1.0 / f64::from(RATE);
        let steps = ((to - from) / step).ceil() as u32;
        let mut flow = Flow::default();
        for i in 0..steps {
            let at = from + f64::from(i) * step;
            let [sound, _] = self.sounds(at);
            flow.go_on(step.min(to - at), self.bpm, &sound);
        }
        flow
    }
}

impl Bench {
    /// These pictures of a song, in the cut of the wall. `None` when they are not `wanted` any
    /// more by then.
    pub fn stretch(
        &self,
        stretch: &Stretch,
        wanted: impl Fn() -> bool,
    ) -> Result<Option<Film>, String> {
        let Stretch {
            beat, count, rate, ..
        } = *stretch;
        let playback = stretch.playback.clone();
        if !(0.0..=LAST).contains(&beat) {
            return Err(format!("beat {beat} is not a place in a song"));
        }
        if !(1..=STRETCH).contains(&count) {
            return Err(format!("{count} pictures: a stretch has 1 to {STRETCH}"));
        }
        if !(1..=RATE).contains(&rate) {
            return Err(format!(
                "{rate} pictures a second: 1 to {RATE} are possible"
            ));
        }
        let start = Instant::now();
        let (config, library) = self.open()?;
        // It takes a moment, and needs no graphics card.
        let prepared = self.known(&library, &stretch.song)?;
        let song = prepared.song();
        // The notes led that time what the song does not lead itself, as on the page.
        let mut led = song.clone();
        if let Some(playback) = &playback {
            let (own, heard) = (&mut led.course, playback.course.clone());
            if own.main.is_empty() && own.second.is_empty() {
                (own.main, own.second) = (heard.main, heard.second);
            }
            if own.background.is_empty() {
                own.background = heard.background;
            }
        }
        let going = Going::new(song, playback);
        let from = going.second(beat);
        let seconds = (0..count).map(|i| from + Stretch::seconds(i, rate));
        let seconds: Vec<f64> = seconds.collect();
        let index = Index::only(&led, library.theme());
        let fade = index.background_fade * 60.0 / going.bpm;
        let hung = hung(&led, &going, (fade, index.calm), &seconds);
        let band = Band {
            bpm: going.bpm,
            ..band(&library, song)
        };
        let cut = Cut::of(&config, library.theme().wall);
        let mut sheet = Sheet::of_film(seconds.len(), cut.size);

        let zero = Instant::now();
        let mut cues = Cues::along(song.number, going.counted, zero, &index);
        let mut cards = self.alone();
        let draw = |cards: &mut Cards, mut cloth: Option<&mut Backcloth>| {
            with_card(cards, cut.drawn, &prepared, |card| {
                for (i, at) in seconds.iter().enumerate() {
                    if !wanted() {
                        return Ok(false);
                    }
                    let now = zero + Duration::from_secs_f64(*at);
                    cues.advance(now, &index);
                    let sounds = going.sounds(*at);
                    let scene = show::led(&prepared, &cues, &cues.want(&index), now, Some(sounds));
                    let text = card.still(&scene)?;
                    sheet.put(i, &on_wall(text, &mut cloth, Some(sounds[0]), &cut)?);
                }
                Ok(true)
            })
        };
        let (is_whole, _) = self.with_text(&mut cards, cut.drawn, (hung, band), &seconds, draw)?;
        // The card is free for the next one, the rest is work for the processor.
        drop(cards);
        if !is_whole {
            return Ok(None);
        }
        let film = Film {
            rate,
            ..Film::of(&sheet, seconds.len())?
        };
        let took_ms = start.elapsed().as_millis();
        let (song, bytes) = (prepared.title(), film.jpeg.len());
        info!(
            song,
            beat, count, rate, bytes, took_ms, "a stretch of a song was drawn"
        );
        Ok(Some(film))
    }

    /// The song with its letters, ready to be drawn.
    fn known(&self, library: &Library, text: &str) -> Result<Arc<Prepared>, String> {
        let mut written = parse(text)?;
        library.time(&mut written);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let is_it =
            |known: &&Known| known.written == written && *known.theme == *library.theme_text();
        if let Some(known) = known.as_ref().filter(is_it) {
            return Ok(known.song.clone());
        }
        let song = Arc::new(library.check(written.clone())?);
        *known = Some(Known {
            written,
            theme: library.theme_text().into(),
            song: song.clone(),
        });
        Ok(song)
    }
}

/// The backgrounds that can be seen at these times. On the wall a loop goes on from where it was
/// left; here it goes by the second of the song, so a place looks the same at every look. That is
/// why one that is calm is not slower here.
///
/// The first one is there after a moment, as on the wall.
fn hung<'a>(
    song: &'a Song,
    going: &Going,
    (fade, calm): (f64, Calm),
    seconds: &[f64],
) -> Vec<Hung<'a>> {
    let Course { background, .. } = &song.course;
    let lights = |number: u16| {
        let mut all = song.background.iter();
        let found = all.find(|one| one.number == number);
        // One that the song does not have is dark.
        found.map_or(&[][..], |one| &one.loops)
    };
    let first = song.course.first_background(&song.background);
    let first = first.filter(|_| !background.is_empty());
    let mut on = first.map_or(&[][..], lights);
    // It is there also where the course begins something only later.
    let first = first.map(|number| Step { beat: 0.0, number });
    let mut hung: Vec<Hung> = Vec::new();
    for step in first.iter().chain(background) {
        let is_calm = step.number == 0;
        if !is_calm {
            on = lights(step.number);
        }
        let lights: Cow<[Light]> = match is_calm {
            true => calm.lights(on, |file| is_photo(file.as_ref())).into(),
            false => on.into(),
        };
        // As on the wall, what is on goes on.
        let last = hung.last();
        if last.map_or(lights.is_empty(), |last| {
            last.lights == lights && last.calm == is_calm
        }) {
            continue;
        }
        let comes = going.second(step.beat);
        // And so does a drawing when it gets calm.
        let its = |last: &&Hung| {
            let mut its = last.lights.iter();
            its.any(|one| lights.iter().any(|light| light.what == one.what))
        };
        let same = last.filter(|last| last.calm != is_calm).filter(its);
        let since = same.map_or(comes, |last| last.since);
        hung.push(Hung {
            lights,
            calm: is_calm,
            fade: match (is_calm, hung.is_empty()) {
                (true, _) => calm.seconds,
                (false, true) => fade.min(BEGINS.as_secs_f64()),
                (false, false) => fade,
            },
            comes,
            since,
            ..Hung::alone(&[])
        });
    }
    let [Some(first), Some(last)] = [seconds.first(), seconds.last()] else {
        return Vec::new();
    };
    let range = seen(&hung, *first).start..seen(&hung, *last).end;
    let mut hung = hung.drain(range).collect::<Vec<_>>();
    for one in &mut hung {
        let from = one.comes.max(*first);
        if one.lights.iter().any(|light| light.file().is_none()) {
            one.flow = going.flow(one.since, from);
        }
        one.since = from;
    }
    hung
}

#[cfg(test)]
mod tests;
