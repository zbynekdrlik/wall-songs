//! Where songs are written from outside: an AI and the page for preparation read them, write them
//! and look at their phrases.
//!
//! A song is named by its number and nothing else, so no name from outside can lead out of the
//! folder `songs`. Every step opens the library again: it sees the files, the theme and the fonts
//! as they are now, and it cannot disturb the one that is drawn.

mod style;

pub use style::parse_theme;

use crate::backcloth::{Backcloth, Band};
use crate::choices::Choices;
use crate::config::Config;
use crate::films::Films;
use crate::library::{Library, Listed, Prepared, SAMPLE_SONG};
use crate::secrets;
use crate::show;
use crate::takes::{Played, Takes};
use jpeg_encoder::ColorType;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use time::OffsetDateTime;
use tracing::{info, warn};
use ws_ai::Model;
use ws_api::PowerState;
use ws_api::prepare::LETTERS;
use ws_engine::{GpuError, Mixer, Renderer, Still};
use ws_model::{Colours, Drawing, Light, Over, Playing, Song, Sound, Track, What};
use ws_wire::file;
use wstack_https::Token;

/// The width of one picture alone, and of one in a row.
const WIDTH: [u32; 2] = [1280, 480];
/// As many as fit next to each other in a row; the others go under them.
const COLUMNS: usize = 4;
/// Between two pictures of a row: the wall is black, so their edges would not be seen.
const GAP: usize = 4;
const MOST: u32 = 12;
/// A film: pictures a second, how long it is at most, how many stand next to each other on its
/// sheet, and how good the JPEG is. 250 pictures are 7680 x 4320 points then.
const RATE: u32 = 25;
const FILM_SECONDS: u32 = 10;
const FILM_COLUMNS: usize = 16;
const QUALITY: u8 = 82;
/// The film of a background alone is shorter, because somebody tries one after the other.
const BEHIND_SECONDS: u32 = 6;
/// A background alone as pictures: this far one from the other.
const BEHIND_STEP: f64 = 1.5;
/// A small picture of a drawing: its points, and the moment it is from. The made-up drum has hit
/// a while ago, so that one sees what it does.
const SMALL: [u32; 2] = [320, 180];
const SMALL_AT: f64 = 9.3;
/// No phrase is on for so long.
const LONGEST: f64 = 3600.0;
/// Bytes of a song file: far more than a song has (30 kB).
const LARGEST: usize = 256 * 1024;

/// What a tool answers that needs more than files.
pub const OFF: &str = "wall-songs is off: until somebody turns it on, nothing is drawn, and nobody \
    knows the event or which files are broken";

const UNSEEN: &str = "nobody has looked through the folders with the loops yet: either \
    `[backgrounds] folders` in config.toml is empty, or wall-songs was turned on a moment ago";

pub struct Bench {
    root: PathBuf,
    /// One drawing at a time: the graphics card is needed for the wall.
    cards: Mutex<Cards>,
    /// One writer at a time: two would lose a version.
    writing: Mutex<()>,
    /// The turn of the newest film that somebody asked for.
    newest: AtomicU64,
    /// The loops that backgrounds are made of.
    films: Films,
    /// The recordings of the band.
    takes: Takes,
}

/// The graphics card, opened for pictures of a size. It stays open: every opening holds up the
/// card for 40 to 70 ms, and with it the picture for the wall. So it is opened as soon as the wall
/// is drawn, long before a song, and only while wall-songs is off it is not open.
#[derive(Default)]
struct Cards {
    off: bool,
    open: BTreeMap<[u32; 2], Renderer>,
    /// The same for backgrounds.
    mixers: BTreeMap<[u32; 2], Mixer>,
}

impl Cards {
    fn remove(&mut self, size: &[u32; 2]) -> Result<Option<Renderer>, String> {
        if self.off {
            return Err(OFF.into());
        }
        Ok(self.open.remove(size))
    }

    fn insert(&mut self, size: [u32; 2], renderer: Renderer) {
        self.open.insert(size, renderer);
    }

    /// Taken out like the others, so that one that fails does not stay.
    fn mixer(&mut self, [width, height]: [u32; 2]) -> Result<Mixer, String> {
        if self.off {
            return Err(OFF.into());
        }
        match self.mixers.remove(&[width, height]) {
            Some(mixer) => Ok(mixer),
            None => Mixer::new(width, height).map_err(|e| e.to_string()),
        }
    }
}

/// What became of a song that was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// From the root folder.
    pub file: String,
    /// The file with the version before, beside it. `None` when there was none, or the same one.
    pub kept: Option<String>,
    /// What is done differently than the song asks.
    pub notes: Vec<String>,
}

/// A phrase to look at.
#[derive(Debug, Clone, PartialEq)]
pub struct Phrase {
    pub song: u16,
    /// The text of a song that is not saved, instead of the saved one.
    pub draft: Option<String>,
    pub track: Track,
    pub number: u16,
    /// The beat of the song at which it starts, for a song that has passages.
    pub beat: Option<f64>,
    /// What is behind it; nothing is black.
    pub behind: Behind,
}

/// A background for a phrase.
#[derive(Debug, Clone, PartialEq)]
pub enum Behind {
    /// Its lights, from the lowest one up.
    Lights(Vec<Light>),
    /// One of the song by its number.
    Number(u16),
}

impl Behind {
    fn lights(&self, song: &Song) -> Result<Vec<Light>, String> {
        let number = match self {
            Behind::Lights(lights) => return Ok(lights.clone()),
            Behind::Number(number) => *number,
        };
        let found = song.background.iter().find(|one| one.number == number);
        let found = found.map(|one| one.loops.clone());
        found.ok_or_else(|| format!("song {} has no background {number}", song.number))
    }
}

impl Default for Behind {
    fn default() -> Behind {
        Behind::Lights(Vec::new())
    }
}

/// All pictures of a phrase on one sheet, in reading order without gaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Film {
    pub jpeg: Vec<u8>,
    pub count: u32,
    /// How many stand next to each other; the last line may have fewer.
    pub columns: u32,
    /// Width and height of one picture.
    pub size: [u32; 2],
    /// How many are shown in a second.
    pub rate: u32,
}

impl Film {
    fn of(sheet: &Sheet, count: usize) -> Result<Film, String> {
        Ok(Film {
            jpeg: jpeg(&sheet.still)?,
            count: count as u32,
            columns: sheet.columns as u32,
            size: sheet.size.map(|side| side as u32),
            rate: RATE,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    pub png: Vec<u8>,
    /// The time of each picture since the start of the phrase.
    pub seconds: Vec<f64>,
    pub notes: Vec<String>,
}

impl Bench {
    pub fn new(root: PathBuf) -> Bench {
        Bench {
            takes: Takes::new(root.clone()),
            root,
            cards: Mutex::default(),
            writing: Mutex::default(),
            newest: AtomicU64::default(),
            films: Films::default(),
        }
    }

    /// What is known of the loops. Whoever looks through the folders fills it.
    pub fn films(&self) -> &Films {
        &self.films
    }

    /// How the phrases sound in the recordings.
    pub fn takes(&self) -> &Takes {
        &self.takes
    }

    fn alone(&self) -> MutexGuard<'_, Cards> {
        self.cards.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Off gives the graphics card back, after the drawing that may be running.
    pub fn switch(&self, state: PowerState) {
        let mut cards = self.alone();
        cards.off = state == PowerState::Off;
        if cards.off {
            cards.open.clear();
            cards.mixers.clear();
        }
    }

    /// Opens the card for the pictures of every size and draws one with each, so that no drawing
    /// has to open it later. For a wall of another shape the sizes are others.
    pub fn get_ready(&self) -> Result<(), String> {
        let mut cards = self.alone();
        let (config, library) = self.open()?;
        let song = library.check(parse(SAMPLE_SONG)?)?;
        let sizes = WIDTH.map(|width| [width, height(&config, width)]);
        cards.open.retain(|size, _| sizes.contains(size));
        for size in sizes {
            let scene = show::phrase(&song, Track::Main, Playing::new(0, 1.0), None);
            with_card(&mut cards, size, &song, |card| card.still(&scene))?;
        }
        let sizes = sizes.into_iter().chain([SMALL]).collect::<Vec<_>>();
        cards.mixers.retain(|size, _| sizes.contains(size));
        for size in sizes {
            let mixer = cards.mixer(size)?;
            let still = mixer.still(&[], &Sound::SILENCE);
            still.map_err(|e| e.to_string())?;
            cards.mixers.insert(size, mixer);
        }
        Ok(())
    }

    /// What is there now; nothing of it is kept.
    pub fn open(&self) -> Result<(Config, Library), String> {
        let config = Config::load(&self.root)?;
        let library = Library::open(&self.root, &config)?;
        Ok((config, library))
    }

    /// Who can be asked for drafts, and the key for it.
    pub fn ai(&self) -> Option<(Model, Token)> {
        let config = Config::load(&self.root).ok()?.ai;
        let key = secrets::ai_key(&self.root);
        let key = key.unwrap_or_else(|why| {
            warn!(why, "the key of the AI cannot be used");
            None
        });
        let model = Model {
            address: config.address,
            name: config.model,
        };
        Some((model, key?))
    }

    /// The types of animation that the operator chose.
    pub fn choices(&self) -> Choices {
        Choices::left(&self.root)
    }

    pub fn list(&self) -> Result<Vec<Listed>, String> {
        Ok(self.open()?.1.list())
    }

    /// The text of a song file, or of the version that many steps before it.
    pub fn read(&self, song: u16, back: u32) -> Result<String, String> {
        self.read_of(&self.open()?.1, song, back)
    }

    /// The same when the library is open already.
    pub fn read_of(&self, library: &Library, song: u16, back: u32) -> Result<String, String> {
        let path = library.path_of(song).ok_or_else(|| no_file(song))?;
        let path = match back.checked_sub(1) {
            None => path,
            Some(older) => self.version(&path, older)?,
        };
        std::fs::read_to_string(&path).map_err(|e| self.told(&path, &e))
    }

    /// An older version of a file, the newest of them first.
    fn version(&self, path: &Path, older: u32) -> Result<PathBuf, String> {
        let mut versions = versions(path).map_err(|e| self.told(path, &e))?;
        let count = versions.len();
        versions.sort_unstable();
        let version = versions.into_iter().rev().nth(older as usize);
        version.ok_or_else(|| format!("{} has {count} older versions", self.name(path)))
    }

    fn alone_with_files(&self) -> MutexGuard<'_, ()> {
        self.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Saves a song that can be drawn, over its file when it has one; the version before is kept
    /// beside it. The number is the one in the text.
    pub fn write(&self, text: &str) -> Result<Written, String> {
        let _alone = self.alone_with_files();
        self.save(&self.open()?.1, text)
    }

    /// Changes the text of a saved song. Nobody else writes from the moment `change` sees the
    /// library until the new text is saved.
    pub fn rewrite<E: From<String>>(
        &self,
        change: impl FnOnce(&Library) -> Result<String, E>,
    ) -> Result<Written, E> {
        let _alone = self.alone_with_files();
        let library = self.open()?.1;
        let text = change(&library)?;
        Ok(self.save(&library, &text)?)
    }

    fn save(&self, library: &Library, text: &str) -> Result<Written, String> {
        let song = parse(text)?;
        let number = song.number;
        let notes = library.check(song)?.notes;
        let folder = self.root.join("songs");
        let new = folder.join(format!("{number:03}.toml"));
        let path = match library.path_of(number) {
            Some(path) => path,
            None if new.exists() => {
                return Err(format!("{} is another song", self.name(&new)));
            }
            None => new,
        };
        let kept = std::fs::create_dir_all(&folder)
            .and_then(|()| save(&path, text))
            .map_err(|e| self.told(&path, &e))?;
        let written = Written {
            file: self.name(&path),
            kept: kept.map(|kept| self.name(&kept)),
            notes,
        };
        info!(?written, "a song was written from outside");
        Ok(written)
    }

    /// One picture of a phrase, that many seconds after its start.
    pub fn picture(&self, phrase: &Phrase, second: f64) -> Result<Drawn, String> {
        if !(0.0..=LONGEST).contains(&second) {
            return Err(format!("second {second} is not a time in a phrase"));
        }
        self.draw(phrase, WIDTH[0], |_| Ok(vec![second]))
    }

    /// Pictures of a phrase evenly between two times, both included; without an end to its end.
    pub fn row(
        &self,
        phrase: &Phrase,
        from: f64,
        to: Option<f64>,
        count: u32,
    ) -> Result<Drawn, String> {
        if !(2..=MOST).contains(&count) {
            return Err(format!("{count} pictures: a row has 2 to {MOST}"));
        }
        self.draw(phrase, WIDTH[1], |length| {
            let to = to.unwrap_or(length);
            if !(0.0 <= from && from < to && to <= LONGEST) {
                return Err(format!("from {from} to {to} is not a part of a phrase"));
            }
            let step = (to - from) / f64::from(count - 1);
            Ok((0..count).map(|i| from + f64::from(i) * step).collect())
        })
    }

    /// Takes a turn for a film. From now on those that were asked for before are given up. One
    /// that waits ends no other film: two people who look at films at the same time would only
    /// end those of each other.
    pub fn turn(&self, wait: bool) -> u64 {
        let one = u64::from(!wait);
        self.newest.fetch_add(one, Ordering::Relaxed) + one
    }

    /// Whether nobody has asked for a newer film since this turn was taken.
    pub fn is_newest(&self, turn: u64) -> bool {
        self.newest.load(Ordering::Relaxed) == turn
    }

    /// A phrase from its start, as many pictures as a film can have: as it was `played` once, or
    /// with a made-up drum. The card gets one of them at a time, so the wall waits at most for one
    /// small picture. `None` when a newer film was asked for meanwhile.
    pub fn film(
        &self,
        phrase: &Phrase,
        played: Option<&Played>,
        turn: u64,
    ) -> Result<Option<Film>, String> {
        let mut cards = self.alone();
        if !self.is_newest(turn) {
            return Ok(None);
        }
        let start = Instant::now();
        let (config, library) = self.open()?;
        let song = self.song(&library, phrase)?;
        let behind = phrase.behind.lights(&song)?;
        let index = show::place(&song, phrase.track, phrase.number)?;
        let mut band = band(&library, &song);
        let song = alone(song, phrase.track, index);
        let alone = song.track(phrase.track)[0].seconds_alone(song.bpm);
        let length = played.map_or(alone, |played| played.length);
        let beat = played.map_or(phrase.beat, |played| played.beat);
        let part = beat.and_then(|beat| song.part_at(beat));
        // The motions go with the band, the pictures and the sound with the clock.
        let faster = played.map_or(1.0, |played| played.faster);
        band.bpm *= faster;
        let prepared = library.check(song)?;
        let seconds = times(pictures_in(length));
        let size = [WIDTH[1], height(&config, WIDTH[1])];
        let mut sheet = Sheet::new(seconds.len(), FILM_COLUMNS, size, 0);
        let draw = |cards: &mut Cards, mut cloth: Option<&mut Backcloth>| {
            with_card(cards, size, &prepared, |card| {
                for (i, at) in seconds.iter().enumerate() {
                    if !self.is_newest(turn) {
                        return Ok(false);
                    }
                    let playing = Playing {
                        part,
                        ..Playing::new(0, *at * faster)
                    };
                    let sounds = played.map(|played| played.sounds(*at));
                    let scene = show::phrase(&prepared, phrase.track, playing, sounds);
                    let heard = sounds.map(|[now, _]| now);
                    sheet.put(i, &on_wall(card.still(&scene)?, &mut cloth, heard)?);
                }
                Ok(true)
            })
        };
        let (whole, _) = self.with_text(&mut cards, size, (&behind, band), &seconds, draw)?;
        // The card is free for the next one, the rest is work for the processor.
        drop(cards);
        let drawn_ms = start.elapsed().as_millis();
        if !whole {
            info!(
                song = phrase.song,
                turn, "a film was given up for a newer one"
            );
            return Ok(None);
        }
        let film = Film::of(&sheet, seconds.len())?;
        let took_ms = start.elapsed().as_millis();
        let (song, count) = (prepared.title(), film.count);
        let real = played.is_some();
        info!(song, ?phrase.track, phrase.number, real, count, drawn_ms, took_ms, "a film was drawn");
        Ok(Some(film))
    }

    /// A background alone, from its start. `None` as with [`Bench::film`].
    pub fn film_behind(
        &self,
        lights: &[Light],
        band: Band,
        turn: u64,
    ) -> Result<Option<Film>, String> {
        let mut cards = self.alone();
        if !self.is_newest(turn) {
            return Ok(None);
        }
        let start = Instant::now();
        let config = Config::load(&self.root)?;
        let seconds = times(BEHIND_SECONDS * RATE);
        let size = [WIDTH[1], height(&config, WIDTH[1])];
        let mut sheet = Sheet::new(seconds.len(), FILM_COLUMNS, size, 0);
        let draw = |_: &mut Cards, cloth: &mut Backcloth| {
            for i in 0..seconds.len() {
                if !self.is_newest(turn) {
                    return Ok(false);
                }
                sheet.put(i, &cloth.drawn(None).map_err(|e| e.to_string())?);
            }
            Ok(true)
        };
        let (whole, notes) = self.with_cloth(&mut cards, size, (lights, band), &seconds, draw)?;
        drop(cards);
        if !whole {
            info!(turn, "a film was given up for a newer one");
            return Ok(None);
        }
        let film = Film::of(&sheet, seconds.len())?;
        let took_ms = start.elapsed().as_millis();
        info!(took_ms, ?notes, "a background was drawn as a film");
        Ok(Some(film))
    }

    /// A background of a song alone, as pictures next to each other.
    pub fn background(
        &self,
        song: u16,
        draft: Option<String>,
        number: u16,
    ) -> Result<Drawn, String> {
        let mut cards = self.alone();
        let (config, library) = self.open()?;
        let song = self.song_of(&library, song, draft)?;
        let lights = Behind::Number(number).lights(&song)?;
        let band = band(&library, &song);
        let seconds: Vec<f64> = (0..COLUMNS).map(|i| i as f64 * BEHIND_STEP).collect();
        let size = [WIDTH[1], height(&config, WIDTH[1])];
        let mut sheet = Sheet::new(seconds.len(), COLUMNS, size, GAP);
        let draw = |_: &mut Cards, cloth: &mut Backcloth| {
            for i in 0..seconds.len() {
                sheet.put(i, &cloth.drawn(None).map_err(|e| e.to_string())?);
            }
            Ok(())
        };
        let ((), notes) = self.with_cloth(&mut cards, size, (&lights, band), &seconds, draw)?;
        Ok(Drawn {
            png: png(&sheet.still)?,
            seconds,
            notes,
        })
    }

    /// A small picture of a drawing, to choose by.
    pub fn drawing(&self, drawing: Drawing, colours: Colours) -> Result<Vec<u8>, String> {
        let light = Light {
            what: What::Live(drawing),
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        };
        let band = Band {
            bpm: 120.0,
            colours,
        };
        let draw =
            |_: &mut Cards, cloth: &mut Backcloth| cloth.drawn(None).map_err(|e| e.to_string());
        let lights = std::slice::from_ref(&light);
        let mut cards = self.alone();
        let (still, _) = self.with_cloth(&mut cards, SMALL, (lights, band), &[SMALL_AT], draw)?;
        drop(cards);
        jpeg(&still)
    }

    /// `times` gets the length of the phrase in seconds.
    fn draw(
        &self,
        phrase: &Phrase,
        width: u32,
        times: impl FnOnce(f64) -> Result<Vec<f64>, String>,
    ) -> Result<Drawn, String> {
        let mut cards = self.alone();
        let start = Instant::now();
        let (config, library) = self.open()?;
        let prepared = library.check(self.song(&library, phrase)?)?;
        let song = prepared.song();
        let behind = phrase.behind.lights(song)?;
        let band = band(&library, song);
        let index = show::place(song, phrase.track, phrase.number)?;
        let seconds = times(song.track(phrase.track)[index].seconds_alone(song.bpm))?;
        let part = phrase.beat.and_then(|beat| song.part_at(beat));
        let height = height(&config, width);
        let size = [width, height];
        let mut sheet = Sheet::new(seconds.len(), COLUMNS, size, GAP);
        let draw = |cards: &mut Cards, mut cloth: Option<&mut Backcloth>| {
            with_card(cards, size, &prepared, |card| {
                for (i, at) in seconds.iter().enumerate() {
                    let playing = Playing {
                        part,
                        ..Playing::new(index, *at)
                    };
                    let scene = show::phrase(&prepared, phrase.track, playing, None);
                    sheet.put(i, &on_wall(card.still(&scene)?, &mut cloth, None)?);
                }
                Ok(())
            })
        };
        let ((), of_loops) = self.with_text(&mut cards, size, (&behind, band), &seconds, draw)?;
        let png = png(&sheet.still)?;
        let took_ms = start.elapsed().as_millis();
        info!(song = prepared.title(), ?phrase.track, phrase.number, took_ms, "a phrase was drawn");
        Ok(Drawn {
            png,
            seconds,
            notes: prepared.notes.into_iter().chain(of_loops).collect(),
        })
    }

    /// Draws with a background that goes on by `seconds`. Returns also what is missing in it.
    fn with_cloth<T>(
        &self,
        cards: &mut Cards,
        size: [u32; 2],
        (lights, band): (&[Light], Band),
        seconds: &[f64],
        draw: impl FnOnce(&mut Cards, &mut Backcloth) -> Result<T, String>,
    ) -> Result<(T, Vec<String>), String> {
        let known = match self.films.known() {
            Some(known) => known,
            None if lights.iter().all(|light| light.file().is_none()) => Arc::default(),
            None => return Err(UNSEEN.into()),
        };
        let mixer = cards.mixer(size)?;
        let cloth = Backcloth::new(&mixer, &known, lights, seconds, band);
        let mut cloth = cloth.map_err(|e| e.to_string())?;
        let drawn = draw(cards, &mut cloth)?;
        let notes = cloth.notes;
        cards.mixers.insert(size, mixer);
        Ok((drawn, notes))
    }

    /// The same for a text, which may have nothing behind it.
    fn with_text<T>(
        &self,
        cards: &mut Cards,
        size: [u32; 2],
        (lights, band): (&[Light], Band),
        seconds: &[f64],
        draw: impl FnOnce(&mut Cards, Option<&mut Backcloth>) -> Result<T, String>,
    ) -> Result<(T, Vec<String>), String> {
        if lights.is_empty() {
            return Ok((draw(cards, None)?, Vec::new()));
        }
        self.with_cloth(cards, size, (lights, band), seconds, |cards, cloth| {
            draw(cards, Some(cloth))
        })
    }

    fn song(&self, library: &Library, phrase: &Phrase) -> Result<Song, String> {
        self.song_of(library, phrase.song, phrase.draft.clone())
    }

    /// The song that is saved, or a draft of it.
    fn song_of(
        &self,
        library: &Library,
        number: u16,
        draft: Option<String>,
    ) -> Result<Song, String> {
        let text = match draft {
            Some(draft) => draft,
            None => {
                let path = library.path_of(number).ok_or_else(|| no_file(number))?;
                std::fs::read_to_string(&path).map_err(|e| self.told(&path, &e))?
            }
        };
        let song = parse(&text)?;
        if song.number != number {
            return Err(format!("this is song {}, not {number}", song.number));
        }
        Ok(song)
    }

    fn name(&self, path: &Path) -> String {
        let inside = path.strip_prefix(&self.root).unwrap_or(path);
        inside.display().to_string()
    }

    fn told(&self, path: &Path, error: &std::io::Error) -> String {
        format!("{}: {error}", self.name(path))
    }
}

/// The song with only one of its phrases. A phrase is measured and placed for itself, so its
/// pictures are the same and nobody waits for the letters of the others.
pub fn alone(mut song: Song, track: Track, index: usize) -> Song {
    let (its, other) = match track {
        Track::Main => (&mut song.main, &mut song.second),
        Track::Second => (&mut song.second, &mut song.main),
    };
    other.clear();
    its.truncate(index + 1);
    its.drain(..index);
    song
}

/// A text as it looks on the wall: over the next picture of its background, or on black. What is
/// drawn live in the background follows the sound.
fn on_wall(
    text: Still,
    cloth: &mut Option<&mut Backcloth>,
    sound: Option<Sound>,
) -> Result<Still, GpuError> {
    Ok(match cloth {
        Some(cloth) => text.over(&cloth.drawn(sound)?),
        None => text.on_black(),
    })
}

/// What the drawings behind a song follow.
fn band(library: &Library, song: &Song) -> Band {
    Band {
        bpm: song.bpm,
        colours: Colours::of(library.theme(), &song.style),
    }
}

/// The time of each picture of a film.
fn times(count: u32) -> Vec<f64> {
    let times = (0..count).map(|i| f64::from(i) / f64::from(RATE));
    times.collect()
}

/// How many pictures a phrase has in a film, by its length in seconds.
fn pictures_in(length: f64) -> u32 {
    let count = (length * f64::from(RATE)).ceil();
    (count as u32).clamp(1, FILM_SECONDS * RATE)
}

/// How long the film of a phrase is, by the length of the phrase.
pub fn film_seconds(length: f64) -> f64 {
    f64::from(pictures_in(length)) / f64::from(RATE)
}

/// A song from outside.
pub fn parse(text: &str) -> Result<Song, String> {
    if text.len() > LARGEST {
        return Err(format!("the song has more than {LARGEST} bytes"));
    }
    let song = Song::from_toml(text).map_err(|e| e.to_string())?;
    for phrase in song.main.iter().chain(&song.second) {
        if phrase.letter_count() > LETTERS {
            return Err(format!(
                "phrase {} has more than {LETTERS} letters",
                phrase.number
            ));
        }
    }
    Ok(song)
}

fn no_file(song: u16) -> String {
    format!("there is no file of song {song} in songs")
}

/// Older versions of a song file have its name and the time when they were replaced. They do not
/// end with `.toml`, so nobody takes them for songs.
pub fn versions(path: &Path) -> std::io::Result<Vec<PathBuf>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let start = format!("{name}.2");
    let mut versions = Vec::new();
    for file in std::fs::read_dir(path.parent().unwrap_or(path))? {
        let file = file?;
        if file.file_name().to_string_lossy().starts_with(&start) {
            versions.push(file.path());
        }
    }
    Ok(versions)
}

/// Saves a text. Returns where the version before is.
fn save(path: &Path, text: &str) -> std::io::Result<Option<PathBuf>> {
    // One that cannot be read would be lost.
    match crate::files::read(path)? {
        Some(before) if before == text.as_bytes() => Ok(None),
        before => replace(path, before.as_deref(), text),
    }
}

/// Replaces the file in one step, so that nobody reads a half of it, not even after the computer
/// was switched off, and keeps the version before beside it.
fn replace(path: &Path, before: Option<&[u8]>, text: &str) -> std::io::Result<Option<PathBuf>> {
    let beside = |end: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(end);
        PathBuf::from(name)
    };
    let kept = before.map(|_| beside(&format!(".{}", file::stamp(OffsetDateTime::now_utc()))));
    let written = match (&kept, before) {
        (Some(kept), Some(before)) => file::write(kept, before),
        _ => Ok(()),
    };
    let replaced = written.and_then(|()| file::replace(path, text));
    if let (Err(_), Some(kept)) = (&replaced, &kept) {
        // What a failed attempt leaves would look like an older version. The file may not be
        // there, and the reason to tell is the first one.
        let _ = std::fs::remove_file(kept);
    }
    replaced.map(|()| kept)
}

/// The height that belongs to a width in the shape of the wall. A graphics card has its limits,
/// and only a wall nobody has would reach them.
fn height(config: &Config, width: u32) -> u32 {
    let height = f64::from(width) * f64::from(config.height) / f64::from(config.width);
    (height.round() as u32).clamp(16, 4096)
}

/// Draws a song on the card for pictures of a size. A card that fails is not put back, so the
/// next drawing opens a new one.
fn with_card<T>(
    cards: &mut Cards,
    size: [u32; 2],
    song: &Prepared,
    draw: impl FnOnce(&mut Renderer) -> Result<T, GpuError>,
) -> Result<T, String> {
    let told = |e: GpuError| e.to_string();
    let mut renderer = match cards.remove(&size)? {
        Some(mut open) => {
            let letters = open.loader().load(&song.content).map_err(told)?;
            open.change(letters);
            open
        }
        None => {
            let start = Instant::now();
            let [width, height] = size;
            let opened = Renderer::new(&song.content, width, height).map_err(told)?;
            let took_ms = start.elapsed().as_millis();
            info!(width, height, took_ms, "a card is open for pictures");
            opened
        }
    };
    let drawn = draw(&mut renderer).map_err(told)?;
    cards.insert(size, renderer);
    Ok(drawn)
}

/// Pictures of one size in reading order on one large one.
struct Sheet {
    still: Still,
    /// How many stand next to each other.
    columns: usize,
    size: [usize; 2],
    gap: usize,
}

impl Sheet {
    fn new(count: usize, columns: usize, size: [u32; 2], gap: usize) -> Sheet {
        let columns = columns.min(count);
        let rows = count.div_ceil(columns.max(1));
        let size = size.map(|size| size as usize);
        let all = |count: usize, one: usize| count * one + count.saturating_sub(1) * gap;
        let [width, height] = [all(columns, size[0]), all(rows, size[1])];
        let still = Still {
            width: width as u32,
            height: height as u32,
            rgba: [96, 96, 96, 255].repeat(width * height),
        };
        Sheet {
            still,
            columns,
            size,
            gap,
        }
    }

    fn put(&mut self, place: usize, picture: &Still) {
        let [width, height] = self.size.map(|size| size + self.gap);
        let (left, top) = (place % self.columns * width, place / self.columns * height);
        let line = self.still.width as usize;
        for (y, row) in picture.rgba.chunks_exact(self.size[0] * 4).enumerate() {
            let at = ((top + y) * line + left) * 4;
            self.still.rgba[at..at + row.len()].copy_from_slice(row);
        }
    }
}

fn png(picture: &Still) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    let written = picture.write_png(&mut png);
    written.map_err(|e| e.to_string())?;
    Ok(png)
}

fn jpeg(picture: &Still) -> Result<Vec<u8>, String> {
    let too_large = |_| format!("{} x {} is too large", picture.width, picture.height);
    let width = u16::try_from(picture.width).map_err(too_large)?;
    let height = u16::try_from(picture.height).map_err(too_large)?;
    let mut jpeg = Vec::new();
    jpeg_encoder::Encoder::new(&mut jpeg, QUALITY)
        .encode(&picture.rgba, width, height, ColorType::Rgba)
        .map_err(|e| e.to_string())?;
    Ok(jpeg)
}

#[cfg(test)]
mod tests;
