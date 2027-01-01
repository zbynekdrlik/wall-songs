//! Which sources there are and where they point.

use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tracing::{info, warn};
use ws_api::Show;
use ws_ndi::Seen;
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

/// How long a stream of Resolume may be missing before its place is given up. Resolume needs 14
/// seconds from its start until it sends.
const GONE: Duration = Duration::from_secs(5);

/// What is known from before, for the next start.
const FILE: &str = "wall-names.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The last names that worked: with a broken configuration Resolume has to be on the wall too.
    names: Names,
    /// Resolume had its new names when it was seen last.
    renamed: bool,
}

fn left(root: &Path) -> Option<Kept> {
    let text = std::fs::read_to_string(root.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn keep(root: &Path, kept: &Kept) {
    let text = serde_json::to_string(kept).map_err(|e| e.to_string());
    let done =
        text.and_then(|text| file::replace(&root.join(FILE), &text).map_err(|e| e.to_string()));
    if let Err(error) = done {
        warn!(error, FILE, "the names of the sources are not kept");
    }
}

/// The configuration has no sources for the wall any more.
fn forget(root: &Path) {
    match std::fs::remove_file(root.join(FILE)) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            warn!(error = %e, FILE, "the names of before are still there");
        }
        _ => {}
    }
}

/// One of the two sources of the wall, once it is made.
pub trait Points: Sized {
    fn point(&mut self, to: &str) -> Result<(), String>;

    /// Its receivers look for its name again. When it is only dropped they keep the picture that
    /// they have, from where it comes.
    fn end(self) -> Result<(), String>;
    fn receivers(&self) -> u32;
}

pub trait Net {
    type Source: Points;

    /// Makes the source for the texts (0) or for what is behind them (1), which points there from
    /// the beginning. NDI refuses it when another program on this computer has its name.
    fn open(&mut self, names: &Names, which: usize, to: &str) -> Result<Self::Source, String>;

    /// All sources of this computer, `None` while it only begins to look.
    fn here(&mut self, names: &Names) -> Result<Option<Vec<Seen>>, String>;

    /// Whether pictures of these two come, `None` while it only begins to look. A program that
    /// hangs, or has ended badly, can still have its sources (seen on #23).
    fn moves(&mut self, sources: [Option<&Seen>; 2]) -> [Option<bool>; 2];
}

/// One of the two, the texts or what is behind them.
struct Half<S> {
    /// There while it could be made, and where it points.
    source: Option<(S, String)>,
    /// Where the network saw it. It does so for some seconds after its end too, and then it would
    /// look like one of somebody else.
    own: Vec<String>,
    /// Since when Resolume does not send it.
    gone: Option<Instant>,
}

impl<S: Points> Half<S> {
    fn none() -> Half<S> {
        Half {
            source: None,
            own: Vec::new(),
            gone: None,
        }
    }

    fn turn(&mut self, to: &str) -> Result<(), String> {
        if let Some((mut source, now)) = self.source.take() {
            if now != to {
                source.point(to)?;
            }
            self.source = Some((source, to.into()));
        }
        Ok(())
    }

    /// Its name is free for somebody else.
    fn give_up(&mut self, name: &str) {
        if let Some((source, _)) = self.source.take() {
            let error = source.end().err();
            info!(name, ?error, "the name is free");
        }
    }
}

fn named<'a>(here: &'a [Seen], name: &'a str) -> impl Iterator<Item = &'a Seen> {
    here.iter().filter(move |seen| seen.name == name)
}

/// Whether pictures of both come; one that is not there needs no look.
fn goes_on(moves: [Option<bool>; 2], sources: [Option<&Seen>; 2]) -> Option<bool> {
    let moves = [0, 1].map(|i| sources[i].map_or(Some(false), |_| moves[i]));
    match moves.contains(&Some(false)) {
        true => Some(false),
        false => (!moves.contains(&None)).then_some(true),
    }
}

/// NDI gives a name on one computer only once, to whoever is first. Resolume had those of the
/// wall before, so a switch that takes them too early leaves it without. That is why each source
/// is there only while Resolume is seen under the other name, or while wall-songs is on the wall.
/// Where the songs have no Resolume, a name is free as soon as nobody has it.
/// There it stays as long as Resolume sends nothing, whatever is asked for: nobody goes to a
/// program that is off (zbynekdrlik/wall-songs#68).
pub struct Wall<N: Net> {
    root: PathBuf,
    net: N,
    pub port: u16,
    names: Option<Names>,
    /// The configuration has them no more. What is there stays until Resolume is gone, or the wall
    /// would lose it.
    ends: bool,
    /// The NDI runtime that is loaded. A program cannot load another one.
    loaded: Option<Option<PathBuf>>,
    halves: [Half<N::Source>; 2],
    /// Where both point.
    shows: Show,
    /// Resolume had its new names when it was seen last.
    renamed: bool,
    /// Whether pictures of both streams of Resolume come, under whichever name.
    resolume: Option<bool>,
    /// Somebody else sends under a name of the wall: Resolume, where the songs have one.
    direct: bool,
    error: Option<String>,
}

impl<N: Net> Wall<N> {
    pub fn new(root: PathBuf, net: N) -> Wall<N> {
        Wall {
            root,
            net,
            port: ws_api::DEFAULT_PORT,
            names: None,
            ends: false,
            loaded: None,
            halves: [Half::none(), Half::none()],
            shows: Show::Resolume,
            renamed: false,
            resolume: None,
            direct: false,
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
                    forget(&self.root);
                    self.fails(None);
                }
                names
            }
            Err(e) => {
                let before = || Some(left(&self.root)?.names);
                let names = self.names.clone().or_else(before);
                self.fails(names.is_none().then_some(e));
                names
            }
        };
        self.take(names);
    }

    fn take(&mut self, names: Option<Names>) {
        let ends = names.is_none() && self.names.is_some();
        if ends != self.ends {
            info!(
                ends,
                "whether the sources of the wall are only there for Resolume"
            );
            self.ends = ends;
        }
        let Some(names) = names else {
            return;
        };
        if self.names.as_ref() == Some(&names) {
            return;
        }
        info!(?names, "the sources of the wall");
        let same =
            |before: &Names| (&before.wall, &before.resolume) == (&names.wall, &names.resolume);
        let was_renamed = match &self.names {
            Some(before) => self.renamed && same(before),
            None => left(&self.root).is_some_and(|kept| kept.renamed && same(&kept.names)),
        };
        if let Some(before) = self.names.take() {
            let others = before.wall != names.wall;
            // A Resolume can come now, and nobody has seen whether it has its new names.
            let comes = before.alone && !names.alone && !was_renamed;
            for (half, name) in self.halves.iter_mut().zip(&before.wall) {
                // The old ones go first, the new ones may have the same names.
                if others || comes {
                    half.give_up(name);
                }
                if others {
                    *half = Half::none();
                }
            }
        }
        self.names = Some(names);
        self.renamed = was_renamed;
        self.keep();
    }

    fn keep(&self) {
        if let Some(names) = self.names.clone()
            && !self.ends
        {
            let renamed = self.renamed;
            keep(&self.root, &Kept { names, renamed });
        }
    }

    /// Why this program has to start again.
    pub fn over(&self) -> Option<&'static str> {
        let (loaded, names) = (self.loaded.as_ref()?, self.names.as_ref()?);
        (*loaded != names.runtime).then_some("the configuration names another NDI runtime")
    }

    /// Does what the service says.
    pub fn obey(&mut self, Order { show, names }: Order) {
        match names {
            None => {
                self.read();
                // It has no sources for the wall, so nobody could take wall-songs off it.
                self.show(Show::Resolume);
            }
            names => {
                self.take(names);
                self.show(show);
            }
        }
    }

    /// Points both sources there, and makes them when it is time.
    pub fn show(&mut self, show: Show) {
        self.show_at(show, Instant::now());
    }

    fn show_at(&mut self, show: Show, now: Instant) {
        if self.over().is_some() {
            return;
        }
        let is_empty = self.halves.iter().all(|half| half.source.is_none());
        if self.ends && is_empty {
            (self.names, self.ends) = (None, false);
        }
        let Some(names) = self.names.clone() else {
            (self.resolume, self.direct) = (None, false);
            return;
        };
        self.loaded = Some(names.runtime.clone());
        let (here, mut failed) = match self.net.here(&names) {
            Ok(here) => (here, None),
            Err(e) => (None, Some(e)),
        };
        let held = self.each(|_, half| half.source.is_some());
        // Whose name nobody has, and whose Resolume is there under the new one.
        let (mut free, mut there) = ([false; 2], [false; 2]);
        if let Some(here) = &here {
            let at = |name| named(here, name);
            let mut sends = names.resolume.each_ref().map(|name| at(name).next());
            let new = sends.map(|seen| seen.is_some());
            let mut direct = [false; 2];
            for (i, half) in self.halves.iter_mut().enumerate() {
                let own = at(&names.wall[i]).map(|seen| seen.address.clone());
                let own = own.collect::<Vec<_>>();
                match half.source {
                    Some(_) if own.is_empty() => {}
                    Some(_) => half.own = own,
                    None => {
                        let other = at(&names.wall[i]).find(|s| !half.own.contains(&s.address));
                        direct[i] = other.is_some();
                        sends[i] = other.or(sends[i]);
                    }
                }
            }
            self.know(direct, new);
            self.resolume = goes_on(self.net.moves(sends), sends);
            free = [0, 1].map(|i| !direct[i] && (new[i] || self.renamed || names.alone));
            there = [0, 1].map(|i| !direct[i] && new[i]);
        }
        let show = self.to_whoever_sends(show);
        for (half, there) in self.halves.iter_mut().zip(there) {
            let is_gone = here.is_some() && !there;
            half.gone = is_gone.then(|| half.gone.unwrap_or(now));
        }
        // Both together or none.
        let ours = show == Show::WallSongs && (0..2).all(|i| held[i] || free[i]);
        let mut show = if ours { show } else { Show::Resolume };
        for i in 0..2 {
            if held[i] || self.ends || !(there[i] || ours) {
                continue;
            }
            let to = &names.of(show)[i];
            match self.net.open(&names, i, to) {
                Ok(source) => self.halves[i].source = Some((source, to.clone())),
                Err(e) => failed = failed.or(Some(e)),
            }
        }
        if self.halves.iter().any(|half| half.source.is_none()) {
            show = Show::Resolume;
        }
        for (i, half) in self.halves.iter_mut().enumerate() {
            let is_gone = half.gone.is_some_and(|since| now - since >= GONE);
            if show == Show::Resolume && is_gone {
                half.give_up(&names.wall[i]);
            }
            if let Err(e) = half.turn(&names.of(show)[i]) {
                failed = failed.or(Some(e));
            }
        }
        self.shows = show;
        self.fails(failed);
    }

    /// Resolume gets the wall when its pictures come, and nobody waits in the dark for one that is
    /// off. As long as nobody knows, the wall stays with whoever has it.
    fn to_whoever_sends(&self, show: Show) -> Show {
        match self.resolume {
            // The configuration has no wall any more: whoever has the old names needs the place.
            _ if show == Show::WallSongs || self.ends => show,
            Some(false) => Show::WallSongs,
            None => self.shows,
            Some(true) => Show::Resolume,
        }
    }

    fn each<T>(&self, of: impl Fn(usize, &Half<N::Source>) -> T) -> [T; 2] {
        [of(0, &self.halves[0]), of(1, &self.halves[1])]
    }

    /// Whether somebody sends under the names of the wall, and Resolume under its new ones.
    fn know(&mut self, direct: [bool; 2], new: [bool; 2]) {
        let is_direct = direct.contains(&true);
        if is_direct != self.direct {
            info!(
                ?direct,
                "whether another program sends under the names of the wall"
            );
            self.direct = is_direct;
        }
        let renamed = !is_direct && (self.renamed || new == [true; 2]);
        if renamed != self.renamed {
            self.renamed = renamed;
            self.keep();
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
        let both = self.halves.iter().all(|half| half.source.is_some());
        both.then_some(self.shows)
    }

    pub fn told(&self) -> Told {
        if self.ends {
            return Told::default();
        }
        let receivers =
            |half: &Half<N::Source>| half.source.as_ref().map_or(0, |(s, _)| s.receivers());
        Told {
            shows: self.shows(),
            receivers: self.halves.each_ref().map(receivers),
            resolume: self.resolume,
            direct: self.direct,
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
        /// NDI does not work with sources that have this in their names.
        static BROKEN: RefCell<Option<&'static str>> = const { RefCell::new(None) };
        /// What others send; nothing is known at the beginning.
        static HERE: RefCell<Option<Vec<Seen>>> = const { RefCell::new(None) };
        /// Whether pictures come from a source with this name, when not.
        static STILL: RefCell<Vec<(&'static str, Option<bool>)>> = const { RefCell::new(Vec::new()) };
        /// Whose pictures were looked at last.
        static WATCHED: RefCell<[Option<String>; 2]> = const { RefCell::new([None, None]) };
    }

    /// What was done with the sources in this test.
    pub fn log() -> Vec<String> {
        LOG.with_borrow(Clone::clone)
    }

    fn does(what: String) -> Result<(), String> {
        if BROKEN.with_borrow(|broken| broken.is_some_and(|broken| what.contains(broken))) {
            return Err(format!("no NDI for {what}"));
        }
        LOG.with_borrow_mut(|log| log.push(what));
        Ok(())
    }

    /// `NAME` or `NAME @ADDRESS`.
    fn sent(names: &[&str]) {
        let seen = names.iter().map(|text| {
            let (name, address) = text.split_once(" @").unwrap_or((text, "resolume"));
            let (name, address) = (name.into(), address.into());
            Seen { name, address }
        });
        HERE.set(Some(seen.collect()));
    }

    /// Takes the place of NDI, which CI does not have.
    pub struct Fake;

    /// Its name on the wall without the program.
    pub struct One(&'static str);

    /// Both programs send, Resolume under its new names.
    const BOTH: [&str; 3] = ["Arena - Resolume BG", "Arena - Resolume TXT", "TXT"];

    pub fn net() -> Fake {
        sent(&BOTH);
        Fake
    }

    impl Net for Fake {
        type Source = One;

        fn open(&mut self, names: &Names, which: usize, to: &str) -> Result<One, String> {
            let here = HERE.with_borrow(Clone::clone).expect("nobody knows yet");
            let taken = |seen: &Seen| seen.name == names.wall[which] && seen.address == "resolume";
            assert!(!here.iter().any(taken), "two of one name");
            let name = ["texts", "background"][which];
            does(format!("{name}: {to}")).map(|()| One(name))
        }

        fn here(&mut self, _: &Names) -> Result<Option<Vec<Seen>>, String> {
            Ok(HERE.with_borrow(Clone::clone))
        }

        fn moves(&mut self, sources: [Option<&Seen>; 2]) -> [Option<bool>; 2] {
            WATCHED.set(sources.map(|seen| Some(seen?.name.clone())));
            sources.map(|seen| {
                let name = &seen?.name;
                let still = STILL.with_borrow(Clone::clone);
                let still = still.iter().find(|(still, _)| still == name);
                still.map_or(Some(true), |(_, moves)| *moves)
            })
        }
    }

    impl Points for One {
        fn point(&mut self, to: &str) -> Result<(), String> {
            does(format!("{} -> {to}", self.0))
        }

        fn end(self) -> Result<(), String> {
            does(format!("{} free", self.0))
        }

        fn receivers(&self) -> u32 {
            if self.0 == "texts" { 2 } else { 1 }
        }
    }

    impl Drop for One {
        fn drop(&mut self) {
            LOG.with_borrow_mut(|log| log.push(format!("{} closed", self.0)));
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
        assert_eq!(own.wall, ["A", "Arena - BG"]);
        assert_eq!(own.of(Show::WallSongs), &["E", "Arena - Resolume BG"]);
        assert_eq!(own.runtime, Some(root.0.join("ndi.so")));
    }

    /// What the wall was told to do since the last question.
    fn news() -> Vec<String> {
        LOG.take()
    }

    fn state(wall: &Wall<Fake>) -> (Option<Show>, Option<bool>, bool) {
        let told = wall.told();
        (told.shows, told.resolume, told.direct)
    }

    /// The names are given up, so that somebody else can have them.
    const FREE: [&str; 4] = [
        "texts free",
        "texts closed",
        "background free",
        "background closed",
    ];

    const RESOLUME: [&str; 2] = [
        "texts: Arena - Resolume TXT",
        "background: Arena - Resolume BG",
    ];

    #[test]
    fn a_source_is_made_once_and_then_only_turned() {
        let root = Folder::new("turned");
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        wall.show(Show::Resolume);
        assert_eq!(wall.told(), Told::default(), "the configuration has none");
        root.config("[wall]\n[backgrounds]\nfolders = [\"loops\"]");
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
                resolume: Some(true),
                direct: false,
                error: None,
            };
            assert_eq!(wall.told(), expected);
        }
        let turned = [
            "texts -> TXT",
            "background -> BG",
            "texts -> Arena - Resolume TXT",
            "background -> Arena - Resolume BG",
        ];
        assert_eq!(news(), [&RESOLUME[..], &turned].concat());
    }

    #[test]
    fn while_resolume_has_the_names_of_the_wall_there_are_no_sources() {
        let root = Folder::new("taken");
        root.config("[wall]");
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        HERE.set(None);
        wall.show(Show::WallSongs);
        assert_eq!(wall.told(), Told::default(), "it has only begun to look");
        // It may just not run yet, and would not get its names after us.
        sent(&["TXT"]);
        for show in [Show::Resolume, Show::WallSongs] {
            wall.show(show);
            assert_eq!(state(&wall), (None, Some(false), false));
        }
        sent(&["TXT", "Arena - TXT", "Arena - BG"]);
        wall.show(Show::WallSongs);
        assert_eq!(state(&wall), (None, Some(true), true));
        assert_eq!(news(), [""; 0]);
        // Only one of its screens has the new name: that one needs a source, and both cannot be
        // changed.
        sent(&["TXT", "Arena - Resolume TXT", "Arena - BG"]);
        wall.show(Show::WallSongs);
        assert_eq!(state(&wall), (None, Some(true), true));
        assert_eq!(wall.told().receivers, [2, 0]);
        assert_eq!(news(), RESOLUME[..1]);
        sent(&BOTH);
        wall.show(Show::WallSongs);
        assert_eq!(state(&wall), (Some(Show::WallSongs), Some(true), false));
        assert_eq!(news(), [RESOLUME[1], "texts -> TXT"]);
    }

    #[test]
    fn a_resolume_that_hangs_does_not_send() {
        let new = ["Arena - Resolume TXT", "Arena - Resolume BG"];
        let old = ["Arena - TXT", "Arena - BG"];
        for (names, is_direct) in [(new, false), (old, true)] {
            let root = Folder::new(&format!("still-{is_direct}"));
            root.config("[wall]");
            let mut wall = Wall::new(root.0.clone(), net());
            wall.look();
            sent(&names);
            for (texts, background, expected) in [
                (Some(true), Some(true), Some(true)),
                (None, Some(true), None),
                (Some(false), Some(true), Some(false)),
                (None, Some(true), None),
                (Some(true), Some(false), Some(false)),
                (None, Some(false), Some(false)),
                (Some(true), Some(true), Some(true)),
            ] {
                let before = wall.shows();
                STILL.set(vec![(names[0], texts), (names[1], background)]);
                wall.show(Show::Resolume);
                // wall-songs has the wall until it goes on. As long as nobody knows, nothing moves.
                let shows = match expected {
                    _ if is_direct => None,
                    Some(true) => Some(Show::Resolume),
                    Some(false) => Some(Show::WallSongs),
                    None => before,
                };
                assert_eq!(state(&wall), (shows, expected, is_direct));
                assert_eq!(WATCHED.take(), names.map(|name| Some(name.into())));
            }
            // Its end is seen by the names, and nobody may be looked at who is not there.
            sent(&[]);
            wall.show(Show::Resolume);
            assert_eq!(wall.told().resolume, Some(false));
            assert_eq!(WATCHED.take(), [None, None]);
        }
    }

    /// The two of the switch, as the network sees them.
    const OWN: [&str; 2] = ["Arena - TXT @switch", "Arena - BG @switch"];

    #[test]
    fn nobody_waits_on_the_wall_for_a_resolume_that_is_off() {
        let root = Folder::new("off");
        root.config("[wall]\n[backgrounds]\nfolders = [\"loops\"]");
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        let (resolume, ours) = (Some(Show::Resolume), Some(Show::WallSongs));
        wall.show_at(Show::Resolume, at(0));
        assert_eq!(state(&wall), (resolume, Some(true), false));
        assert_eq!(news(), RESOLUME);
        // Somebody closes it, and it stays off.
        sent(&["TXT", "BG", OWN[0], OWN[1]]);
        for seconds in [1, 60] {
            wall.show_at(Show::Resolume, at(seconds));
            assert_eq!(state(&wall), (ours, Some(false), false));
        }
        assert_eq!(news(), ["texts -> TXT", "background -> BG"]);
        // It starts: its names come before its pictures.
        sent(&[&BOTH[..], &OWN].concat());
        for (moves, shows) in [(None, ours), (Some(false), ours), (Some(true), resolume)] {
            STILL.set(vec![("Arena - Resolume TXT", moves)]);
            wall.show_at(Show::Resolume, at(61));
            assert_eq!(state(&wall), (shows, moves, false));
        }
        assert_eq!(
            news(),
            [
                "texts -> Arena - Resolume TXT",
                "background -> Arena - Resolume BG"
            ]
        );
        // After a restart of the PC only wall-songs is there, or not even that yet.
        for here in [&["TXT", "BG"][..], &[]] {
            sent(here);
            let mut wall = Wall::new(root.0.clone(), Fake);
            wall.look();
            wall.show_at(Show::Resolume, at(0));
            assert_eq!(state(&wall), (ours, Some(false), false));
        }
    }

    #[test]
    fn a_name_that_resolume_may_still_want_is_free_soon_after_its_end() {
        let root = Folder::new("back");
        root.config("[wall]");
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        // Nobody has ever seen both of its screens under their new names.
        let one = ["TXT", "Arena - Resolume TXT", OWN[0]];
        sent(&one[..2]);
        wall.show_at(Show::Resolume, at(0));
        assert_eq!(news(), RESOLUME[..1]);
        // Its screen is only set up anew. Our own source is seen too.
        sent(&["TXT", OWN[0]]);
        wall.show_at(Show::Resolume, at(1000));
        wall.show_at(Show::Resolume, at(5999));
        assert_eq!(state(&wall), (None, Some(false), false));
        sent(&one);
        wall.show_at(Show::Resolume, at(6000));
        assert_eq!(news(), [""; 0]);
        // It ends, and the network does not name ours for a while.
        sent(&["TXT"]);
        wall.show_at(Show::Resolume, at(7000));
        assert_eq!(news(), [""; 0]);
        wall.show_at(Show::Resolume, at(12_000));
        assert_eq!(news(), FREE[..2]);
        assert_eq!(wall.told().receivers, [0, 0]);
        // It does so after their end.
        sent(&["TXT", OWN[0]]);
        wall.show_at(Show::Resolume, at(12_500));
        assert_eq!(state(&wall), (None, Some(false), false));
        // Resolume is there again, under the old names.
        sent(&["TXT", "Arena - TXT", "Arena - BG"]);
        wall.show_at(Show::WallSongs, at(70_000));
        assert_eq!(state(&wall), (None, Some(true), true));
        sent(&["TXT"]);
        wall.show_at(Show::WallSongs, at(80_000));
        assert_eq!(state(&wall), (None, Some(false), false), "it may come back");
        assert_eq!(news(), [""; 0]);
        // Both have their new names, and somebody takes wall-songs, which needs both.
        sent(&BOTH);
        wall.show_at(Show::WallSongs, at(81_000));
        assert_eq!(state(&wall), (Some(Show::WallSongs), Some(true), false));
        assert_eq!(news(), ["texts: TXT", RESOLUME[1]]);
    }

    #[test]
    fn a_restart_knows_whether_resolume_has_its_new_names() {
        let root = Folder::new("known");
        root.config("[wall]");
        let start = |here: &[&str]| {
            let mut wall = Wall::new(root.0.clone(), Fake);
            sent(here);
            wall.look();
            wall.show(Show::WallSongs);
            wall.shows()
        };
        assert_eq!(start(&["TXT"]), None);
        assert_eq!(start(&BOTH), Some(Show::WallSongs));
        assert_eq!(start(&["TXT"]), Some(Show::WallSongs));
        root.config("[wall]\nresolume_texts = \"R\"");
        assert_eq!(start(&["TXT"]), None, "nobody has seen these");
        root.config("[wall]");
        assert_eq!(start(&BOTH), Some(Show::WallSongs));
        assert_eq!(start(&["TXT", "Arena - BG"]), None);
        assert_eq!(start(&["TXT"]), None);
        // Without `[wall]` nothing is left of it.
        assert_eq!(start(&BOTH), Some(Show::WallSongs));
        root.config("");
        assert_eq!(start(&BOTH), None);
        root.config("[wall");
        assert_eq!(start(&BOTH), None);
        root.config("[wall]");
        assert_eq!(start(&["TXT"]), None);
    }

    #[test]
    fn where_the_songs_have_no_resolume_nobody_waits_for_it() {
        let root = Folder::new("alone");
        let start = |here: &[&str]| {
            let mut wall = Wall::new(root.0.clone(), Fake);
            sent(here);
            wall.look();
            wall.show(Show::WallSongs);
            (wall.shows(), wall.told().direct)
        };
        let ours = (Some(Show::WallSongs), false);
        root.config("[wall]\nresolume = false");
        assert_eq!(start(&["TXT"]), ours, "a new computer");
        root.config("[wall]\nresolume = false\ntexts = \"T\"");
        assert_eq!(start(&["TXT"]), ours, "another name");
        // Another program has one of the names, and gives it back.
        assert_eq!(start(&["TXT", "Arena - BG"]), (None, true));
        assert_eq!(start(&["TXT"]), ours, "after another program");
        root.config("[wall]");
        assert_eq!(start(&["TXT"]), (None, false), "it is waited for again");
    }

    #[test]
    fn a_resolume_that_comes_to_the_computer_may_have_its_old_names() {
        let root = Folder::new("comes");
        let start = |here: &[&str]| {
            root.config("[wall]\nresolume = false");
            let mut wall = Wall::new(root.0.clone(), Fake);
            sent(here);
            wall.look();
            wall.show(Show::WallSongs);
            sent(&[here, &OWN].concat());
            wall.show(Show::WallSongs);
            assert_eq!(wall.shows(), Some(Show::WallSongs));
            let mut names = wall.names.clone().unwrap();
            names.alone = false;
            let show = Show::WallSongs;
            wall.obey(Order {
                show,
                names: Some(names),
            });
            (wall.shows(), wall.told().direct)
        };
        assert_eq!(start(&["TXT"]), (None, false), "nobody has seen it");
        let ours = (Some(Show::WallSongs), false);
        assert_eq!(start(&BOTH), ours, "it has its new ones");
    }

    #[test]
    fn another_stream_of_ours_takes_no_source_from_the_wall() {
        let root = Folder::new("stream");
        root.config("[wall]\nresolume = false");
        sent(&["TXT"]);
        let mut wall = Wall::new(root.0.clone(), Fake);
        wall.look();
        wall.show(Show::WallSongs);
        let before = log().len();
        let mut names = wall.names.clone().unwrap();
        names.ours[0] = "WORDS".into();
        let show = Show::WallSongs;
        wall.obey(Order {
            show,
            names: Some(names),
        });
        assert_eq!(log()[before..], ["texts -> WORDS"]);
    }

    #[test]
    fn the_names_kept_by_a_version_before_are_still_known() {
        let root = Folder::new("kept before");
        root.config("[wall]");
        sent(&BOTH);
        let mut wall = Wall::new(root.0.clone(), Fake);
        wall.look();
        wall.show(Show::WallSongs);
        let path = root.0.join(FILE);
        let text = std::fs::read_to_string(&path).unwrap();
        let mut kept: serde_json::Value = serde_json::from_str(&text).unwrap();
        let names = kept["names"].as_object_mut().unwrap();
        names.remove("alone").expect("its name");
        std::fs::write(&path, kept.to_string()).unwrap();
        assert_eq!(left(&root.0).map(|kept| kept.renamed), Some(true));
    }

    #[test]
    fn resolume_has_to_be_seen_beside_other_names_again() {
        let root = Folder::new("beside");
        root.config("[wall]");
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        wall.obey(order(Show::WallSongs, Sources::default(), "TXT"));
        assert_eq!(wall.shows(), Some(Show::WallSongs));
        sent(&["TXT"]);
        let other = Sources {
            texts: "A".into(),
            ..Sources::default()
        };
        wall.obey(order(Show::WallSongs, other, "TXT"));
        assert_eq!(wall.shows(), None, "it may have this name as well");
    }

    #[test]
    fn the_service_says_which_sources_there_are() {
        let root = Folder::new("renamed");
        root.config("port = 9000\n[wall]");
        let mut wall = Wall::new(root.0.clone(), net());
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
        assert_eq!(news(), ["texts: TXT", RESOLUME[1]]);
        assert_eq!(wall.port, ws_api::DEFAULT_PORT, "that of the empty file");
        // Another stream of ours: whoever receives the sources sees them stay.
        wall.obey(said(Show::WallSongs, "X"));
        wall.obey(said(Show::Resolume, "Y"));
        assert_eq!(news(), ["texts -> X", "texts -> Arena - Resolume TXT"]);
        // Other names of their own make other ones, and the old ones are gone before.
        let own = Sources {
            texts: "A".into(),
            ..Sources::default()
        };
        wall.obey(order(Show::WallSongs, own.clone(), "Y"));
        assert_eq!(news(), [&FREE[..], &["texts: Y", RESOLUME[1]]].concat());
        // The service knows of none. Then the file decides, and nobody could take wall-songs off
        // the wall any more.
        root.config("[wall");
        let nameless = Order {
            show: Show::WallSongs,
            names: None,
        };
        wall.obey(nameless.clone());
        assert_eq!(news(), ["texts -> Arena - Resolume TXT"]);
        assert_eq!(wall.told().error, None);
        wall.obey(order(Show::WallSongs, own, "Y"));
        assert_eq!(news(), ["texts -> Y"]);
    }

    #[test]
    fn without_a_wall_in_the_configuration_resolume_stays_until_it_ends() {
        let root = Folder::new("without");
        root.config("[wall]");
        let start = Instant::now();
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        let said = || order(Show::WallSongs, Sources::default(), "TXT");
        wall.obey(said());
        assert_eq!(news(), ["texts: TXT", RESOLUME[1]]);
        root.config("");
        for _ in 0..2 {
            wall.obey(Order::default());
            assert_eq!(wall.told(), Told::default());
        }
        assert_eq!(news(), ["texts -> Arena - Resolume TXT"]);
        assert!(!root.0.join(FILE).exists());
        // Somebody changes his mind.
        root.config("[wall]");
        wall.obey(said());
        assert_eq!(wall.shows(), Some(Show::WallSongs));
        assert_eq!(news(), ["texts -> TXT"]);
        // Resolume gets its old names.
        root.config("");
        wall.obey(Order::default());
        news();
        sent(&["TXT"]);
        wall.show_at(Show::Resolume, start + Duration::from_secs(60));
        wall.show_at(Show::Resolume, start + Duration::from_secs(66));
        assert_eq!(news(), FREE);
        // And nothing is made for the new ones any more.
        sent(&BOTH);
        for _ in 0..2 {
            wall.obey(Order::default());
        }
        assert_eq!((news(), wall.told()), (vec![], Told::default()));
        assert!(!root.0.join(FILE).exists());
    }

    #[test]
    fn another_runtime_is_for_the_next_start() {
        let root = Folder::new("runtime");
        root.config("[wall]");
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        wall.show(Show::Resolume);
        assert_eq!(wall.over(), None);
        let names = Sources::default().names("TXT".into(), None, Some("ndi.so".into()));
        let show = Show::WallSongs;
        let names = Some(names);
        wall.obey(Order { show, names });
        assert!(wall.over().unwrap().contains("another NDI runtime"));
        assert_eq!(news(), RESOLUME, "nothing happens to them before");
    }

    #[test]
    fn a_start_with_a_broken_file_has_resolume_by_the_names_of_before() {
        let root = Folder::new("before");
        let start = || {
            let mut wall = Wall::new(root.0.clone(), net());
            sent(&["R", "Arena - Resolume TXT", "Arena - Resolume BG"]);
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
        let once = ["texts: R", RESOLUME[1], "texts closed", "background closed"];
        assert_eq!(news(), [once, once].concat());
        // Nobody can keep them, and the wall has its sources all the same.
        std::fs::remove_file(root.0.join(FILE)).unwrap();
        std::fs::create_dir_all(root.0.join(FILE).join("x")).unwrap();
        root.config("[wall]");
        assert_eq!(start().shows, Some(Show::Resolume));
    }

    #[test]
    fn what_does_not_work_is_told_and_tried_again() {
        let root = Folder::new("broken");
        root.config("[wall]\n[backgrounds]\nfolders = [\"loops\"]");
        let mut wall = Wall::new(root.0.clone(), net());
        wall.look();
        let mut show = |show, broken| {
            BROKEN.set(broken);
            wall.show(show);
            (wall.shows(), wall.told().error)
        };
        let error = |what: &str| (None, Some(format!("no NDI for {what}")));
        let done = |show| (Some(show), None);
        assert_eq!(show(Show::Resolume, Some("texts")), error(RESOLUME[0]));
        assert_eq!(news(), RESOLUME[1..]);
        assert_eq!(show(Show::Resolume, None), done(Show::Resolume));
        // It is there and cannot be turned: it is made again the next time.
        let turned = show(Show::WallSongs, Some("background -> BG"));
        assert_eq!(turned, error("background -> BG"));
        // One alone is not on the wall.
        assert_eq!(
            show(Show::WallSongs, Some("background: BG")),
            error("background: BG")
        );
        assert_eq!(news().last().unwrap(), "texts -> Arena - Resolume TXT");
        assert_eq!(show(Show::WallSongs, None), done(Show::WallSongs));
        assert_eq!(news(), ["background: BG", "texts -> TXT"]);
    }
}
