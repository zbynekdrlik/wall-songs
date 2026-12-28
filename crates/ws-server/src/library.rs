//! Everything that can be shown, made ready for drawing: the song files of the root folder and
//! presentations of Presenter. A file that changes is read again; one that cannot be used is
//! named and stops nobody: its last good version stays.

use crate::behind::Behind;
use crate::choices::Choices;
use crate::config::Config;
use crate::cues::Want;
use crate::decks::Decks;
use crate::event::{File as Said, Files};
use crate::sung::{kept, over};
use crate::texts::{Texts, key_of, song_of};
use crate::times::milliseconds;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};
use tracing::{info, warn};
use ws_api::prepare::Track as Named;
use ws_api::{ChosenBy, Songs};
use ws_engine::{Content, Fonts};
use ws_model::motion::Uses;
use ws_model::{Background, Calm, Colours, Course, LedBy, Phrase, Score, Song, Theme, Wall};
use ws_rig::ableset::Words;
use ws_rig::presenter::Presentation;

pub(crate) const SAMPLE_SONG: &str = include_str!("../../../assets/sample/song.toml");
pub(crate) const SAMPLE_THEME: &str = include_str!("../../../assets/sample/theme.toml");

/// A song that can be drawn.
pub struct Prepared {
    pub content: Content,
    /// For playing by itself.
    pub score: Score,
    /// What is done differently than the song and the theme ask.
    pub notes: Vec<String>,
}

impl Prepared {
    pub fn song(&self) -> &Song {
        self.content.song()
    }

    pub fn title(&self) -> String {
        match self.song() {
            // A text of Presenter that is not a song of the band.
            Song {
                number: 0, title, ..
            } => title.clone(),
            Song { number, title, .. } => format!("{number} {title}"),
        }
    }
}

/// A file that is read when it is new or changed.
struct Watched {
    path: PathBuf,
    /// Time and length when it was read; `Some(None)` when it was not there.
    seen: Option<Option<(SystemTime, u64)>>,
}

impl Watched {
    fn new(path: PathBuf) -> Watched {
        Watched { path, seen: None }
    }

    /// The text, or why there is none; `None` when nothing changed since the last time.
    fn news(&mut self) -> Option<std::io::Result<String>> {
        let now = std::fs::metadata(&self.path)
            .ok()
            .and_then(|file| Some((file.modified().ok()?, file.len())));
        if self.seen == Some(now) {
            return None;
        }
        self.seen = Some(now);
        Some(std::fs::read_to_string(&self.path))
    }
}

/// Something that can be shown.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// The built-in sample.
    Sample,
    /// A song file by its path.
    File(PathBuf),
    /// A presentation by its id.
    Text(String),
}

/// What there is, and what is meant by a wish.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub keys: BTreeSet<Key>,
    pub alone: Option<Key>,
    pub decks: Decks,
    /// The song files that notes can ask for, by the number of the song.
    pub songs: BTreeMap<u16, InFile>,
    /// The presentations by their ids.
    pub texts: BTreeMap<String, InPresenter>,
    /// The theme as its file says it, for showing its types of animation.
    pub theme: Arc<str>,
    /// The names of these types.
    pub types: Vec<String>,
    /// The type of a text nobody says anything else about.
    pub usual: (String, ChosenBy),
    /// So many beats a background takes to come over the one before.
    pub background_fade: f64,
    /// How a background is after its song.
    pub calm: Calm,
    /// What the wall shows of the picture.
    pub wall: Wall,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InPresenter {
    pub presentation: Arc<Presentation>,
    /// The type of animation; `None` when the song file has motions of its own.
    pub kind: Option<String>,
    pub chosen_by: ChosenBy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InFile {
    pub key: Key,
    /// Phrases that notes start. Without them a file only says how the text of Presenter looks
    /// and moves.
    pub has_phrases: bool,
    pub backgrounds: Arc<[Background]>,
    pub course: Arc<Course>,
    /// Those of the backgrounds that are drawn for it.
    pub colours: Colours,
}

impl InFile {
    fn of(key: Key, song: &Song, theme: &Theme) -> InFile {
        let has_phrases = !(song.main.is_empty() && song.second.is_empty());
        InFile {
            key,
            has_phrases: song.led_by == LedBy::Notes && has_phrases,
            backgrounds: song.background.as_slice().into(),
            course: Arc::new(song.course.clone()),
            colours: Colours::of(theme, &song.style),
        }
    }
}

impl Index {
    /// This song and nothing else. Its deck has its number.
    pub fn only(song: &Song, theme: &Theme) -> Index {
        let file = InFile::of(Key::Sample, song, theme);
        Index {
            decks: Decks::only(song.number),
            songs: BTreeMap::from([(song.number, file)]),
            background_fade: theme.background_fade,
            calm: theme.calm,
            ..Index::default()
        }
    }

    pub fn key(&self, want: &Want) -> Option<&Key> {
        match want {
            Want::Alone => self.alone.as_ref(),
            Want::Unknown | Want::Deck(_) => None,
            Want::Phrases(number) => self.songs.get(number).map(|song| &song.key),
            // The keys are kept as they are, so one is looked up rather than made.
            Want::Text { .. } => self.keys.get(&Key::Text(self.text(want)?.0.clone())),
        }
    }

    /// The presentation that is meant by a wish and its id.
    pub fn text(&self, want: &Want) -> Option<(&String, &InPresenter)> {
        let Want::Text { id, number } = want else {
            return None;
        };
        let by_id = id.as_ref().and_then(|id| self.texts.get_key_value(id));
        by_id.or_else(|| {
            let is_it = |text: &InPresenter| text.presentation.number == *number;
            let mut texts = self.texts.iter();
            texts.find(|(_, text)| number.is_some() && is_it(text))
        })
    }

    /// The song that the note of a deck asks for. Without a line in the table it has to be a song
    /// that is here: for one that is not, the slide that is on counts at once.
    pub fn song_in(&self, deck: u16) -> Option<u16> {
        let mut texts = self.texts.values();
        let mut is_here = |song: &u16| {
            let is_it = |text: &InPresenter| text.presentation.number == Some(*song);
            self.songs.contains_key(song) || texts.any(is_it)
        };
        let usual = || self.decks.usual(deck).filter(&mut is_here);
        self.decks.song(deck).or_else(usual)
    }

    pub fn has_background(&self, behind: Behind) -> bool {
        let song = self.songs.get(&behind.song);
        song.is_some_and(|song| {
            song.backgrounds
                .iter()
                .any(|one| one.number == behind.number)
        })
    }

    pub fn has_phrases(&self, number: u16) -> bool {
        self.songs.get(&number).is_some_and(|song| song.has_phrases)
    }

    /// Whether the course of a song starts its phrases, whoever does when it does not.
    pub fn has_texts_in_course(&self, number: u16) -> bool {
        let song = self.songs.get(&number);
        song.is_some_and(|song| song.course.has_texts())
    }
}

/// A song on its way to the graphics card.
#[derive(Default)]
struct Item {
    /// Read, but not prepared yet.
    next: Option<Song>,
    /// Prepared, but not on the graphics card yet.
    ready: Option<Arc<Prepared>>,
    /// The version on the graphics card.
    loaded: Option<Arc<Prepared>>,
    problem: Option<String>,
}

impl Item {
    /// The newest version that could be read.
    fn song(&self) -> Option<&Song> {
        let prepared = self.ready.as_ref().or(self.loaded.as_ref());
        self.next.as_ref().or(prepared.map(|p| p.song()))
    }

    fn is_waiting(&self) -> bool {
        self.next.is_some() || self.ready.is_some()
    }
}

/// A song file and what became of it.
struct File {
    file: Watched,
    /// The number of the song as the file said it last; before that, as its name says it.
    number: Option<u16>,
    item: Item,
}

/// A presentation and what became of it.
struct Text {
    presentation: Arc<Presentation>,
    item: Item,
}

/// A song file in a list. One that cannot be read has no title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub number: Option<u16>,
    pub title: Option<String>,
    pub phrases: usize,
    /// Its path from the root folder.
    pub file: String,
}

/// The phrases of a song file that the slides of Presenter start. None when the operator chose a
/// type of animation for this very song.
fn tuned(file: Option<&Song>, by: ChosenBy) -> Vec<Phrase> {
    let ours = |file: &&Song| file.led_by == LedBy::Presenter && by != ChosenBy::Song;
    let Some(file) = file.filter(ours) else {
        return Vec::new();
    };
    // A type for all songs takes the place of the motion of the file, but not here.
    let own = |phrase: &Phrase| phrase.motion.clone().or_else(|| file.motion.clone());
    let phrases = file.main.iter().map(|phrase| Phrase {
        motion: own(phrase),
        ..phrase.clone()
    });
    phrases.collect()
}

pub(crate) fn prepare(song: Song, theme: &Theme, fonts: &Fonts) -> Result<Prepared, String> {
    let score = Score::straight(&song);
    let content = Content::prepare(song, theme, fonts).map_err(|e| e.to_string())?;
    let notes = content.notes().to_vec();
    Ok(Prepared {
        content,
        score,
        notes,
    })
}

pub struct Library {
    root: PathBuf,
    /// The song that plays by itself until the first note.
    alone: Option<PathBuf>,
    /// The built-in one, for a new installation without any song.
    sample: Item,
    /// By path: those of the folder `songs`, and `alone` wherever it is.
    files: BTreeMap<PathBuf, File>,
    /// By the id of the presentation.
    texts: BTreeMap<String, Text>,
    folder_problem: Option<String>,
    theme_file: Watched,
    /// The configuration names the file, so it has to be there.
    theme_named: bool,
    theme: Theme,
    /// What the file of the theme says.
    theme_text: Arc<str>,
    theme_problem: Option<String>,
    choices: Choices,
    decks_file: Watched,
    decks: Decks,
    decks_problem: Option<String>,
    sung_file: Watched,
    /// When each word is sung, as the band's set has it. That counts before what a song file says.
    sung: Words,
    fonts: Fonts,
    font_problems: Vec<String>,
}

impl Library {
    /// Reads everything; nothing is prepared yet. Without a usable theme there is no picture at
    /// all, so that is an error here.
    pub fn open(root: &Path, config: &Config) -> Result<Library, String> {
        let mut fonts = Fonts::built_in();
        let mut font_problems = Vec::new();
        let directory = root.join("fonts");
        if directory.is_dir() {
            let broken = fonts
                .add_directory(&directory)
                .map_err(|e| format!("{}: {e}", directory.display()))?;
            font_problems.extend(broken.iter().map(|file| format!("{file} is not a font")));
        }
        let sample = Song::from_toml(SAMPLE_SONG).map_err(|e| e.to_string())?;
        let mut library = Library {
            root: root.into(),
            alone: config.song.clone(),
            sample: Item {
                next: Some(sample),
                ..Item::default()
            },
            files: BTreeMap::new(),
            texts: BTreeMap::new(),
            folder_problem: None,
            theme_file: Watched::new(config.theme_file(root)),
            theme_named: config.theme.is_some(),
            theme: Theme::from_toml(SAMPLE_THEME).map_err(|e| e.to_string())?,
            theme_text: SAMPLE_THEME.into(),
            theme_problem: None,
            choices: Choices::default(),
            decks_file: Watched::new(root.join(Decks::FILE)),
            decks: Decks::default(),
            decks_problem: None,
            sung_file: Watched::new(root.join(kept::FILE)),
            sung: Words::new(),
            fonts,
            font_problems,
        };
        library.look();
        match library.theme_problem.take() {
            Some(problem) => Err(problem),
            None => Ok(library),
        }
    }

    /// Reads what is new or changed; `true` when there was something.
    pub fn look(&mut self) -> bool {
        let theme = self.look_at_theme();
        let decks = self.look_at_decks();
        self.look_at_sung();
        let songs = self.look_at_songs();
        if songs || theme {
            self.renew_texts();
        }
        theme || decks || songs
    }

    /// Takes over the presentations to keep ready and how they move; others are let go. `true`
    /// when something is new.
    pub fn set_texts(&mut self, texts: &Texts) -> bool {
        self.choices.clone_from(&texts.choices);
        let before = self.texts.len();
        self.texts.retain(|id, _| texts.iter().any(|t| t.id == *id));
        let mut changed = self.texts.len() != before;
        for presentation in texts.iter() {
            let text = self
                .texts
                .entry(presentation.id.clone())
                .or_insert_with(|| {
                    changed = true;
                    Text {
                        presentation: presentation.clone(),
                        item: Item::default(),
                    }
                });
            text.presentation = presentation.clone();
        }
        self.renew_texts() || changed
    }

    /// Makes the songs of the presentations again where they or their files changed.
    fn renew_texts(&mut self) -> bool {
        let mut changed = false;
        let songs: Vec<(String, Song)> = self
            .texts
            .iter()
            .map(|(id, text)| {
                let file = text.presentation.number.and_then(|n| self.file_of(n));
                let file = file.and_then(|path| self.files[&path].item.song());
                let (_, motion, by) = self.type_for(&self.choices, &text.presentation, file);
                let tuned = tuned(file, by);
                // The passages belong to the motions of the file: a type that the operator chose
                // instead of those is meant for the whole song.
                let as_written = by == ChosenBy::Nobody || !tuned.is_empty();
                let parts = file.filter(|_| as_written).map(|file| &file.part[..]);
                let parts = parts.unwrap_or_default();
                (
                    id.clone(),
                    song_of(&text.presentation, file, motion, &tuned, parts),
                )
            })
            .collect();
        for (id, song) in songs {
            let text = self.texts.get_mut(&id).map(|text| &mut text.item);
            if let Some(item) = text.filter(|item| item.song() != Some(&song)) {
                (item.next, item.problem) = (Some(song), None);
                changed = true;
            }
        }
        changed
    }

    /// The motions of a song as long as only its slides are there, and who chose them.
    pub fn moves_of<'a>(
        &'a self,
        choices: &Choices,
        presentation: &Presentation,
    ) -> (&'a Uses, ChosenBy) {
        let file = presentation.number.and_then(|number| self.written(number));
        let (_, motion, by) = self.type_for(choices, presentation, file);
        (motion, by)
    }

    /// How a text of Presenter moves: what the operator chose, then what the song file says, then
    /// the first type of the theme. With the name of the type, if it is one, and who said it.
    fn type_for<'a>(
        &'a self,
        choices: &Choices,
        presentation: &Presentation,
        file: Option<&'a Song>,
    ) -> (Option<&'a str>, &'a Uses, ChosenBy) {
        let chosen = choices.of(&key_of(presentation));
        let chosen = chosen.map(|(name, alone)| match alone {
            true => (name, ChosenBy::Song),
            false => (name, ChosenBy::All),
        });
        let written = file.and_then(|file| file.kind.as_deref());
        let written = written.map(|name| (name, ChosenBy::Nobody));
        // A type that is not in this theme says nothing; another event can have other ones.
        let mut named = chosen.into_iter().chain(written);
        let named = named.find_map(|(name, by)| Some((self.theme.type_of(name)?, by)));
        let own = file.and_then(|file| file.motion.as_ref());
        match (named, own) {
            (Some((kind, by)), _) => (Some(&kind.name), &kind.motion, by),
            (None, Some(own)) => (None, own, ChosenBy::Nobody),
            (None, None) => {
                let usual = &self.theme.types[0];
                (Some(&usual.name), &usual.motion, ChosenBy::Nobody)
            }
        }
    }

    fn look_at_theme(&mut self) -> bool {
        let Some(news) = self.theme_file.news() else {
            return false;
        };
        let news = match news {
            // Nobody has made a style for the event yet, or it was taken away again.
            Err(e) if e.kind() == ErrorKind::NotFound && !self.theme_named => {
                Ok(SAMPLE_THEME.to_string())
            }
            news => news,
        };
        let theme = news.map_err(|e| e.to_string()).and_then(|text| {
            let theme = Theme::from_toml(&text).map_err(|e| e.to_string())?;
            Ok((theme, text.into()))
        });
        match theme {
            Ok((theme, text)) => {
                (self.theme, self.theme_text, self.theme_problem) = (theme, text, None);
                // Another style is another picture of every song.
                let files = self.files.values_mut().map(|file| &mut file.item);
                let texts = self.texts.values_mut().map(|text| &mut text.item);
                for item in files.chain(texts).chain([&mut self.sample]) {
                    item.next = item.song().cloned();
                }
            }
            Err(e) => {
                let file = self.path_name(&self.theme_file.path);
                self.theme_problem = Some(told(&file, &e));
            }
        }
        true
    }

    fn look_at_decks(&mut self) -> bool {
        let Some(news) = self.decks_file.news() else {
            return false;
        };
        let read = news.map_err(|e| e.to_string());
        match read.and_then(|text| Decks::parse(&text)) {
            Ok(decks) => (self.decks, self.decks_problem) = (decks, None),
            // What was read before still counts.
            Err(e) => self.decks_problem = Some(told(Decks::FILE, &e)),
        }
        true
    }

    /// Gives a song the times that the band's set has for it, as [`over`] does.
    pub fn time(&self, song: &mut Song) -> Option<Vec<(Named, f64)>> {
        over(song, self.sung.get(&song.number)?)
    }

    /// The songs whose words are at other places now are read again.
    fn look_at_sung(&mut self) {
        let sung = match self.sung_file.news() {
            None => return,
            Some(Err(e)) if e.kind() == ErrorKind::NotFound => Words::new(),
            Some(news) => match news
                .map_err(|e| e.to_string())
                .and_then(|t| kept::parse(&t))
            {
                Ok(sung) => sung,
                Err(why) => return warn!(file = kept::FILE, why, "it cannot be read"),
            },
        };
        for file in self.files.values_mut() {
            let of = |sung: &Words| file.number.and_then(|number| sung.get(&number).cloned());
            if of(&sung) != of(&self.sung) {
                file.file.seen = None;
            }
        }
        self.sung = sung;
    }

    fn look_at_songs(&mut self) -> bool {
        let folder = self.root.join("songs");
        let mut paths = match songs_in(&folder) {
            Ok(paths) => {
                self.folder_problem = None;
                paths
            }
            Err(e) => {
                // Nothing is known about the files then; what is prepared stays.
                self.folder_problem = Some(told("songs", &e.to_string()));
                return true;
            }
        };
        paths.extend(self.alone.clone());
        let before = self.files.len();
        self.files.retain(|path, _| paths.contains(path));
        let mut changed = self.files.len() != before;
        for path in paths {
            let name = self.path_name(&path);
            let file = self.files.entry(path.clone()).or_insert_with(|| File {
                number: number_in(&path),
                file: Watched::new(path),
                item: Item::default(),
            });
            let Some(news) = file.file.news() else {
                continue;
            };
            changed = true;
            let song = news
                .map_err(|e| e.to_string())
                .and_then(|text| Song::from_toml(&text).map_err(|e| e.to_string()));
            file.number = song.as_ref().map(|song| song.number).ok().or(file.number);
            let item = &mut file.item;
            (item.next, item.problem) = match song {
                Ok(mut song) => {
                    if let Some(words) = self.sung.get(&song.number) {
                        over(&mut song, words);
                    }
                    (Some(song), None)
                }
                Err(e) => (None, Some(e)),
            };
            if let Some(problem) = &item.problem {
                warn!(file = name, problem, "a song that cannot be used");
            }
        }
        changed
    }

    fn file_of(&self, number: u16) -> Option<PathBuf> {
        let mut files = self.in_folder();
        let is_it = |song: &Song| song.number == number;
        let found = files.find(|(_, file)| file.item.song().is_some_and(is_it));
        found.map(|(path, _)| path.clone())
    }

    /// The files that notes can ask for: those of the folder `songs`.
    fn in_folder(&self) -> impl Iterator<Item = (&PathBuf, &File)> {
        let folder = self.root.join("songs");
        let files = self.files.iter();
        files.filter(move |(path, _)| path.parent() == Some(folder.as_path()))
    }

    /// Everything beside the sample.
    fn items(&self) -> impl Iterator<Item = (Key, &Item)> {
        let files = self.files.iter();
        let files = files.map(|(path, file)| (Key::File(path.clone()), &file.item));
        let texts = self.texts.iter();
        // The texts first: Presenter has just asked for them.
        texts
            .map(|(id, text)| (Key::Text(id.clone()), &text.item))
            .chain(files)
    }

    fn item(&self, key: &Key) -> Option<&Item> {
        match key {
            Key::Sample => Some(&self.sample),
            Key::File(path) => self.files.get(path).map(|file| &file.item),
            Key::Text(id) => self.texts.get(id).map(|text| &text.item),
        }
    }

    fn item_mut(&mut self, key: &Key) -> Option<&mut Item> {
        match key {
            Key::Sample => Some(&mut self.sample),
            Key::File(path) => self.files.get_mut(path).map(|file| &mut file.item),
            Key::Text(id) => self.texts.get_mut(id).map(|text| &mut text.item),
        }
    }

    pub fn index(&self) -> Index {
        let sample = self.files.is_empty().then_some(Key::Sample);
        let alone = self.alone.clone().map(Key::File).or(sample);
        let mut songs = BTreeMap::new();
        for (path, file) in self.in_folder() {
            if let Some(song) = file.item.song() {
                // The first one counts; the state names the others.
                let file = || InFile::of(Key::File(path.clone()), song, &self.theme);
                songs.entry(song.number).or_insert_with(file);
            }
        }
        let keys = self.items().map(|(key, _)| key);
        let texts = self.texts.iter();
        Index {
            keys: keys.chain(alone.clone()).collect(),
            alone,
            decks: self.decks.clone(),
            songs,
            texts: texts
                .map(|(id, Text { presentation, .. })| {
                    let file = presentation.number.and_then(|n| self.file_of(n));
                    let file = file.and_then(|path| self.files[&path].item.song());
                    let (kind, _, chosen_by) = self.type_for(&self.choices, presentation, file);
                    let kind = kind.filter(|_| tuned(file, chosen_by).is_empty());
                    let text = InPresenter {
                        presentation: presentation.clone(),
                        kind: kind.map(String::from),
                        chosen_by,
                    };
                    (id.clone(), text)
                })
                .collect(),
            background_fade: self.theme.background_fade,
            calm: self.theme.calm,
            wall: self.theme.wall,
            theme: self.theme_text.clone(),
            types: self.theme.types.iter().map(|t| t.name.clone()).collect(),
            usual: match self.choices.all().and_then(|name| self.theme.type_of(name)) {
                Some(all) => (all.name.clone(), ChosenBy::All),
                None => (self.theme.types[0].name.clone(), ChosenBy::Nobody),
            },
        }
    }

    /// What is meant by a wish, if it is there.
    pub fn key(&self, want: &Want) -> Option<Key> {
        self.index().key(want).cloned()
    }

    /// Why the wanted song cannot be shown; `None` when it can, now or soon, and when nothing is
    /// to be shown.
    pub fn why(&self, want: &Want) -> Option<String> {
        if let Some(key) = self.key(want) {
            let item = self.item(&key)?;
            let problem = item.problem.as_ref().filter(|_| item.song().is_none())?;
            return Some(told(&self.name(&key), problem));
        }
        match want {
            Want::Alone | Want::Text { number: None, .. } => None,
            Want::Unknown => Some("the song is not known, its note has not come yet".into()),
            Want::Deck(deck) => Some(format!("deck {deck} has no song in {}", Decks::FILE)),
            Want::Phrases(number) => Some(format!("there is no usable file of song {number}")),
            Want::Text {
                number: Some(number),
                ..
            } => Some(format!(
                "there is no usable file of song {number} with phrases, \
                 and Presenter does not have it on"
            )),
        }
    }

    /// Whether there is something newer than what is on the graphics card.
    pub fn is_waiting(&self, key: &Key) -> bool {
        self.item(key).is_some_and(Item::is_waiting)
    }

    /// The next one with something to prepare or to load.
    pub fn next(&self) -> Option<Key> {
        let waiting = self.items().find(|(_, item)| item.is_waiting());
        waiting.map(|(key, _)| key)
    }

    /// The newest version, prepared now if it was not before; this takes a while. `None` when it
    /// cannot be used; the state says why.
    pub fn prepared(&mut self, key: &Key) -> Option<Arc<Prepared>> {
        if let Some(song) = self.item_mut(key)?.next.take() {
            let name = self.name(key);
            let start = Instant::now();
            let ready = prepare(song, &self.theme, &self.fonts);
            let item = self.item_mut(key)?;
            match ready {
                Ok(ready) => {
                    let after_ms = milliseconds(start.elapsed());
                    info!(name, song = ready.title(), after_ms, "song prepared");
                    for note in &ready.notes {
                        warn!(name, note, "not exactly as written");
                    }
                    item.ready = Some(Arc::new(ready));
                }
                Err(e) => {
                    warn!(name, problem = e, "a song that cannot be used");
                    item.problem = Some(e);
                }
            }
        }
        let item = self.item(key)?;
        item.ready.as_ref().or(item.loaded.as_ref()).cloned()
    }

    /// The song to show, prepared now if it was not before.
    pub fn song(&mut self, want: &Want) -> Result<Option<Arc<Prepared>>, String> {
        let song = self.key(want).and_then(|key| self.prepared(&key));
        // A song that is there never has a reason why it cannot be shown.
        self.why(want).map_or(Ok(song), Err)
    }

    /// The song is on the graphics card, or cannot be put there for the reason in `failed`. It is
    /// tried again when it changes.
    pub fn loaded(&mut self, key: &Key, song: &Arc<Prepared>, failed: Option<String>) {
        let Some(item) = self.item_mut(key) else {
            return;
        };
        item.ready = None;
        match failed {
            None => item.loaded = Some(song.clone()),
            Some(e) => item.problem = Some(e),
        }
    }

    /// A song without a text: what is drawn when there is nothing to show.
    pub fn nothing(&self) -> Result<Arc<Prepared>, String> {
        let song = Song::from_toml("number = 0\ntitle = \"\"\nbpm = 60");
        let song = song.map_err(|e| e.to_string())?;
        prepare(song, &self.theme, &self.fonts).map(Arc::new)
    }

    pub fn state(&self) -> Songs {
        let mut ready: Vec<u16> = Vec::new();
        let mut twice = Vec::new();
        for (path, file) in self.in_folder() {
            let Some(number) = file.item.song().map(|song| song.number) else {
                continue;
            };
            match self.file_of(number) {
                Some(first) if first != *path => {
                    let text = format!("song {number} is in {} too", self.path_name(&first));
                    twice.push(told(&self.path_name(path), &text));
                }
                _ if file.item.loaded.is_some() => ready.push(number),
                _ => {}
            }
        }
        let types = self.in_folder().filter_map(|(path, file)| {
            let kind = file.item.song()?.kind.as_deref()?;
            let missing = self.theme.type_of(kind).is_none();
            let there: Vec<&str> = self.theme.types.iter().map(|t| t.name.as_str()).collect();
            let text = format!("there is no type {kind:?}; there are {}", there.join(", "));
            missing.then(|| told(&self.path_name(path), &text))
        });
        let types: Vec<String> = types.collect();
        ready.sort_unstable();
        // Only songs that notes can ask for need the table.
        let decks = self.decks_problem.as_ref();
        let decks = decks.filter(|_| self.in_folder().next().is_some());
        let problems = self.items().filter_map(|(key, item)| {
            let problem = item.problem.as_ref()?;
            Some(told(&self.name(&key), problem))
        });
        let texts = self.texts.values();
        let texts = texts.filter_map(|text| text.item.loaded.as_ref());
        Songs {
            ready,
            texts: texts.map(|loaded| loaded.title()).collect(),
            preparing: self.next().is_some(),
            broken: [&self.theme_problem, &self.folder_problem]
                .into_iter()
                .flatten()
                .chain(decks)
                .chain(&self.font_problems)
                .cloned()
                .chain(problems)
                .chain(twice)
                .chain(types)
                .collect(),
        }
    }

    /// A song that is not in the library, made ready with its theme and its fonts.
    pub fn check(&self, song: Song) -> Result<Prepared, String> {
        prepare(song, &self.theme, &self.fonts)
    }

    /// The file of a song: the first one that can be used, otherwise one that waits for a repair.
    pub fn path_of(&self, number: u16) -> Option<PathBuf> {
        let mut files = self.in_folder();
        let named = files.find(|(_, file)| file.number == Some(number));
        self.file_of(number).or(named.map(|(path, _)| path.clone()))
    }

    /// What the file of a song says, when it can be used.
    pub fn written(&self, number: u16) -> Option<&Song> {
        self.files[&self.file_of(number)?].item.song()
    }

    /// The song files, for whoever writes them.
    pub fn list(&self) -> Vec<Listed> {
        let files = self.in_folder();
        files
            .map(|(path, file)| {
                let song = file.item.song();
                Listed {
                    number: file.number,
                    title: song.map(|song| song.title.clone()),
                    phrases: song.map_or(0, |song| song.main.len() + song.second.len()),
                    file: self.path_name(path),
                }
            })
            .collect()
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The theme as its file says it.
    pub fn theme_text(&self) -> &str {
        &self.theme_text
    }

    /// The same songs in another style, for looking at them before it is saved.
    pub fn with_theme(mut self, theme: Theme) -> Library {
        self.theme = theme;
        self
    }

    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// Which song is in which deck.
    pub fn decks(&self) -> &Decks {
        &self.decks
    }

    /// What the song files say, by the number of the song. When a song is in more than one file,
    /// the first one that can be used counts, as it does for the notes.
    pub fn files(&self) -> Files {
        let mut files = Files::new();
        for (path, file) in self.in_folder() {
            let Some(number) = file.number else {
                continue;
            };
            let said = match &file.item.problem {
                Some(problem) => Said::Broken(told(&self.path_name(path), problem)),
                None => {
                    let song = file.item.song();
                    let phrases = song.map(|song| song.main.iter().chain(&song.second));
                    let phrases = phrases.into_iter().flatten();
                    let texts = phrases.map(|phrase| phrase.text.clone()).collect();
                    match song.map(|song| song.led_by) {
                        Some(LedBy::Presenter) => Said::Slides(texts),
                        Some(LedBy::Notes) | None => Said::Phrases(texts),
                    }
                }
            };
            let before = files.entry(number).or_insert_with(|| said.clone());
            if matches!(before, Said::Broken(_)) {
                *before = said;
            }
        }
        files
    }

    /// As a person knows it.
    fn name(&self, key: &Key) -> String {
        match key {
            Key::Sample => "the built-in sample".into(),
            Key::File(path) => self.path_name(path),
            Key::Text(id) => {
                let text = self.texts.get(id);
                let name = text.map_or(id.as_str(), |text| &text.presentation.name);
                format!("the text of {name}")
            }
        }
    }

    /// A path from the root folder.
    fn path_name(&self, path: &Path) -> String {
        let inside = path.strip_prefix(&self.root).unwrap_or(path);
        inside.display().to_string()
    }
}

fn told(file: &str, problem: &str) -> String {
    format!("{file}: {}", problem.trim_end())
}

/// The number at the start of a file name: a file that cannot be read does not say it itself.
fn number_in(path: &Path) -> Option<u16> {
    let name = path.file_stem()?.to_str()?;
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    name[..digits].parse().ok()
}

/// The song files of a folder; a folder that is not there has none.
fn songs_in(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut paths = Vec::new();
    for file in files {
        let path = file?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            paths.push(path);
        }
    }
    Ok(paths)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::choices::Choose;
    use ws_model::motion::Use;
    use ws_rig::presenter::Page;

    /// A root folder; it is removed at the end.
    pub struct Root(pub PathBuf);

    impl Root {
        fn new(name: &str) -> Root {
            let path = std::env::temp_dir().join(format!("ws-lib-{name}-{}", std::process::id()));
            std::fs::create_dir_all(path.join("songs")).unwrap();
            Root(path)
        }

        /// Songs with the numbers of their files, and the table with the decks 6 and 7.
        pub fn with_songs(name: &str) -> Root {
            let root = Root::new(name);
            root.write("songs/900.toml", &song(900, "a"));
            root.write("songs/901.toml", &song(901, "b"));
            root.write("decks.toml", "6 = 900\n7 = 901");
            root
        }

        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }

        pub fn remove(&self, name: &str) {
            std::fs::remove_file(self.0.join(name)).unwrap();
        }

        pub fn open(&self, config: &Config) -> Library {
            Library::open(&self.0, config).unwrap()
        }

        fn config(&self, song: &str) -> Config {
            Config {
                song: Some(self.0.join(song)),
                ..Config::default()
            }
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn song(number: u16, text: &str) -> String {
        format!(
            "number = {number}\ntitle = \"t\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"{text}\""
        )
    }

    /// Everything is prepared and loaded, as the stand does it.
    fn all(library: &mut Library) -> Songs {
        while let Some(file) = library.next() {
            if let Some(song) = library.prepared(&file) {
                library.loaded(&file, &song, None);
            }
        }
        library.state()
    }

    /// The first text of a song.
    fn text(library: &mut Library, want: Want) -> String {
        let song = library.song(&want).unwrap().unwrap();
        song.song().main[0].text.clone()
    }

    fn refused(library: &mut Library, want: Want) -> String {
        library.song(&want).err().unwrap()
    }

    #[test]
    fn a_number_leads_to_its_song_and_all_songs_get_ready() {
        let root = Root::with_songs("decks");
        root.write("songs/notes.txt", "not a song");
        let mut library = root.open(&Config::default());
        assert!(library.state().preparing);
        assert!(library.state().ready.is_empty());
        assert!(library.is_waiting(&Key::File(root.0.join("songs/901.toml"))));
        assert_eq!(text(&mut library, Want::Phrases(901)), "b");
        assert!(
            library.state().ready.is_empty(),
            "prepared, but not on the card"
        );
        let songs = all(&mut library);
        let expected = Songs {
            ready: vec![900, 901],
            ..Songs::default()
        };
        assert_eq!(songs, expected);
        let error = refused(&mut library, Want::Deck(8));
        assert_eq!(error, "deck 8 has no song in decks.toml");
        assert_eq!(library.why(&Want::Deck(8)), Some(error));
        assert_eq!(library.why(&Want::Phrases(900)), None);
        let index = library.index();
        let file = |name| Key::File(root.0.join(name));
        assert_eq!(
            index.key(&Want::Phrases(900)),
            Some(&file("songs/900.toml"))
        );
        assert_eq!(
            index.key(&Want::Phrases(901)),
            Some(&file("songs/901.toml"))
        );
        for none in [Want::Deck(8), Want::Alone, Want::Unknown] {
            assert_eq!(index.key(&none), None, "{none:?}");
        }
        assert_eq!(index.keys.len(), 2);
        let songs = [6, 7, 8].map(|deck| index.decks.song(deck));
        assert_eq!(songs, [Some(900), Some(901), None]);
        assert!(refused(&mut library, Want::Unknown).contains("not known"));
        assert!(library.song(&Want::Alone).unwrap().is_none());
    }

    #[test]
    fn a_new_song_needs_no_line_for_its_deck() {
        let root = Root::with_songs("new-song");
        root.write("songs/167.toml", &song(167, "c"));
        let mut library = root.open(&Config::default());
        library.set_texts(&Texts {
            live: Some(presentation("p", Some(163), &["Haj"])),
            ..Texts::default()
        });
        let index = library.index();
        // One has a file and the other one only slides. Of song 168 there is nothing here.
        let songs = [168, 164, 169].map(|deck| index.song_in(deck));
        assert_eq!(songs, [Some(167), Some(163), None]);
        assert_eq!(index.song_in(6), Some(900), "a line goes before the rule");
    }

    #[test]
    fn a_broken_song_is_named_and_the_others_play() {
        let root = Root::with_songs("broken");
        root.write("songs/900.toml", "number = \"many\"");
        root.write("songs/902.toml", &song(901, "again"));
        let mut library = root.open(&Config::default());
        let songs = all(&mut library);
        assert_eq!(songs.ready, [901]);
        assert!(!songs.preparing);
        let [broken, twice] = &songs.broken[..] else {
            panic!("{songs:?}")
        };
        assert!(
            broken.contains("900.toml: ") && broken.contains("number"),
            "{broken}"
        );
        assert!(
            twice.contains("902.toml: song 901 is in") && twice.contains("901.toml too"),
            "{twice}"
        );
        assert_eq!(
            text(&mut library, Want::Phrases(901)),
            "b",
            "the first file"
        );
        let error = refused(&mut library, Want::Phrases(900));
        assert!(error.contains("no usable file of song 900"), "{error}");
    }

    #[test]
    fn what_the_files_say_is_told_by_the_number_of_the_song() {
        let root = Root::new("said");
        let both = "[[second]]\nnumber = 1\ntext = \"b\"";
        root.write("songs/900.toml", &format!("{}\n{both}", song(900, "a")));
        root.write("songs/901 Druhá.toml", "number = 5");
        root.write("songs/902.toml", "number = 902\ntitle = \"t\"\nbpm = 60");
        root.write("songs/bez čísla.toml", "x");
        // The song itself says its number, not the name of its file; of two files the one that
        // can be used counts, and of two such ones the first.
        root.write("songs/903.toml", "x");
        root.write("songs/950.toml", &song(903, "c"));
        root.write("songs/951.toml", &song(903, "d"));
        root.write(
            "songs/952.toml",
            &song(904, "e").replace("bpm = 60", "bpm = 60\nmotion = \"gone\""),
        );
        root.write("alone.toml", &song(7, "x"));
        let mut library = root.open(&root.config("alone.toml"));
        let said = |texts: &[&str]| Said::Phrases(texts.iter().map(|t| t.to_string()).collect());
        let files = library.files();
        assert_eq!(
            files.keys().copied().collect::<Vec<_>>(),
            [900, 901, 902, 903, 904]
        );
        assert_eq!(files[&900], said(&["a", "b"]));
        assert_eq!(files[&902], said(&[]), "only a style");
        assert_eq!(files[&903], said(&["c"]));
        assert_eq!(files[&904], said(&["e"]));
        let broken = |file: &Said, name: &str, reason: &str| match file {
            Said::Broken(why) => assert!(why.contains(name) && why.contains(reason), "{why}"),
            Said::Phrases(texts) | Said::Slides(texts) => panic!("{name}: {texts:?}"),
        };
        broken(&files[&901], "901 Druhá.toml: ", "title");
        // Some mistakes show only when it is prepared.
        all(&mut library);
        broken(&library.files()[&904], "952.toml: ", "gone");
        // Broken again after it was good: the old version plays, but it has to be repaired.
        root.write("songs/900.toml", "number = 900");
        library.look();
        broken(&library.files()[&900], "900.toml: ", "title");
    }

    #[test]
    fn the_words_of_the_set_count_before_the_file() {
        let root = Root::with_songs("sung");
        let timed = |number| song(number, "Haleluja amen") + "\n[course]\nmain = [[4, 1]]";
        root.write("songs/900.toml", &timed(900));
        root.write("songs/901.toml", &timed(901));
        let mut library = root.open(&Config::default());
        all(&mut library);
        let begins = |library: &Library, song: u16| {
            let song = library.written(song).unwrap();
            (song.course.main[0].beat, song.main[0].sung.clone())
        };
        let by_file = (4.0, vec![]);
        assert_eq!(begins(&library, 900), by_file);

        let word = |text, beat| format!(r#"{{"text":"{text}","beat":{beat},"to":9}}"#);
        let sung = |beat: f64| {
            let words = [word("haleluja", beat), word("amen", beat + 2.0)];
            format!(r#"{{"900":[{}]}}"#, words.join(","))
        };
        root.write("sung.json", &sung(5.0));
        assert!(library.look());
        let songs = library.state();
        assert!(songs.preparing && songs.broken.is_empty());
        assert_eq!(begins(&library, 900), (4.75, vec![0.25, 2.25]));
        assert_eq!(library.index().songs[&900].course.main[0].beat, 4.75);
        assert_eq!(begins(&library, 901), by_file, "it has no words there");
        assert!(!all(&mut library).preparing);
        assert!(!library.look(), "nothing changed");

        // A new start has them at once.
        assert_eq!(begins(&root.open(&Config::default()), 900).0, 4.75);
        // One that cannot be read changes nothing.
        root.write("sung.json", "{");
        assert!(!library.look());
        assert_eq!(begins(&library, 900).0, 4.75);
        root.remove("sung.json");
        assert!(library.look());
        assert_eq!(begins(&library, 900), by_file);
    }

    #[test]
    fn a_changed_file_is_read_again_and_a_mistake_keeps_the_last_good_version() {
        let root = Root::with_songs("changed");
        let mut library = root.open(&Config::default());
        all(&mut library);
        let before = library.song(&Want::Phrases(900)).unwrap().unwrap();
        assert!(!library.look(), "nothing changed");
        let after = library.song(&Want::Phrases(900)).unwrap().unwrap();
        assert!(Arc::ptr_eq(&before, &after));

        root.write("songs/900.toml", &song(900, "longer"));
        assert!(library.look());
        let songs = library.state();
        assert!(songs.preparing);
        assert_eq!(songs.ready, [900, 901], "the old one is still there");
        assert_eq!(text(&mut library, Want::Phrases(900)), "longer");
        assert!(!all(&mut library).preparing);

        root.write("songs/900.toml", "number = 900");
        assert!(library.look());
        assert_eq!(text(&mut library, Want::Phrases(900)), "longer");
        assert_eq!(library.why(&Want::Phrases(900)), None, "it can be shown");
        assert_eq!(library.state().broken.len(), 1);
        assert_eq!(library.state().ready, [900, 901]);

        root.write("songs/900.toml", &song(900, "repaired"));
        assert!(library.look());
        assert_eq!(text(&mut library, Want::Phrases(900)), "repaired");
        assert_eq!(library.state().broken, Vec::<String>::new());
    }

    #[test]
    fn files_can_come_and_go() {
        let root = Root::with_songs("come");
        let mut library = root.open(&Config::default());
        all(&mut library);
        root.write("songs/902.toml", &song(902, "c"));
        root.write("decks.toml", "8 = 902\n6 = 900");
        assert!(library.look());
        assert_eq!(text(&mut library, Want::Phrases(902)), "c");
        let decks = library.index().decks;
        let songs = [6, 7, 8].map(|deck| decks.song(deck));
        assert_eq!(songs, [Some(900), None, Some(902)]);
        assert_eq!(library.decks().song(8), Some(902));
        root.remove("songs/900.toml");
        assert!(library.look());
        assert!(refused(&mut library, Want::Phrases(900)).contains("song 900"));
        assert_eq!(all(&mut library).ready, [901, 902]);
        assert_eq!(library.index().keys.len(), 2);
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_told_and_a_missing_one_is_not() {
        let root = Root::new("folder");
        std::fs::remove_dir(root.0.join("songs")).unwrap();
        let broken = |library: Library| library.state().broken;
        assert_eq!(broken(root.open(&Config::default())), Vec::<String>::new());
        root.write("songs", "a file, not a folder");
        let told = broken(root.open(&Config::default()));
        assert!(
            told.len() == 1 && told[0].starts_with("songs: "),
            "{told:?}"
        );
    }

    #[test]
    fn a_broken_table_is_named_and_the_last_good_one_counts() {
        let root = Root::with_songs("table");
        let mut library = root.open(&Config::default());
        all(&mut library);
        root.write("decks.toml", "six = 900");
        assert!(library.look());
        assert_eq!(library.index().decks.song(6), Some(900));
        let broken = library.state().broken;
        assert_eq!(broken, ["decks.toml: \"six\" is not a deck"]);
    }

    #[test]
    fn the_table_is_missed_only_when_there_are_songs() {
        let root = Root::new("no-table");
        let mut library = root.open(&Config::default());
        assert_eq!(library.state(), Songs::default());
        root.write("songs/900.toml", &song(900, "a"));
        library.look();
        let broken = all(&mut library).broken;
        assert!(broken[0].starts_with("decks.toml: "), "{broken:?}");
    }

    #[test]
    fn another_theme_reaches_every_song() {
        let root = Root::with_songs("theme");
        root.write("theme.toml", SAMPLE_THEME);
        let config = Config {
            theme: Some(root.0.join("theme.toml")),
            ..root.config("alone.toml")
        };
        root.write("alone.toml", &song(1, "x"));
        let mut library = root.open(&config);
        all(&mut library);
        let wants = [Want::Alone, Want::Phrases(900), Want::Phrases(901)];
        let mut now = || {
            wants
                .each_ref()
                .map(|want| library.song(want).unwrap().unwrap())
        };
        let before = now();

        let red = SAMPLE_THEME.replace("#fff4dc", "#ff0000");
        assert_ne!(red, SAMPLE_THEME);
        root.write("theme.toml", &red);
        assert!(library.look());
        let mut now = || {
            wants
                .each_ref()
                .map(|want| library.song(want).unwrap().unwrap())
        };
        let after = now();
        let colour = |song: &Prepared| {
            let scene = crate::show::alone(song, 1.0, None);
            scene.glyphs[0].fill
        };
        for (before, after) in before.iter().zip(&after) {
            assert_ne!(colour(before), colour(after), "{}", before.title());
        }

        all(&mut library);
        root.write("theme.toml", "name = 1");
        assert!(library.look());
        assert!(library.state().broken[0].starts_with("theme.toml: "));
        assert!(!library.state().preparing, "the last good style stays");
    }

    #[test]
    fn a_theme_that_cannot_be_used_at_the_start_is_an_error() {
        let config = Config {
            theme: Some("/nowhere/theme.toml".into()),
            ..Config::default()
        };
        let error = Library::open(Path::new("/nowhere"), &config).err().unwrap();
        assert!(error.contains("theme.toml"), "{error}");
    }

    #[test]
    fn the_song_that_plays_alone_can_be_anywhere() {
        let root = Root::with_songs("alone");
        root.write("mine.toml", &song(7, "mine"));
        let mut library = root.open(&root.config("mine.toml"));
        assert_eq!(text(&mut library, Want::Alone), "mine");
        assert_eq!(
            all(&mut library).ready,
            [900, 901],
            "no note can ask for it"
        );

        // One of the folder is not read twice.
        let mut library = root.open(&root.config("songs/901.toml"));
        assert_eq!(text(&mut library, Want::Alone), "b");
        assert_eq!(all(&mut library).broken, Vec::<String>::new());
        assert_eq!(library.state().ready, [900, 901]);

        let mut library = root.open(&root.config("gone.toml"));
        assert!(refused(&mut library, Want::Alone).starts_with("gone.toml: "));
        assert_eq!(text(&mut library, Want::Phrases(900)), "a");
        assert!(library.state().broken[0].starts_with("gone.toml: "));
    }

    #[test]
    fn the_sample_plays_only_as_long_as_there_is_no_song() {
        let root = Root::new("sample");
        let mut library = root.open(&Config::default());
        let sample = library.song(&Want::Alone).unwrap().unwrap();
        assert_eq!(sample.title(), "900 Narodil sa Kristus Pán (ukážka)");
        assert_eq!(sample.notes, Vec::<String>::new());
        assert!(library.state().ready.is_empty(), "no note can ask for it");
        assert_eq!(library.index().alone, Some(Key::Sample));
        assert!(library.index().keys.contains(&Key::Sample));
        library.loaded(&Key::Sample, &sample, None);
        assert_eq!(library.state(), Songs::default());
        root.write("songs/900.toml", &song(900, "a"));
        library.look();
        assert!(library.song(&Want::Alone).unwrap().is_none());
        assert_eq!(library.index().alone, None);
    }

    #[test]
    fn a_song_the_graphics_card_does_not_take_is_named_and_tried_again_when_it_changes() {
        let root = Root::with_songs("card");
        let mut library = root.open(&Config::default());
        let key = library.key(&Want::Phrases(900)).unwrap();
        let ready = library.prepared(&key).unwrap();
        library.loaded(&key, &ready, Some("no memory".into()));
        assert!(!library.is_waiting(&key));
        let songs = all(&mut library);
        assert_eq!(songs.ready, [901]);
        assert_eq!(songs.broken.len(), 1);
        assert!(songs.broken[0].ends_with("900.toml: no memory"));
        root.write("songs/900.toml", &song(900, "smaller"));
        library.look();
        assert_eq!(all(&mut library).ready, [900, 901]);
        assert!(library.state().broken.is_empty());
    }

    #[test]
    fn a_broken_font_is_named_and_a_missing_one_is_noted_with_the_song() {
        let root = Root::new("fonts");
        std::fs::create_dir(root.0.join("fonts")).unwrap();
        root.write("fonts/broken.otf", "x");
        let text = song(900, "a").replace("[[main]]", "style = { font = \"Nemám\" }\n[[main]]");
        root.write("songs/900.toml", &text);
        root.write("decks.toml", "6 = 900");
        let mut library = root.open(&Config::default());
        let broken = all(&mut library).broken;
        assert_eq!(broken.len(), 1);
        assert!(
            broken[0].ends_with("broken.otf is not a font"),
            "{broken:?}"
        );
        let ready = library.song(&Want::Phrases(900)).unwrap().unwrap();
        assert!(ready.notes[0].contains("Nemám"), "{:?}", ready.notes);
    }

    #[test]
    fn nothing_is_a_song_without_a_text() {
        let root = Root::new("nothing");
        let library = root.open(&Config::default());
        let nothing = library.nothing().unwrap();
        assert!(crate::show::alone(&nothing, 1.0, None).glyphs.is_empty());
    }

    fn presentation(id: &str, number: Option<u16>, texts: &[&str]) -> Arc<Presentation> {
        let page = |text: &&str| Page {
            id: text.to_string(),
            text: text.to_string(),
        };
        Arc::new(Presentation {
            id: id.into(),
            name: format!("900 {id}"),
            library: None,
            number,
            pages: texts.iter().map(page).collect(),
        })
    }

    #[test]
    fn a_file_without_phrases_leaves_the_text_to_presenter() {
        let root = Root::with_songs("source");
        let only_style = "number = 901\ntitle = \"t\"\nbpm = 60\n[style]\nsize = 0.5";
        root.write("songs/901.toml", only_style);
        let second = song(902, "a").replace("[[main]]", "[[second]]");
        root.write("songs/902.toml", &second);
        root.write("songs/903.toml", "number = many");
        let mut library = root.open(&Config::default());
        let has = [900, 901, 902, 903, 904].map(|n| library.index().has_phrases(n));
        assert_eq!(has, [true, false, true, false, false]);
        // As soon as it gets phrases, they count.
        root.write("songs/901.toml", &song(901, "b"));
        assert!(library.look());
        assert!(library.index().has_phrases(901));
    }

    #[test]
    fn it_is_known_whether_the_course_of_a_song_has_its_texts() {
        let root = Root::with_songs("course");
        let with = |course: &str| format!("{}\n[course]\n{course}", song(900, "a"));
        root.write("songs/900.toml", &with("main = [[2, 1]]"));
        let mut library = root.open(&Config::default());
        assert!(library.index().has_texts_in_course(900));
        assert!(
            !library.index().has_texts_in_course(901),
            "there is no such song"
        );
        root.write("songs/900.toml", &with("main = []"));
        assert!(library.look());
        assert!(!library.index().has_texts_in_course(900));
    }

    #[test]
    fn the_slides_start_the_phrases_of_a_file_that_presenter_leads() {
        let root = Root::with_songs("slides");
        root.write(
            "songs/163.toml",
            "number = 163\ntitle = \"t\"\nbpm = 60\nled_by = \"presenter\"\nmotion = \"wipe\"\n\
             [[main]]\nnumber = 1\ntext = \"Radujme sa!\"\nmotion = \"slam\"\n\
             [[main]]\nnumber = 2\ntext = \"Haj\"",
        );
        let mut library = root.open(&Config::default());
        assert!(!library.index().has_phrases(163), "no note starts them");
        assert!(!library.index().has_texts_in_course(163));
        let ours = ["Radujme sa!", "Haj"].map(String::from);
        assert_eq!(library.files()[&163], Said::Slides(ours.into()));

        let pages = ["RADUJME\nSA", "Haj", "Iné"];
        let mut texts = Texts {
            live: Some(presentation("p", Some(163), &pages)),
            ..Texts::default()
        };
        // The type of the text and the motion of every slide by itself.
        let mut told = |library: &mut Library, choose: Option<Choose>| {
            choose.iter().for_each(|choose| texts.choices.set(choose));
            library.set_texts(&texts);
            let kind = library.index().texts["p"].kind.clone();
            let song = library.prepared(&Key::Text("p".into())).unwrap();
            let own = song.song().main.iter().map(|phrase| {
                let uses = phrase.motion.as_ref()?;
                Some(uses.0[0].name.clone())
            });
            (kind, own.collect::<Vec<_>>())
        };
        let motions = |names: [Option<&str>; 3]| names.map(|name| name.map(String::from)).to_vec();
        let tuned = motions([Some("slam"), Some("wipe"), None]);
        assert_eq!(told(&mut library, None), (None, tuned.clone()));
        // A type for all songs is not for the tuned slides, one for this song is.
        let all = told(&mut library, Some(choose(None, "Zdola")));
        assert_eq!(all, (None, tuned));
        let own = told(&mut library, Some(choose(Some("163"), "Hravo")));
        assert_eq!(own, (Some("Hravo".into()), motions([None; 3])));
    }

    #[test]
    fn a_text_is_found_by_its_id_and_before_that_by_its_number() {
        let root = Root::with_songs("find");
        let mut library = root.open(&Config::default());
        let ahead = vec![
            presentation("a", Some(163), &["Haj"]),
            presentation("b", None, &["Oznam"]),
        ];
        library.set_texts(&Texts {
            ahead,
            ..Texts::default()
        });
        let want = |id: Option<&str>, number| Want::Text {
            id: id.map(String::from),
            number,
        };
        let key = |id: &str| Some(Key::Text(id.into()));
        for (id, number, found) in [
            (Some("a"), Some(163), key("a")),
            (Some("b"), None, key("b")),
            (None, Some(163), key("a")),
            (Some("not yet"), Some(163), key("a")),
            (Some("not yet"), None, None),
            (None, Some(12), None),
            (None, None, None),
        ] {
            let want = want(id, number);
            assert_eq!(library.key(&want), found, "{want:?}");
        }
        let why = refused(&mut library, want(None, Some(12)));
        assert!(
            why.contains("song 12 ") && why.contains("Presenter"),
            "{why}"
        );
        // It is on its way: that is nothing to tell.
        assert!(
            library
                .song(&want(Some("not yet"), None))
                .unwrap()
                .is_none()
        );
    }

    /// The phrases and the size of the letters of a presentation.
    fn text_of(library: &mut Library, id: &str) -> (Vec<String>, Option<f32>) {
        let song = library.prepared(&Key::Text(id.into())).unwrap();
        let phrases = song.song().main.iter().map(|phrase| phrase.text.clone());
        (phrases.collect(), song.song().style.size)
    }

    #[test]
    fn a_presentation_is_a_song_in_the_style_of_its_file() {
        let root = Root::with_songs("texts");
        let mut library = root.open(&Config::default());
        all(&mut library);
        // Of the band and of another library: that one has nothing to do with the file.
        let ours = presentation("ours", Some(900), &["Radujme sa!", "Haj"]);
        let foreign = presentation("foreign", None, &["Oznam"]);
        let texts = Texts {
            live: Some(ours.clone()),
            ahead: vec![foreign],
            ..Texts::default()
        };
        assert!(library.set_texts(&texts));
        assert!(!library.set_texts(&texts), "nothing is new");
        assert!(library.state().preparing);
        assert_eq!(all(&mut library).texts, ["900 foreign", "900 ours"]);
        let text = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let words = text(&["Radujme sa!", "Haj"]);
        assert_eq!(text_of(&mut library, "ours"), (words.clone(), None));

        // The style of the file reaches its text, and only that one.
        let small = song(900, "a") + "[style]\nsize = 0.5\n";
        let (head, phrases) = small.split_at(small.find("[[main]]").unwrap());
        let (phrases, style) = phrases.split_at(phrases.find("[style]").unwrap());
        root.write("songs/900.toml", &format!("{head}{style}{phrases}"));
        assert!(library.look());
        assert_eq!(text_of(&mut library, "ours"), (words, Some(0.5)));
        assert!(!library.is_waiting(&Key::Text("foreign".into())));

        // An edited slide is a new version; one that is not kept any more is let go.
        let edited = Texts {
            live: Some(presentation("ours", Some(900), &["Haj, haj"])),
            ..Texts::default()
        };
        assert!(library.set_texts(&edited));
        assert!(library.is_waiting(&Key::Text("ours".into())));
        assert_eq!(text_of(&mut library, "ours").0, ["Haj, haj"]);
        assert_eq!(all(&mut library).texts, ["900 ours"]);
        assert!(library.prepared(&Key::Text("foreign".into())).is_none());
        assert!(library.set_texts(&Texts::default()));
        assert!(library.state().texts.is_empty());
        assert_eq!(library.state().ready, [900, 901], "the files stay");
    }

    fn choose(song: Option<&str>, name: &str) -> Choose {
        Choose {
            song: song.map(String::from),
            name: Some(name.into()),
        }
    }

    #[test]
    fn a_text_moves_as_the_operator_the_file_or_the_theme_says() {
        let root = Root::with_songs("types");
        let head = "title = \"t\"\nbpm = 60\n";
        root.write(
            "songs/163.toml",
            &format!("number = 163\n{head}type = \"Silno\""),
        );
        root.write(
            "songs/12.toml",
            &format!("number = 12\n{head}motion = \"wipe\""),
        );
        root.write(
            "songs/13.toml",
            &format!("number = 13\n{head}type = \"Nijako\""),
        );
        let mut library = root.open(&Config::default());
        let mut texts = Texts {
            live: Some(presentation("foreign", None, &["Oznam"])),
            ahead: [163, 12, 13, 14]
                .map(|n| presentation(&format!("p{n}"), Some(n), &["Haj"]))
                .into(),
            ..Texts::default()
        };
        let mut moves = |library: &mut Library, choose: Option<Choose>| {
            choose.iter().for_each(|choose| texts.choices.set(choose));
            library.set_texts(&texts);
            let index = library.index();
            ["p163", "p12", "p13", "p14", "foreign"].map(|id| {
                let text = &index.texts[id];
                // What is told is what is prepared.
                let song = library.prepared(&Key::Text(id.into())).unwrap();
                let motion = song.song().motion.clone().unwrap();
                let kind = text.kind.as_deref();
                match kind {
                    Some(kind) => assert_eq!(library.theme.type_of(kind).unwrap().motion, motion),
                    None => assert_eq!(motion, Uses(vec![Use::of("wipe")])),
                }
                (text.kind.clone().unwrap_or_default(), text.chosen_by)
            })
        };
        let told = |names: [(&str, ChosenBy); 5]| names.map(|(name, by)| (name.to_string(), by));
        use ChosenBy::{All, Nobody, Song as Alone};
        let written = told([
            ("Silno", Nobody),
            ("", Nobody),
            ("Pokojne", Nobody),
            ("Pokojne", Nobody),
            ("Pokojne", Nobody),
        ]);
        assert_eq!(moves(&mut library, None), written);
        let broken = library.state().broken;
        assert!(
            broken
                .iter()
                .any(|b| b.contains("13.toml") && b.contains("\"Nijako\"; there are Pokojne, ")),
            "{broken:?}"
        );
        let own = moves(&mut library, Some(choose(Some("foreign"), "Hravo")));
        assert_eq!(own[4], ("Hravo".to_string(), Alone));
        assert_eq!(own[..4], written[..4]);
        let all = moves(&mut library, Some(choose(None, "Zdola")));
        assert_eq!(all, told([("Zdola", All); 5]));
        // A type of another event is as if nobody had chosen.
        let gone = moves(&mut library, Some(choose(None, "Ohnivo")));
        assert_eq!(gone, written);
    }

    #[test]
    fn a_change_of_the_types_in_the_theme_reaches_the_texts() {
        let root = Root::with_songs("theme-types");
        root.write("theme.toml", SAMPLE_THEME);
        let mut library = root.open(&Config {
            theme: Some(root.0.join("theme.toml")),
            ..Config::default()
        });
        library.set_texts(&Texts {
            live: Some(presentation("p", None, &["Haj"])),
            ..Texts::default()
        });
        all(&mut library);
        assert_eq!(library.index().types.len(), 6);
        let own = format!("{SAMPLE_THEME}\n[[types]]\nname = \"Svoj\"\nmotion = \"pop\"\n");
        root.write("theme.toml", &own);
        assert!(library.look());
        let index = library.index();
        assert_eq!(
            (&*index.theme, &index.types[..]),
            (&*own, &["Svoj".into()][..])
        );
        let song = library.prepared(&Key::Text("p".into())).unwrap();
        assert_eq!(song.song().motion, Some(Uses(vec![Use::of("pop")])));
    }

    #[test]
    fn the_passages_of_a_file_count_unless_the_operator_chose_a_type_instead() {
        let root = Root::with_songs("parts");
        let head = "title = \"x\"\nbpm = 60\nmotion = \"wipe\"\n";
        let part = "[[part]]\nfrom = 4\nto = 8\nmotion = \"rise\"\n";
        // The slides of the first one have no phrases, those of the other one have.
        root.write("songs/12.toml", &format!("number = 12\n{head}{part}"));
        let phrase = "[[main]]\nnumber = 1\ntext = \"Haj\"\n";
        root.write(
            "songs/13.toml",
            &format!("number = 13\nled_by = \"presenter\"\n{head}{part}{phrase}"),
        );
        let mut library = root.open(&Config::default());
        let mut texts = Texts {
            ahead: [12, 13]
                .map(|n| presentation(&format!("p{n}"), Some(n), &["Haj"]))
                .into(),
            ..Texts::default()
        };
        let mut parts = |choose: Option<Choose>| {
            choose.iter().for_each(|choose| texts.choices.set(choose));
            library.set_texts(&texts);
            ["p12", "p13"].map(|id| {
                let song = library.prepared(&Key::Text(id.into())).unwrap();
                song.song().part.len()
            })
        };
        assert_eq!(parts(None), [1, 1]);
        assert_eq!(parts(Some(choose(None, "Zdola"))), [0, 1], "for all songs");
        assert_eq!(
            parts(Some(choose(Some("13"), "Zdola"))),
            [0, 0],
            "for this one"
        );
    }
}
