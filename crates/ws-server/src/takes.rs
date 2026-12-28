//! The real sound of a phrase. The recordings of the band ([`tapes`]) say what was heard, the
//! notes of that time ([`starts`]) when each phrase began; together they say how a phrase sounds
//! at each of its places in the song.
//!
//! Only the newest recording in which the song was played counts, and in which the hall heard the
//! band ([`music`]). When a place cannot be heard, or what was written then speaks against it, there
//! is a reason ([`Lack`]) and no sound.

mod music;
mod passages;
mod runs;
mod starts;
mod tapes;
mod then;

use crate::bench::film_seconds;
use crate::hearing::Sounds;
use crate::library::Library;
use crate::recording::kept;
use crate::words;
use music::{Compared, Music};
pub use passages::Played as Passage;
use runs::{Run, best, joined, runs, whole};
use starts::{Heard, Start, starts};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tapes::{Side, Tape, length, tapes};
use then::Then;
use tracing::{info, warn};
use ws_api::prepare::Track as Named;
use ws_api::prepare::course as api;
use ws_api::prepare::takes::{Lack, Take, Taken, Takes as Told};
use ws_engine::SHUTTER;
use ws_model::{Course, Phrase, Song, Step, Track};
use ws_sound::{Cut, Excerpt, Recorded, Whole, loudness};

/// So much before a phrase is heard as well: the hearing gets used to how loud the band is, and
/// the mood of the song comes from what was before.
const BEFORE: f64 = 60.0;
/// The song that is played when a recording begins was named before that.
const NAMED: Duration = Duration::from_hours(1);
/// A sample under this, a thousandth of the loudest, is what an open microphone or a cable gives.
const NOTHING: f32 = 0.001;
/// The course of a song is looked for in the notes of these days, and of those that have a
/// recording.
const DAYS: Duration = Duration::from_hours(30 * 24);
/// So many numbers say how loud a song is from its beginning to its end.
const WAVE: usize = 1_200;

pub struct Takes {
    root: PathBuf,
    /// The piece that was heard last: whoever works on a phrase asks for it again and again.
    last: Mutex<Option<Arc<Piece>>>,
    /// The last wave with what it is of: a whole song is read for it.
    wave: Mutex<Option<(SystemTime, SystemTime, Vec<u8>)>>,
    /// The song that somebody looks at from place to place.
    whole: Mutex<Option<Arc<Playback>>>,
    compared: Compared,
}

/// A song as it was played once, from its first beat to its last.
pub struct Playback {
    song: u16,
    zero: u64,
    /// The last beat that was played.
    to: f64,
    /// Beats a minute.
    pub bpm: f64,
    /// What the notes began.
    pub course: Course,
    /// What drove the motions, with its second at which beat 0 was, or would have been.
    motions: Option<(Recorded, f64)>,
}

impl Playback {
    /// What a picture hears so many seconds after beat 0; `None` without a recording.
    pub fn sounds(&self, seconds: f64) -> Option<Sounds> {
        let (motions, zero) = self.motions.as_ref()?;
        let at = zero + seconds;
        Some([at, at - SHUTTER].map(|at| motions.at(at)))
    }
}

/// What the hall heard of a song, from one beat to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Sounding {
    pub cuts: Vec<Cut>,
    pub from: f64,
    pub to: f64,
    /// Beats a minute.
    pub bpm: f64,
}

impl Sounding {
    /// The second of the sound at which a beat is.
    pub fn second(&self, beat: f64) -> f64 {
        (beat - self.from) * 60.0 / self.bpm
    }

    pub fn beat(&self, second: f64) -> f64 {
        self.from + second * self.bpm / 60.0
    }
}

/// How a song was played last.
struct Last {
    run: Run,
    tape: Option<Tape>,
    /// What the hall heard then. With other music only the drums of the recording are of use.
    music: Music,
    /// Every time that it was played, as far back as anything is known.
    all: Vec<Run>,
}

impl Last {
    /// The recording, when the hall heard the band.
    fn hall(&self) -> Result<&Tape, Lack> {
        let tape = self.tape.as_ref().ok_or(Lack::Song)?;
        match self.music {
            Music::Other => Err(Lack::Foreign),
            _ => Ok(tape),
        }
    }
}

/// The newest recording in which a song was played.
struct Found {
    tape: Tape,
    /// What began of the song in it.
    starts: Vec<Start>,
    then: Then,
}

/// The sound from the start of a phrase on, as long as the longest film.
struct Piece {
    /// When it begins, and up to which second of the recording there was something to read.
    at: SystemTime,
    to: f64,
    /// What drives the motions, with the time before.
    motions: Recorded,
    /// The second of it at which the phrase begins.
    begins: f64,
    hall: Excerpt,
}

/// A phrase as it was played at one place.
#[derive(Clone)]
pub struct Played {
    piece: Arc<Piece>,
    /// The beat of the song at which it began, for the passage it belongs to.
    pub beat: Option<f64>,
    /// How much faster the song was played than its file says.
    pub faster: f64,
    /// So many seconds the phrase was on or would have been.
    pub length: f64,
}

impl Played {
    /// What a picture hears, that many seconds after the start of the phrase.
    pub fn sounds(&self, seconds: f64) -> Sounds {
        let at = self.piece.begins + seconds;
        [at, at - SHUTTER].map(|at| self.piece.motions.at(at))
    }

    /// What the hall heard in the time of the film, as a WAV file.
    pub fn wav(&self) -> Result<Vec<u8>, String> {
        self.piece.hall.wav(film_seconds(self.length))
    }
}

impl Takes {
    pub fn new(root: PathBuf) -> Takes {
        Takes {
            root,
            last: Mutex::default(),
            wave: Mutex::default(),
            whole: Mutex::default(),
            compared: Compared::default(),
        }
    }

    /// How the song was played last, with its sound if there is a recording. It takes a moment:
    /// the whole song is read for the wave.
    pub fn course(&self, song: &Song) -> Option<api::Heard> {
        let last = self.last(song)?;
        let wave = last.hall().map(|tape| self.wave(&last.run, tape));
        let Last { run, all, .. } = last;
        let (course, parts) = joined(&run, &all);
        Some(api::Heard {
            zero: micros(run.zero),
            bpm: run.bpm,
            from: run.from,
            to: run.to,
            course: steps(&course),
            parts,
            foreign: wave == Err(Lack::Foreign),
            wave: wave.unwrap_or_default(),
        })
    }

    /// What began when the song was played last, as `course` has it but without the wave.
    pub fn steps(&self, song: &Song) -> Option<api::Course> {
        let Last { run, all, .. } = self.last(song)?;
        Some(steps(&joined(&run, &all).0))
    }

    /// What the hall heard of the song that time, from its beginning to its end. `zero` says which
    /// time the page means: the song may have been played again since.
    pub fn heard(&self, song: &Song, zero: u64) -> Result<Whole, Lack> {
        Ok(Whole::of(self.sounding(song, zero)?.cuts))
    }

    /// The files of it.
    pub fn sounding(&self, song: &Song, zero: u64) -> Result<Sounding, Lack> {
        let last = self.last(song).ok_or(Lack::Song)?;
        let (run, tape) = (&last.run, last.hall()?);
        if micros(run.zero) != zero {
            return Err(Lack::Song);
        }
        let [from, to] = seconds(run, tape);
        Ok(Sounding {
            cuts: tape.cuts(Side::Hall, from, to),
            from: run.from,
            to: run.to,
            bpm: run.bpm,
        })
    }

    /// The song as it was played that time, for so many `seconds` from a beat on. The first time it
    /// takes a moment: the whole song is heard.
    pub fn playback(
        &self,
        song: &Song,
        zero: u64,
        (beat, seconds): (f64, f64),
    ) -> Result<Arc<Playback>, Lack> {
        // Whoever wants the same meanwhile waits for it.
        let mut whole = self.whole.lock().unwrap_or_else(PoisonError::into_inner);
        let known = whole.as_ref();
        let known = known.filter(|one| (one.song, one.zero) == (song.number, zero));
        let is_in = |one: &&Arc<Playback>| beat + seconds * one.bpm / 60.0 <= one.to;
        if let Some(known) = known.filter(is_in) {
            return Ok(known.clone());
        }
        let Last { run, tape, all, .. } = self.last(song).ok_or(Lack::Song)?;
        if micros(run.zero) != zero {
            return Err(Lack::Song);
        }
        // It can be playing just now, and then there is more of it by and by.
        if let Some(known) = known.filter(|one| one.to == run.to) {
            return Ok(known.clone());
        }
        let motions = tape.and_then(|tape| {
            let heard = motions(&run, &tape);
            let told = |why: &String| warn!(song = song.number, why, "a recording cannot be heard");
            heard.inspect_err(told).ok()
        });
        let one = Arc::new(Playback {
            song: song.number,
            zero,
            to: run.to,
            bpm: run.bpm,
            course: joined(&run, &all).0,
            motions,
        });
        *whole = Some(one.clone());
        Ok(one)
    }

    /// How the band played the passages that begin at these beats, that time. It takes a moment:
    /// the whole song is heard.
    pub fn passages(&self, song: &Song, begins: &[f64]) -> Result<Vec<Option<Passage>>, Lack> {
        let zero = micros(self.last(song).ok_or(Lack::Song)?.run.zero);
        let sounding = self.sounding(song, zero)?;
        let seconds = sounding.second(sounding.to);
        let playback = self.playback(song, zero, (sounding.from, seconds))?;
        let begin = Instant::now();
        let heard = passages::passages(&sounding, &playback, begins);
        let took_ms = begin.elapsed().as_millis();
        info!(
            song = song.number,
            took_ms, "the passages of a song were heard"
        );
        heard.map_err(|why| {
            warn!(song = song.number, why, "the passages cannot be heard");
            Lack::Files
        })
    }

    /// The last time that the song was played as a whole, from the newest recording that has the
    /// band with it, else from one with other music in the hall, else from the notes alone.
    fn last(&self, song: &Song) -> Option<Last> {
        let now = SystemTime::now();
        let tapes = tapes(&self.root.join("recordings"));
        let from = tapes
            .iter()
            .map(|tape| tape.from)
            .fold(now - DAYS, SystemTime::min);
        let all = runs(song, &kept(&self.root, from, now), now);
        let recorded = tapes.into_iter().filter_map(|tape| {
            let played = all
                .iter()
                .filter_map(|run| run.within(tape.from, tape.to()));
            Some((best(played.collect())?, tape))
        });
        let plays = whole(recorded.collect());
        let found = self
            .compared
            .first(plays, |(run, tape)| (tape, seconds(run, tape)));
        let (run, tape, music) = match found {
            Some(((run, tape), music)) => (run, Some(tape), music),
            None => (best(all.clone())?, None, Music::Unknown),
        };
        Some(Last {
            run,
            tape,
            music,
            all,
        })
    }

    fn wave(&self, run: &Run, tape: &Tape) -> Vec<u8> {
        let ends = [run.from, run.to].map(|beat| run.moment(beat));
        let mut last = self.wave.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((from, to, wave)) = &*last
            && [*from, *to] == ends
        {
            return wave.clone();
        }
        let begin = Instant::now();
        let [from, to] = seconds(run, tape);
        let wave = loudness(&tape.cuts(Side::Hall, from, to), WAVE).unwrap_or_else(|why| {
            warn!(why, "a recording has no wave");
            Vec::new()
        });
        let most = wave.iter().copied().fold(0.0, f32::max);
        // Of a cable without a sound nobody needs a picture.
        let wave = wave.into_iter().filter(|_| most >= NOTHING);
        let wave: Vec<u8> = wave.map(|loud| (loud / most * 255.0) as u8).collect();
        let took_ms = begin.elapsed().as_millis();
        info!(seconds = to - from, took_ms, "the wave of a song was made");
        *last = Some((ends[0], ends[1], wave.clone()));
        wave
    }

    /// Where every phrase of the song was played.
    pub fn list(&self, library: &Library, song: &Song) -> Told {
        let mut found = self.newest(library, song);
        let mut phrases = Vec::new();
        for (track, named) in [(Track::Main, Named::Main), (Track::Second, Named::Second)] {
            for phrase in song.track(track) {
                let places = found.as_mut().map_err(|lack| *lack);
                let places = places.and_then(|found| found.places(track, phrase));
                let take = |start: &Start| Take {
                    at: micros(start.at),
                    second: start.second,
                    faster: start.faster,
                    passage: start.beat.and_then(|beat| song.part_at(beat)).is_some(),
                };
                phrases.push(Taken {
                    track: named,
                    number: phrase.number,
                    lack: places.as_ref().err().copied(),
                    places: places.unwrap_or_default().iter().map(take).collect(),
                });
            }
        }
        Told { phrases }
    }

    /// A phrase of a song at the place that began `at`. It takes a moment: a minute of the
    /// recording is read and heard. `None` when nobody waits for it any more by then, as `wanted`
    /// says.
    pub fn hear(
        &self,
        library: &Library,
        song: &Song,
        (track, phrase): (Track, &Phrase),
        at: u64,
        wanted: impl Fn() -> bool,
    ) -> Result<Option<Played>, Lack> {
        let mut found = self.newest(library, song)?;
        let mut places = found.places(track, phrase)?.into_iter();
        let start = places.find(|start| micros(start.at) == at);
        let start = start.ok_or(Lack::Phrase)?;
        // One without a length of its own is on until the next one comes.
        let until_next = start.lasts.filter(|_| phrase.beats.is_none());
        let length = until_next.unwrap_or(phrase.seconds_alone(song.bpm) / start.faster);
        let film = film_seconds(length);
        let left = found.tape.to().duration_since(start.at).unwrap_or_default();
        if left.as_secs_f64() < film {
            return Err(Lack::End);
        }
        let piece = self.piece(&found.tape, start.at, wanted).map_err(|why| {
            warn!(song = song.number, why, "a recording cannot be heard");
            Lack::Files
        })?;
        let Some(piece) = piece else {
            return Ok(None);
        };
        if piece.hall.peak(film) < NOTHING {
            return Err(Lack::Silence);
        }
        Ok(Some(Played {
            piece,
            beat: start.beat,
            faster: start.faster,
            length,
        }))
    }

    fn newest(&self, library: &Library, song: &Song) -> Result<Found, Lack> {
        let index = library.index();
        let tapes = tapes(&self.root.join("recordings")).into_iter();
        let plays = tapes.filter_map(|tape| {
            let arrived = kept(&self.root, tape.from - NAMED, tape.to()).list;
            let mut starts = starts(song, &index, arrived, tape.to());
            starts.retain(|start| start.at >= tape.from && start.at < tape.to());
            // An empty slide alone is no song.
            let is_song = |start: &Start| start.what != Heard::Words(Vec::new());
            starts.iter().any(is_song).then_some((tape, starts))
        });
        let found = self.compared.first(plays, |(tape, starts)| {
            let its = starts.iter().map(|start| seconds_of(tape, start.at));
            let from = its.clone().fold(f64::INFINITY, f64::min);
            let last = its.fold(0.0, f64::max) + film_seconds(f64::INFINITY);
            (tape, [from, last.min(seconds_of(tape, tape.to()))])
        });
        let ((tape, starts), music) = found.ok_or(Lack::Song)?;
        if music == Music::Other {
            return Err(Lack::Foreign);
        }
        let path = library.path_of(song.number).ok_or(Lack::Song)?;
        let then = Then::new(path);
        Ok(Found { tape, starts, then })
    }

    fn piece(
        &self,
        tape: &Tape,
        at: SystemTime,
        wanted: impl Fn() -> bool,
    ) -> Result<Option<Arc<Piece>>, String> {
        let since = |at: SystemTime| at.duration_since(tape.from).unwrap_or_default();
        let from = since(at).as_secs_f64();
        let to = (from + film_seconds(f64::INFINITY)).min(since(tape.to()).as_secs_f64());
        // Whoever wants the same meanwhile waits for it instead of reading it again.
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        // One that was still being written has more by now.
        let same = |piece: &&Arc<Piece>| (piece.at, piece.to) == (at, to);
        if let Some(known) = last.as_ref().filter(same) {
            return Ok(Some(known.clone()));
        }
        // Whoever goes quickly through the places leaves questions behind that waited here.
        if !wanted() {
            return Ok(None);
        }
        let begin = Instant::now();
        let before = tape.cuts(Side::Motions, from - BEFORE, from);
        let piece = Piece {
            at,
            to,
            motions: Recorded::of(&tape.cuts(Side::Motions, from - BEFORE, to))?,
            begins: length(&before),
            hall: Excerpt::read(&tape.cuts(Side::Hall, from, to))?,
        };
        let took_ms = begin.elapsed().as_millis();
        info!(from, to, took_ms, "a piece of a recording was heard");
        let piece = Arc::new(piece);
        *last = Some(piece.clone());
        Ok(Some(piece))
    }
}

impl Found {
    /// The places of one phrase. Ableton names it by its number, and then its words have to be
    /// those of that time. A slide starts the phrase with the same words; when it had the words
    /// that the phrase had then, the phrase was sung with those.
    fn places(&mut self, track: Track, phrase: &Phrase) -> Result<Vec<Start>, Lack> {
        let its = words::of(&phrase.text);
        let (mut places, mut lack) = (Vec::new(), Lack::Phrase);
        for start in &self.starts {
            let mut then = || self.then.words(track, phrase.number, start.at);
            let sung = match &start.what {
                Heard::Phrase(of, number) if (*of, *number) == (track, phrase.number) => then(),
                Heard::Words(words) if *words == its => its.clone(),
                Heard::Words(words) if !words.is_empty() && *words == then() => words.clone(),
                _ => continue,
            };
            if sung == its {
                places.push(start.clone());
            } else {
                lack = Lack::Words;
            }
        }
        if places.is_empty() {
            Err(lack)
        } else {
            Ok(places)
        }
    }
}

/// What drove the motions of a whole song, with the time before, and its second of beat 0.
fn motions(run: &Run, tape: &Tape) -> Result<(Recorded, f64), String> {
    let begin = Instant::now();
    let [from, to] = seconds(run, tape);
    let heard = Recorded::of(&tape.cuts(Side::Motions, from - BEFORE, to))?;
    let before = length(&tape.cuts(Side::Motions, from - BEFORE, from));
    let took_ms = begin.elapsed().as_millis();
    info!(from, to, took_ms, "a whole song was heard");
    Ok((heard, before - run.from * 60.0 / run.bpm))
}

/// A course as the page has it.
pub fn steps(course: &Course) -> api::Course {
    let list = |steps: &[Step]| steps.iter().map(|step| (step.beat, step.number)).collect();
    api::Course {
        main: list(&course.main),
        second: list(&course.second),
        background: list(&course.background),
    }
}

/// From which second of the recording to which one the song was played.
fn seconds(run: &Run, tape: &Tape) -> [f64; 2] {
    [run.from, run.to].map(|beat| seconds_of(tape, run.moment(beat)))
}

fn seconds_of(tape: &Tape, at: SystemTime) -> f64 {
    let since = at.duration_since(tape.from).unwrap_or_default();
    since.as_secs_f64()
}

/// The name of a moment for the page.
fn micros(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_micros()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
