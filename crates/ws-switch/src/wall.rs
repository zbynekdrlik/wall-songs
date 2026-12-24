//! Which sources there are and where they point.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use tracing::{info, warn};
use ws_api::Show;
use ws_wire::file;
use ws_wire::wall::{Names, Order, Sources, Told};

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

impl File {
    fn names(self, root: &Path) -> Option<Names> {
        let behind = !self.backgrounds.folders.is_empty();
        let behind = behind.then_some(self.backgrounds.name);
        let runtime = self.ndi.runtime.map(|runtime| root.join(runtime));
        Some(self.wall?.names(self.ndi.name, behind, runtime))
    }
}

/// The last names that worked, for a start with a broken configuration: Resolume has to be on the
/// wall then too.
const FILE: &str = "wall-names.json";

fn left(root: &Path) -> Option<Names> {
    let text = std::fs::read_to_string(root.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn keep(root: &Path, names: &Names) {
    let text = serde_json::to_string(names).map_err(|e| e.to_string());
    let kept =
        text.and_then(|text| file::replace(&root.join(FILE), &text).map_err(|e| e.to_string()));
    if let Err(error) = kept {
        warn!(error, FILE, "the names of the sources are not kept");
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
    /// There while they could be made: whose they show, and where they point.
    sources: Option<(P, Show, [String; 2])>,
    error: Option<String>,
}

impl<P: Points> Wall<P> {
    pub fn new(root: PathBuf, open: Open<P>) -> Wall<P> {
        Wall {
            root,
            open,
            port: ws_api::DEFAULT_PORT,
            names: None,
            sources: None,
            error: None,
        }
    }

    /// The configuration, as long as nobody has said which sources there are. Later only the
    /// service says it: somebody may be writing the file right now.
    pub fn look(&mut self) {
        match file::config::<File>(&self.root) {
            Ok(file) if self.names.is_some() => self.port = file.port,
            _ => self.read(),
        }
    }

    /// Takes the names from the configuration. A broken one takes no sources away.
    fn read(&mut self) {
        let names = match file::config::<File>(&self.root) {
            Ok(file) => {
                self.port = file.port;
                let names = file.names(&self.root);
                if names.is_none() {
                    self.fails(None);
                }
                names
            }
            Err(e) => {
                let names = self.names.clone().or_else(|| left(&self.root));
                self.fails(names.is_none().then_some(e));
                names
            }
        };
        self.take(names);
    }

    fn take(&mut self, names: Option<Names>) {
        if names == self.names {
            return;
        }
        info!(?names, "the sources of the wall");
        let own = |names: &Option<Names>| {
            let names = names.as_ref()?;
            Some((names.wall.clone(), names.runtime.clone()))
        };
        if own(&names) != own(&self.names) {
            // The old ones go first, the new ones may have the same names.
            self.sources = None;
        }
        if let Some(names) = &names {
            keep(&self.root, names);
        }
        self.names = names;
    }

    /// Does what the service says.
    pub fn obey(&mut self, Order { show, names }: Order) {
        match names {
            None => self.read(),
            names => self.take(names),
        }
        self.show(show);
    }

    /// Points both sources there, and makes them when there are none.
    pub fn show(&mut self, show: Show) {
        let Some(names) = &self.names else {
            return;
        };
        let to = names.of(show);
        let done = match self.sources.take() {
            Some((sources, _, now)) if now == *to => Ok(sources),
            Some((mut sources, ..)) => sources.point(to).map(|()| sources),
            None => (self.open)(names, to),
        };
        match done {
            Ok(sources) => {
                self.sources = Some((sources, show, to.clone()));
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
        self.sources.as_ref().map(|(_, shows, _)| *shows)
    }

    pub fn told(&self) -> Told {
        let sources = self.sources.as_ref();
        Told {
            shows: self.shows(),
            receivers: sources.map_or([0; 2], |(sources, ..)| sources.receivers()),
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

    /// What the service says.
    pub fn order(show: Show, sources: Sources, texts: &str) -> Order {
        let names = Some(sources.names(texts.into(), None, None));
        Order { show, names }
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
        assert_eq!(usual.of(Show::WallSongs), &["TXT", "BG"]);
        assert_eq!(usual.runtime, None);
        let own = names(
            "[wall]\ntexts = \"A\"\n[ndi]\nname = \"E\"\nruntime = \"ndi.so\"\n\
             [backgrounds]\nname = \"F\"",
        );
        let own = own.unwrap();
        assert_eq!(own.wall, ["A", "WALL BG"]);
        assert_eq!(own.of(Show::WallSongs), &["E", "Arena - BG"]);
        assert_eq!(own.runtime, Some(root.0.join("ndi.so")));
    }

    #[test]
    fn a_source_is_made_once_and_then_only_turned() {
        let root = Folder::new("turned");
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        wall.look();
        wall.show(Show::Resolume);
        assert_eq!(wall.told(), Told::default(), "the configuration has none");
        root.config("[wall]");
        wall.look();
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
    fn the_service_says_which_sources_there_are() {
        let root = Folder::new("renamed");
        root.config("port = 9000\n[wall]");
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        wall.look();
        assert_eq!(wall.port, 9000);
        let said = |show, texts: &str| order(show, Sources::default(), texts);
        wall.obey(said(Show::WallSongs, "TXT"));
        // Somebody writes the file. It counts when the service has taken it over; only the port
        // is for the next connection.
        for text in ["port = 9001\n[wall]\n[ndi]\nname = \"X\"", "", "[wall"] {
            root.config(text);
            wall.look();
            wall.obey(said(Show::WallSongs, "TXT"));
        }
        assert_eq!(log(), ["open TXT, Arena - BG"]);
        assert_eq!(wall.port, ws_api::DEFAULT_PORT, "that of the empty file");
        // Another stream of ours: whoever receives the sources sees them stay.
        wall.obey(said(Show::WallSongs, "X"));
        wall.obey(said(Show::Resolume, "Y"));
        assert_eq!(
            log()[1..],
            ["point X, Arena - BG", "point Arena - TXT, Arena - BG"]
        );
        // Other names of their own make other ones, and the old ones are gone before.
        let own = Sources {
            texts: "A".into(),
            ..Sources::default()
        };
        wall.obey(order(Show::Resolume, own, "Y"));
        assert_eq!(log()[3..], ["closed", "open Arena - TXT, Arena - BG"]);
        // The service knows of none: then the file decides.
        root.config("[wall");
        wall.obey(Order::default());
        assert_eq!((log().len(), wall.told().error), (5, None));
        root.config("");
        wall.obey(Order::default());
        assert_eq!((log().len(), wall.told()), (6, Told::default()));
    }

    #[test]
    fn a_start_with_a_broken_file_has_resolume_by_the_names_of_before() {
        let root = Folder::new("before");
        let start = || {
            let mut wall = Wall::new(root.0.clone(), Fake::open);
            wall.look();
            wall.show(Show::Resolume);
            wall.told()
        };
        root.config("[wall");
        let error = start().error.unwrap();
        assert!(error.starts_with("config.toml: "), "{error}");
        root.config("[wall]\nresolume_texts = \"R\"");
        assert_eq!(start().shows, Some(Show::Resolume));
        root.config("[wall");
        let told = start();
        assert_eq!((told.shows, told.error), (Some(Show::Resolume), None));
        assert_eq!(
            log(),
            [
                "open R, Arena - BG",
                "closed",
                "open R, Arena - BG",
                "closed"
            ]
        );
        // Nobody can keep them, and the wall has its sources all the same.
        std::fs::remove_file(root.0.join(FILE)).unwrap();
        std::fs::create_dir_all(root.0.join(FILE).join("x")).unwrap();
        root.config("[wall]");
        assert_eq!(start().shows, Some(Show::Resolume));
    }

    #[test]
    fn what_does_not_work_is_told_and_tried_again() {
        let root = Folder::new("broken");
        root.config("[wall]");
        BROKEN.set(true);
        let mut wall = Wall::new(root.0.clone(), Fake::open);
        wall.look();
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
