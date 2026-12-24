//! Which sources there are and where they point.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use ws_api::Show;
use ws_wire::file;
use ws_wire::wall::{Sources, Told};

/// What the switch needs to know from `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct File {
    /// Where the service answers.
    port: u16,
    ndi: Ndi,
    backgrounds: Backgrounds,
    /// Without it there are no sources.
    wall: Option<Sources>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Ndi {
    name: String,
    runtime: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct Backgrounds {
    name: String,
    folders: Vec<PathBuf>,
}

impl Default for File {
    fn default() -> File {
        File {
            port: ws_api::DEFAULT_PORT,
            ndi: Ndi::default(),
            backgrounds: Backgrounds::default(),
            wall: None,
        }
    }
}

impl Default for Ndi {
    fn default() -> Ndi {
        Ndi {
            name: "TXT".into(),
            runtime: None,
        }
    }
}

impl Default for Backgrounds {
    fn default() -> Backgrounds {
        Backgrounds {
            name: "BG".into(),
            folders: Vec::new(),
        }
    }
}

/// The sources by their names: first the texts, then what is behind them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub wall: [String; 2],
    resolume: [String; 2],
    ours: [String; 2],
    /// The library of the NDI runtime when it is not where its installer puts it.
    pub runtime: Option<PathBuf>,
}

impl Names {
    fn of(&self, show: Show) -> &[String; 2] {
        match show {
            Show::Resolume => &self.resolume,
            Show::WallSongs => &self.ours,
        }
    }
}

impl File {
    fn names(self, root: &Path) -> Option<Names> {
        let wall = self.wall?;
        let behind = match self.backgrounds.folders.is_empty() {
            // Then wall-songs has no stream behind the texts, and that of Resolume stays.
            true => wall.resolume_background.clone(),
            false => self.backgrounds.name,
        };
        Some(Names {
            wall: [wall.texts, wall.background],
            resolume: [wall.resolume_texts, wall.resolume_background],
            ours: [self.ndi.name, behind],
            runtime: self.ndi.runtime.map(|runtime| root.join(runtime)),
        })
    }
}

/// The two sources of the wall, once they are made.
pub trait Points: Sized {
    fn point(&mut self, to: &[String; 2]) -> Result<(), String>;
    fn receivers(&self) -> [u32; 2];
}

/// Makes the sources, which point to these from the beginning.
type Open<P> = fn(&Names, &[String; 2]) -> Result<P, String>;

pub struct Wall<P> {
    root: PathBuf,
    open: Open<P>,
    pub port: u16,
    names: Option<Names>,
    /// There while they could be made, and where they point.
    sources: Option<(P, Show)>,
    error: Option<String>,
}

impl<P: Points> Wall<P> {
    pub fn new(root: PathBuf, open: Open<P>) -> Wall<P> {
        let mut wall = Wall {
            root,
            open,
            port: ws_api::DEFAULT_PORT,
            names: None,
            sources: None,
            error: None,
        };
        wall.read();
        wall
    }

    /// Takes a changed configuration over. One that cannot be read takes no sources away.
    pub fn read(&mut self) {
        let file: File = match file::config(&self.root) {
            Ok(file) => file,
            Err(e) if self.sources.is_none() => return self.fails(Some(e)),
            Err(_) => return,
        };
        self.port = file.port;
        let names = file.names(&self.root);
        if names.is_none() {
            self.fails(None);
        }
        if names != self.names {
            info!(?names, "the sources of the wall");
            // The old ones go first, the new ones may have the same names.
            let shown = self.sources.take().map(|(_, shows)| shows);
            self.names = names;
            if let Some(shown) = shown {
                self.show(shown);
            }
        }
    }

    /// Points both sources there, and makes them when there are none.
    pub fn show(&mut self, show: Show) {
        let Some(names) = &self.names else {
            return;
        };
        let to = names.of(show);
        let done = match self.sources.take() {
            Some((sources, shows)) if shows == show => Ok(sources),
            Some((mut sources, _)) => sources.point(to).map(|()| sources),
            None => (self.open)(names, to),
        };
        match done {
            Ok(sources) => {
                self.sources = Some((sources, show));
                self.fails(None);
            }
            Err(e) => self.fails(Some(e)),
        }
    }

    fn fails(&mut self, error: Option<String>) {
        if error != self.error {
            if let Some(error) = &error {
                warn!(error, "there are no sources for the wall");
            }
            self.error = error;
        }
    }

    pub fn shows(&self) -> Option<Show> {
        self.sources.as_ref().map(|(_, shows)| *shows)
    }

    pub fn told(&self) -> Told {
        let sources = self.sources.as_ref();
        Told {
            shows: self.shows(),
            receivers: sources.map_or([0; 2], |(sources, _)| sources.receivers()),
            error: self.error.clone(),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// NDI does not work.
        static BROKEN: RefCell<bool> = const { RefCell::new(false) };
    }

    /// What was done with the sources in this test.
    pub fn log() -> Vec<String> {
        LOG.with_borrow(Clone::clone)
    }

    fn does(what: String) -> Result<(), String> {
        if BROKEN.with_borrow(|broken| *broken) {
            return Err(format!("no NDI for {what}"));
        }
        LOG.with_borrow_mut(|log| log.push(what));
        Ok(())
    }

    /// Takes the place of NDI, which CI does not have.
    pub struct Fake;

    impl Fake {
        pub fn open(_: &Names, to: &[String; 2]) -> Result<Fake, String> {
            does(format!("open {}", to.join(", "))).map(|()| Fake)
        }
    }

    impl Points for Fake {
        fn point(&mut self, to: &[String; 2]) -> Result<(), String> {
            does(format!("point {}", to.join(", ")))
        }

        fn receivers(&self) -> [u32; 2] {
            [2, 1]
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            LOG.with_borrow_mut(|log| log.push("closed".into()));
        }
    }

    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Folder {
            let path = format!("ws-switch-{name}-{}", std::process::id());
            let path = std::env::temp_dir().join(path);
            std::fs::create_dir_all(&path).unwrap();
            Folder(path)
        }

        pub fn config(&self, text: &str) {
            std::fs::write(self.0.join("config.toml"), text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_names_are_those_of_the_configuration() {
        let root = Folder::new("names");
        let names = |text: &str| {
            root.config(text);
            file::config::<File>(&root.0).unwrap().names(&root.0)
        };
        assert_eq!(names("fps = 50"), None);
        let usual = names("[wall]\n[backgrounds]\nfolders = [\"loops\"]").unwrap();
        assert_eq!(usual.wall, ["WALL TXT", "WALL BG"]);
        assert_eq!(usual.of(Show::Resolume), &["Arena - TXT", "Arena - BG"]);
        assert_eq!(usual.of(Show::WallSongs), &["TXT", "BG"]);
        assert_eq!(usual.runtime, None);
        let own = names(
            "[wall]\ntexts = \"A\"\nbackground = \"B\"\nresolume_texts = \"C\"\n\
             resolume_background = \"D\"\n[ndi]\nname = \"E\"\nruntime = \"ndi.so\"\n\
             [backgrounds]\nname = \"F\"\nfolders = [\"loops\"]",
        );
        let own = own.unwrap();
        assert_eq!(own.wall, ["A", "B"]);
        assert_eq!(own.of(Show::Resolume), &["C", "D"]);
        assert_eq!(own.of(Show::WallSongs), &["E", "F"]);
        assert_eq!(own.runtime, Some(root.0.join("ndi.so")));
        // Without a stream of ours that of Resolume stays behind the texts.
        let texts = names("[wall]").unwrap();
        assert_eq!(texts.of(Show::WallSongs), &["TXT", "Arena - BG"]);
    }

    #[test]
    fn a_source_is_made_once_and_then_only_turned() {
        let root = Folder::new("turned");
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        wall.show(Show::Resolume);
        assert_eq!(wall.told(), Told::default(), "the configuration has none");
        root.config("[wall]");
        wall.read();
        assert_eq!(wall.told(), Told::default(), "nobody knows where to yet");
        for show in [
            Show::Resolume,
            Show::Resolume,
            Show::WallSongs,
            Show::WallSongs,
            Show::Resolume,
        ] {
            wall.show(show);
            let expected = Told {
                shows: Some(show),
                receivers: [2, 1],
                error: None,
            };
            assert_eq!(wall.told(), expected);
        }
        let (resolume, ours) = ("Arena - TXT, Arena - BG", "TXT, Arena - BG");
        let done = [
            format!("open {resolume}"),
            format!("point {ours}"),
            format!("point {resolume}"),
        ];
        assert_eq!(log(), done);
    }

    #[test]
    fn other_names_make_other_sources_that_show_the_same() {
        let root = Folder::new("renamed");
        root.config("[wall]");
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        wall.show(Show::WallSongs);
        root.config("port = 9000\n[wall]\n[ndi]\nname = \"X\"");
        wall.read();
        let done = ["open TXT, Arena - BG", "closed", "open X, Arena - BG"];
        assert_eq!(log(), done, "the old one is gone before");
        assert_eq!((wall.port, wall.shows()), (9000, Some(Show::WallSongs)));
        // The same again, or something that cannot be read, changes nothing.
        wall.read();
        root.config("[wall");
        wall.read();
        assert_eq!((log().len(), wall.told().error), (3, None));
        root.config("");
        wall.read();
        assert_eq!((log().len(), wall.told()), (4, Told::default()));
    }

    #[test]
    fn what_does_not_work_is_told_and_tried_again() {
        let root = Folder::new("broken");
        root.config("[wall");
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        let error = wall.told().error.unwrap();
        assert!(error.starts_with("config.toml: "), "{error}");
        root.config("[wall]");
        BROKEN.set(true);
        wall.read();
        wall.show(Show::Resolume);
        let error = Some("no NDI for open Arena - TXT, Arena - BG".to_string());
        assert_eq!((wall.told().shows, wall.told().error), (None, error));
        BROKEN.set(false);
        wall.show(Show::Resolume);
        assert_eq!(wall.told().shows, Some(Show::Resolume));
        assert_eq!(wall.told().error, None);
        // They are there and cannot be turned: they are made again the next time.
        BROKEN.set(true);
        wall.show(Show::WallSongs);
        assert_eq!(wall.told().shows, None);
        BROKEN.set(false);
        wall.show(Show::WallSongs);
        assert_eq!(wall.told().shows, Some(Show::WallSongs));
        assert_eq!(log().last().unwrap(), "open TXT, Arena - BG");
    }
}
