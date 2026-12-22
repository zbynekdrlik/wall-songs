//! The songs of the root folder, made ready for drawing. A file that changes is read again; one
//! that cannot be used is named and stops nobody: its last good version stays.

use crate::config::Config;
use crate::cues::Want;
use crate::decks::Decks;
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use tracing::{info, warn};
use ws_api::Songs;
use ws_engine::{Content, Fonts};
use ws_model::{Score, Song, Theme};

const SAMPLE_SONG: &str = include_str!("../../../assets/sample/song.toml");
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
        format!("{} {}", self.song().number, self.song().title)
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

/// Which song is in which file. The built-in sample has the empty path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Index {
    pub files: BTreeSet<PathBuf>,
    pub alone: Option<PathBuf>,
    pub decks: BTreeMap<u16, PathBuf>,
}

impl Index {
    pub fn file(&self, want: Want) -> Option<&PathBuf> {
        match want {
            Want::Alone => self.alone.as_ref(),
            Want::Unknown => None,
            Want::Deck(deck) => self.decks.get(&deck),
        }
    }
}

/// A song file and what became of it.
struct File {
    file: Watched,
    /// Read, but not prepared yet.
    next: Option<Song>,
    /// Prepared, but not on the graphics card yet.
    ready: Option<Arc<Prepared>>,
    /// The version on the graphics card.
    loaded: Option<Arc<Prepared>>,
    problem: Option<String>,
}

impl File {
    fn new(path: PathBuf) -> File {
        File {
            file: Watched::new(path),
            next: None,
            ready: None,
            loaded: None,
            problem: None,
        }
    }

    /// The newest version that could be read.
    fn song(&self) -> Option<&Song> {
        let prepared = self.ready.as_ref().or(self.loaded.as_ref());
        self.next.as_ref().or(prepared.map(|p| p.song()))
    }

    fn is_waiting(&self) -> bool {
        self.next.is_some() || self.ready.is_some()
    }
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
    sample: File,
    /// By path: those of the folder `songs`, and `alone` wherever it is.
    files: BTreeMap<PathBuf, File>,
    folder_problem: Option<String>,
    theme_file: Option<Watched>,
    theme: Theme,
    theme_problem: Option<String>,
    decks_file: Watched,
    decks: Decks,
    decks_problem: Option<String>,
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
            sample: File {
                next: Some(sample),
                ..File::new(PathBuf::new())
            },
            files: BTreeMap::new(),
            folder_problem: None,
            theme_file: config.theme.clone().map(Watched::new),
            theme: Theme::from_toml(SAMPLE_THEME).map_err(|e| e.to_string())?,
            theme_problem: None,
            decks_file: Watched::new(root.join(Decks::FILE)),
            decks: Decks::default(),
            decks_problem: None,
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
        let songs = self.look_at_songs();
        theme || decks || songs
    }

    fn look_at_theme(&mut self) -> bool {
        let Some(news) = self.theme_file.as_mut().and_then(Watched::news) else {
            return false;
        };
        let theme = news
            .map_err(|e| e.to_string())
            .and_then(|text| Theme::from_toml(&text).map_err(|e| e.to_string()));
        match theme {
            Ok(theme) => {
                (self.theme, self.theme_problem) = (theme, None);
                // Another style is another picture of every song.
                for file in self.files.values_mut().chain([&mut self.sample]) {
                    file.next = file.song().cloned();
                }
            }
            Err(e) => {
                let file = self.theme_file.as_ref().map(|file| self.name(&file.path));
                self.theme_problem = Some(told(&file.unwrap_or_default(), &e));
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
            let name = self.name(&path);
            let file = self
                .files
                .entry(path.clone())
                .or_insert_with(|| File::new(path));
            let Some(news) = file.file.news() else {
                continue;
            };
            changed = true;
            let song = news
                .map_err(|e| e.to_string())
                .and_then(|text| Song::from_toml(&text).map_err(|e| e.to_string()));
            (file.next, file.problem) = match song {
                Ok(song) => (Some(song), None),
                Err(e) => (None, Some(e)),
            };
            if let Some(problem) = &file.problem {
                warn!(file = name, problem, "a song that cannot be used");
            }
        }
        changed
    }

    /// The file of the song to show. `Ok(None)`: nothing is to be shown and nothing is wrong.
    /// Otherwise the reason why there is none.
    pub fn file(&self, want: Want) -> Result<Option<PathBuf>, String> {
        let deck = match want {
            Want::Unknown => return Err("the song is not known, its note has not come yet".into()),
            Want::Alone => {
                let sample = self.files.is_empty().then(PathBuf::new);
                return Ok(self.alone.clone().or(sample));
            }
            Want::Deck(deck) => deck,
        };
        let number = self
            .decks
            .song(deck)
            .ok_or_else(|| format!("deck {deck} has no song in {}", Decks::FILE))?;
        self.file_of(number).map(Some).ok_or_else(|| {
            format!("deck {deck}: there is no usable file of song {number} in songs")
        })
    }

    fn file_of(&self, number: u16) -> Option<PathBuf> {
        let mut files = self.in_folder();
        let found = files.find(|(_, file)| file.song().is_some_and(|song| song.number == number));
        found.map(|(path, _)| path.clone())
    }

    /// The files that notes can ask for: those of the folder `songs`.
    fn in_folder(&self) -> impl Iterator<Item = (&PathBuf, &File)> {
        let folder = self.root.join("songs");
        let files = self.files.iter();
        files.filter(move |(path, _)| path.parent() == Some(folder.as_path()))
    }

    fn get(&self, path: &Path) -> Option<&File> {
        if path.as_os_str().is_empty() {
            Some(&self.sample)
        } else {
            self.files.get(path)
        }
    }

    pub fn index(&self) -> Index {
        let alone = self.file(Want::Alone).ok().flatten();
        let decks = self.decks.iter();
        Index {
            files: self.files.keys().chain(&alone).cloned().collect(),
            decks: decks
                .filter_map(|(deck, song)| Some((deck, self.file_of(song)?)))
                .collect(),
            alone,
        }
    }

    /// Why the wanted song cannot be shown; `None` when it can, now or soon.
    pub fn why(&self, want: Want) -> Option<String> {
        let path = match self.file(want) {
            Ok(path) => path?,
            Err(why) => return Some(why),
        };
        let file = self.get(&path)?;
        let problem = file.problem.as_ref().filter(|_| file.song().is_none())?;
        Some(told(&self.name(&path), problem))
    }

    /// Whether the file has something newer than what is on the graphics card.
    pub fn is_waiting(&self, path: &Path) -> bool {
        self.get(path).is_some_and(File::is_waiting)
    }

    /// The next file with something to prepare or to load.
    pub fn next(&self) -> Option<PathBuf> {
        let mut files = self.files.iter();
        let waiting = files.find(|(_, file)| file.is_waiting());
        waiting.map(|(path, _)| path.clone())
    }

    /// The newest version of the song of a file, prepared now if it was not before; this takes
    /// a while. `None` when it cannot be used; the state says why.
    pub fn prepared(&mut self, path: &Path) -> Option<Arc<Prepared>> {
        let name = self.name(path);
        let file = if path.as_os_str().is_empty() {
            &mut self.sample
        } else {
            self.files.get_mut(path)?
        };
        if let Some(song) = file.next.take() {
            match prepare(song, &self.theme, &self.fonts) {
                Ok(ready) => {
                    info!(file = name, song = ready.title(), "song prepared");
                    for note in &ready.notes {
                        warn!(file = name, note, "not exactly as written");
                    }
                    file.ready = Some(Arc::new(ready));
                }
                Err(e) => {
                    warn!(file = name, problem = e, "a song that cannot be used");
                    file.problem = Some(e);
                }
            }
        }
        file.ready.as_ref().or(file.loaded.as_ref()).cloned()
    }

    /// The song to show, prepared now if it was not before.
    pub fn song(&mut self, want: Want) -> Result<Option<Arc<Prepared>>, String> {
        let Some(path) = self.file(want)? else {
            return Ok(None);
        };
        let song = self.prepared(&path);
        song.map(Some)
            .ok_or_else(|| self.why(want).unwrap_or_default())
    }

    /// The song of a file is on the graphics card, or cannot be put there for the reason in
    /// `failed`. It is tried again when the file changes.
    pub fn loaded(&mut self, path: &Path, song: &Arc<Prepared>, failed: Option<String>) {
        let file = if path.as_os_str().is_empty() {
            &mut self.sample
        } else if let Some(file) = self.files.get_mut(path) {
            file
        } else {
            return;
        };
        file.ready = None;
        match failed {
            None => file.loaded = Some(song.clone()),
            Some(e) => file.problem = Some(e),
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
            let Some(number) = file.song().map(|song| song.number) else {
                continue;
            };
            match self.file_of(number) {
                Some(first) if first != *path => {
                    let text = format!("song {number} is in {} too", self.name(&first));
                    twice.push(told(&self.name(path), &text));
                }
                _ if file.loaded.is_some() => ready.push(number),
                _ => {}
            }
        }
        ready.sort_unstable();
        // Only songs that notes can ask for need the table.
        let decks = self.decks_problem.as_ref();
        let decks = decks.filter(|_| self.in_folder().next().is_some());
        let files = self.files.iter().filter_map(|(path, file)| {
            let problem = file.problem.as_ref()?;
            Some(told(&self.name(path), problem))
        });
        Songs {
            ready,
            preparing: self.next().is_some(),
            broken: [&self.theme_problem, &self.folder_problem]
                .into_iter()
                .flatten()
                .chain(decks)
                .chain(&self.font_problems)
                .cloned()
                .chain(files)
                .chain(twice)
                .collect(),
        }
    }

    /// A path as a person sees it, from the root folder.
    fn name(&self, path: &Path) -> String {
        if path.as_os_str().is_empty() {
            return "the built-in sample".into();
        }
        let inside = path.strip_prefix(&self.root).unwrap_or(path);
        inside.display().to_string()
    }
}

fn told(file: &str, problem: &str) -> String {
    format!("{file}: {}", problem.trim_end())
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
        let song = library.song(want).unwrap().unwrap();
        song.song().main[0].text.clone()
    }

    fn refused(library: &mut Library, want: Want) -> String {
        library.song(want).err().unwrap()
    }

    #[test]
    fn a_deck_leads_to_its_song_and_all_songs_get_ready() {
        let root = Root::with_songs("decks");
        root.write("songs/notes.txt", "not a song");
        let mut library = root.open(&Config::default());
        assert!(library.state().preparing);
        assert!(library.state().ready.is_empty());
        assert!(library.is_waiting(&root.0.join("songs/901.toml")));
        assert_eq!(text(&mut library, Want::Deck(7)), "b");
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
        assert_eq!(library.why(Want::Deck(8)), Some(error));
        assert_eq!(library.why(Want::Deck(6)), None);
        let index = library.index();
        let file = |want| Some(index.file(want)?.strip_prefix(&root.0).unwrap());
        assert_eq!(file(Want::Deck(6)), Some(Path::new("songs/900.toml")));
        assert_eq!(file(Want::Deck(7)), Some(Path::new("songs/901.toml")));
        for none in [Want::Deck(8), Want::Alone, Want::Unknown] {
            assert_eq!(file(none), None, "{none:?}");
        }
        assert_eq!(index.files.len(), 2);
        assert!(refused(&mut library, Want::Unknown).contains("not known"));
        assert!(library.song(Want::Alone).unwrap().is_none());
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
        assert_eq!(text(&mut library, Want::Deck(7)), "b", "the first file");
        let error = refused(&mut library, Want::Deck(6));
        assert!(error.contains("no usable file of song 900"), "{error}");
    }

    #[test]
    fn a_changed_file_is_read_again_and_a_mistake_keeps_the_last_good_version() {
        let root = Root::with_songs("changed");
        let mut library = root.open(&Config::default());
        all(&mut library);
        let before = library.song(Want::Deck(6)).unwrap().unwrap();
        assert!(!library.look(), "nothing changed");
        let after = library.song(Want::Deck(6)).unwrap().unwrap();
        assert!(Arc::ptr_eq(&before, &after));

        root.write("songs/900.toml", &song(900, "longer"));
        assert!(library.look());
        let songs = library.state();
        assert!(songs.preparing);
        assert_eq!(songs.ready, [900, 901], "the old one is still there");
        assert_eq!(text(&mut library, Want::Deck(6)), "longer");
        assert!(!all(&mut library).preparing);

        root.write("songs/900.toml", "number = 900");
        assert!(library.look());
        assert_eq!(text(&mut library, Want::Deck(6)), "longer");
        assert_eq!(library.why(Want::Deck(6)), None, "it can be shown");
        assert_eq!(library.state().broken.len(), 1);
        assert_eq!(library.state().ready, [900, 901]);

        root.write("songs/900.toml", &song(900, "repaired"));
        assert!(library.look());
        assert_eq!(text(&mut library, Want::Deck(6)), "repaired");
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
        assert_eq!(text(&mut library, Want::Deck(8)), "c");
        assert!(refused(&mut library, Want::Deck(7)).contains("no song"));
        root.remove("songs/900.toml");
        assert!(library.look());
        assert!(refused(&mut library, Want::Deck(6)).contains("song 900"));
        assert_eq!(all(&mut library).ready, [901, 902]);
        assert_eq!(library.index().files.len(), 2);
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
        assert_eq!(text(&mut library, Want::Deck(6)), "a");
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
        let wants = [Want::Alone, Want::Deck(6), Want::Deck(7)];
        let mut now = || wants.map(|want| library.song(want).unwrap().unwrap());
        let before = now();

        let red = SAMPLE_THEME.replace("#fff4dc", "#ff0000");
        assert_ne!(red, SAMPLE_THEME);
        root.write("theme.toml", &red);
        assert!(library.look());
        let mut now = || wants.map(|want| library.song(want).unwrap().unwrap());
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
        assert_eq!(text(&mut library, Want::Deck(6)), "a");
        assert!(library.state().broken[0].starts_with("gone.toml: "));
    }

    #[test]
    fn the_sample_plays_only_as_long_as_there_is_no_song() {
        let root = Root::new("sample");
        let mut library = root.open(&Config::default());
        let sample = library.song(Want::Alone).unwrap().unwrap();
        assert_eq!(sample.title(), "900 Narodil sa Kristus Pán (ukážka)");
        assert_eq!(sample.notes, Vec::<String>::new());
        assert!(library.state().ready.is_empty(), "no note can ask for it");
        assert_eq!(library.index().alone, Some(PathBuf::new()));
        assert!(library.index().files.contains(Path::new("")));
        library.loaded(Path::new(""), &sample, None);
        assert_eq!(library.state(), Songs::default());
        root.write("songs/900.toml", &song(900, "a"));
        library.look();
        assert!(library.song(Want::Alone).unwrap().is_none());
        assert_eq!(library.index().alone, None);
    }

    #[test]
    fn a_song_the_graphics_card_does_not_take_is_named_and_tried_again_when_it_changes() {
        let root = Root::with_songs("card");
        let mut library = root.open(&Config::default());
        let path = library.file(Want::Deck(6)).unwrap().unwrap();
        let ready = library.prepared(&path).unwrap();
        library.loaded(&path, &ready, Some("no memory".into()));
        assert!(!library.is_waiting(&path));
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
        let ready = library.song(Want::Deck(6)).unwrap().unwrap();
        assert!(ready.notes[0].contains("Nemám"), "{:?}", ready.notes);
    }

    #[test]
    fn nothing_is_a_song_without_a_text() {
        let root = Root::new("nothing");
        let library = root.open(&Config::default());
        let nothing = library.nothing().unwrap();
        assert!(crate::show::alone(&nothing, 1.0, None).glyphs.is_empty());
    }
}
