//! Where songs are written from outside: an AI reads them, writes them and looks at their phrases.
//!
//! A song is named by its number and nothing else, so no name from outside can lead out of the
//! folder `songs`. Every step opens the library again: it sees the files, the theme and the fonts
//! as they are now, and it cannot disturb the one that is drawn.

use crate::config::Config;
use crate::library::{Library, Listed, Prepared};
use crate::show;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use time::OffsetDateTime;
use tracing::info;
use ws_api::PowerState;
use ws_engine::{GpuError, Renderer, Still};
use ws_model::{Song, Track};

/// The width of one picture alone, and of one in a row.
const WIDTH: [u32; 2] = [1280, 480];
/// As many as fit next to each other in a row; the others go under them.
const COLUMNS: usize = 4;
/// Between two pictures of a row: the wall is black, so their edges would not be seen.
const GAP: usize = 4;
const MOST: u32 = 12;
/// No phrase is on for so long.
const LONGEST: f64 = 3600.0;
/// Bytes of a song file and letters of one phrase: far more than a song has (30 kB and 100). The
/// time to place the letters grows much faster than their number, so a mistake in a text could
/// keep the PC of the wall busy for minutes.
const LARGEST: usize = 256 * 1024;
const LETTERS: usize = 500;

pub struct Bench {
    root: PathBuf,
    /// One at a time: two writers would lose a version, and two drawings the graphics card needs
    /// for the wall.
    busy: Mutex<Cards>,
}

/// The graphics card, opened for pictures of a size. It stays open: every opening holds up the
/// card for about 40 ms, and with it the picture for the wall. Only while wall-songs is off it is
/// not even opened.
#[derive(Default)]
struct Cards {
    off: bool,
    open: BTreeMap<[u32; 2], Renderer>,
}

impl Cards {
    fn remove(&mut self, size: &[u32; 2]) -> Result<Option<Renderer>, String> {
        if self.off {
            return Err("wall-songs is off: until somebody turns it on, nothing is drawn".into());
        }
        Ok(self.open.remove(size))
    }

    fn insert(&mut self, size: [u32; 2], renderer: Renderer) {
        self.open.insert(size, renderer);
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    pub song: u16,
    /// The text of a song that is not saved, instead of the saved one.
    pub draft: Option<String>,
    pub track: Track,
    pub number: u16,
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
        let busy = Mutex::default();
        Bench { root, busy }
    }

    fn alone(&self) -> MutexGuard<'_, Cards> {
        self.busy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Off gives the graphics card back, after the drawing that may be running.
    pub fn switch(&self, state: PowerState) {
        let mut cards = self.alone();
        cards.off = state == PowerState::Off;
        if cards.off {
            cards.open.clear();
        }
    }

    fn open(&self) -> Result<(Config, Library), String> {
        let config = Config::load(&self.root)?;
        let library = Library::open(&self.root, &config)?;
        Ok((config, library))
    }

    pub fn list(&self) -> Result<Vec<Listed>, String> {
        Ok(self.open()?.1.list())
    }

    /// The text of a song file, or of the version that many steps before it.
    pub fn read(&self, song: u16, back: u32) -> Result<String, String> {
        let path = self.open()?.1.path_of(song);
        let path = path.ok_or_else(|| no_file(song))?;
        let path = match back.checked_sub(1) {
            None => path,
            Some(older) => {
                let mut versions = versions(&path).map_err(|e| self.told(&path, &e))?;
                let count = versions.len();
                versions.sort_unstable();
                let version = versions.into_iter().rev().nth(older as usize);
                version.ok_or_else(|| format!("song {song} has {count} older versions"))?
            }
        };
        std::fs::read_to_string(&path).map_err(|e| self.told(&path, &e))
    }

    /// Saves a song that can be drawn, over its file when it has one; the version before is kept
    /// beside it. The number is the one in the text.
    pub fn write(&self, text: &str) -> Result<Written, String> {
        let _alone = self.alone();
        let song = parse(text)?;
        let number = song.number;
        let library = self.open()?.1;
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
        let index = show::place(song, phrase.track, phrase.number)?;
        let seconds = times(song.track(phrase.track)[index].seconds_alone(song.bpm))?;
        let height = height(&config, width);
        let size = [width, height];
        let pictures = pictures(&mut cards, size, &prepared, (phrase.track, index), &seconds)?;
        let mut png = Vec::new();
        let written = sheet(&pictures, COLUMNS).write_png(&mut png);
        written.map_err(|e| e.to_string())?;
        let took_ms = start.elapsed().as_millis();
        info!(song = prepared.title(), ?phrase.track, phrase.number, took_ms, "a phrase was drawn");
        Ok(Drawn {
            png,
            seconds,
            notes: prepared.notes,
        })
    }

    fn song(&self, library: &Library, phrase: &Phrase) -> Result<Song, String> {
        let number = phrase.song;
        let text = match &phrase.draft {
            Some(draft) => draft.clone(),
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

/// A song from outside.
fn parse(text: &str) -> Result<Song, String> {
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
fn versions(path: &Path) -> std::io::Result<Vec<PathBuf>> {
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
    let new = beside(".new");
    let kept = before.map(|_| beside(&format!(".{}", stamp(OffsetDateTime::now_utc()))));
    let replaced = write(&new, text.as_bytes())
        .and_then(|()| match (&kept, before) {
            (Some(kept), Some(before)) => write(kept, before),
            _ => Ok(()),
        })
        .and_then(|()| std::fs::rename(&new, path));
    if replaced.is_err() {
        // What a failed attempt leaves would look like an older version. The file may not be
        // there, and the reason to tell is the first one.
        for left in [&Some(new), &kept].into_iter().flatten() {
            let _ = std::fs::remove_file(left);
        }
    }
    replaced.map(|()| kept)
}

/// Writes a file as far as the disk.
fn write(path: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(text)?;
    file.sync_all()
}

/// A time that can stand in the name of a file on every system; a later one is sorted after it.
fn stamp(at: OffsetDateTime) -> String {
    let (hour, minute, second, micro) = at.time().as_hms_micro();
    let date = at.date();
    format!("{date}T{hour:02}-{minute:02}-{second:02}.{micro:06}Z")
}

/// The height that belongs to a width in the shape of the wall. A graphics card has its limits,
/// and only a wall nobody has would reach them.
fn height(config: &Config, width: u32) -> u32 {
    let height = f64::from(width) * f64::from(config.height) / f64::from(config.width);
    (height.round() as u32).clamp(16, 4096)
}

/// A card that fails is not put back, so the next drawing opens a new one.
fn pictures(
    cards: &mut Cards,
    size: [u32; 2],
    song: &Prepared,
    phrase: (Track, usize),
    seconds: &[f64],
) -> Result<Vec<Still>, String> {
    let told = |e: GpuError| e.to_string();
    let mut renderer = match cards.remove(&size)? {
        Some(mut open) => {
            let letters = open.loader().load(&song.content).map_err(told)?;
            open.change(letters);
            open
        }
        None => Renderer::new(&song.content, size[0], size[1]).map_err(told)?,
    };
    let mut pictures = Vec::new();
    for at in seconds {
        let picture = renderer.still(&show::phrase(song, phrase, *at, None));
        pictures.push(picture.map_err(told)?.on_black());
    }
    cards.insert(size, renderer);
    Ok(pictures)
}

/// Pictures of one size in reading order on one sheet.
fn sheet(pictures: &[Still], columns: usize) -> Still {
    let [width, height] = pictures.first().map_or([0; 2], |picture| {
        [picture.width, picture.height].map(|size| size as usize)
    });
    let columns = columns.min(pictures.len());
    let rows = pictures.len().div_ceil(columns.max(1));
    let size = |count: usize, one: usize| count * one + count.saturating_sub(1) * GAP;
    let [all_width, all_height] = [size(columns, width), size(rows, height)];
    let mut rgba = [96, 96, 96, 255].repeat(all_width * all_height);
    for (i, picture) in pictures.iter().enumerate() {
        let (left, top) = (i % columns * (width + GAP), i / columns * (height + GAP));
        for (y, row) in picture.rgba.chunks_exact(width * 4).enumerate() {
            let at = ((top + y) * all_width + left) * 4;
            rgba[at..at + row.len()].copy_from_slice(row);
        }
    }
    Still {
        width: all_width as u32,
        height: all_height as u32,
        rgba,
    }
}

#[cfg(test)]
mod tests;
