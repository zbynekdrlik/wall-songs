//! `config.toml` in the root directory. Every key is optional. What is wrong with a value begins
//! with its key, also for whoever changes it from outside ([`crate::settings`]).

pub mod edit;

use rig_service::Machine;
use serde::{Deserialize, Serialize};
use spout_out::check_name;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use ws_api::DEFAULT_PORT;
use ws_wire::wall::{Names, Sources};
use wstack_https::is_public;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub port: u16,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub ndi: NdiConfig,
    /// The same pictures over Spout. Without it they go out only over NDI.
    pub spout: Option<SpoutConfig>,
    pub backgrounds: BackgroundsConfig,
    pub midi: MidiConfig,
    /// The Dante device that receives the band. It belongs to the program that listens, the
    /// service only has to know whether there is one.
    pub sound: Option<ws_wire::Settings>,
    pub ableset: AbleSetConfig,
    pub presenter: PresenterConfig,
    pub lights: LightsConfig,
    /// The name of this PC in the rig and its addresses there, for the check of the rig.
    pub machine: Option<Machine>,
    /// Who makes drafts of motions. It is asked only when somebody has given it a key.
    pub ai: AiConfig,
    /// The public name of the page. Without it the page is served only over plain HTTP.
    pub tls: Option<TlsConfig>,
    /// The sources that the wall takes, for the program that switches it. The service only has to
    /// know whether there are any.
    pub wall: Option<Sources>,
    /// The song that plays by itself until the first note.
    pub song: Option<PathBuf>,
    /// The style of the event; without it `themes/event.toml`, and the built-in one as long as
    /// that file is not there.
    pub theme: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NdiConfig {
    /// The name of the NDI source.
    pub name: String,
    /// The library of the NDI runtime when it is not where its installer puts it.
    pub runtime: Option<PathBuf>,
}

/// The names under which a Resolume on the same computer finds the two pictures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SpoutConfig {
    pub texts: String,
    pub background: String,
}

/// What is behind the texts goes out as a stream of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BackgroundsConfig {
    /// The name of its NDI source.
    pub name: String,
    /// Where the loops and photos are, with everything inside. Without a folder there is no
    /// second stream.
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MidiConfig {
    /// Off where the place in AbleSet leads every song: then nothing is missing without the port.
    pub listen: bool,
    /// How the name of the port begins on which Ableton sends its notes.
    pub port: String,
    /// The computer that sends the notes. Without it nobody watches whether it is there.
    pub from: Option<Sender>,
}

/// Written `name:port` or `address:port`; the port is that of its connection with this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sender {
    pub name: String,
    pub port: u16,
}

impl TryFrom<String> for Sender {
    type Error = String;

    fn try_from(text: String) -> Result<Sender, String> {
        let parts = text.rsplit_once(':');
        let good = |name: &str| !name.is_empty() && !name.contains(['/', ':', ' ']);
        match parts.map(|(name, port)| (name, port.parse())) {
            Some((name, Ok(port))) if good(name) => Ok(Sender {
                name: name.into(),
                port,
            }),
            _ => Err(format!("{text:?} is not a name and a port, name:37000")),
        }
    }
}

impl From<Sender> for String {
    fn from(Sender { name, port }: Sender) -> String {
        format!("{name}:{port}")
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AbleSetConfig {
    /// `http://name`. Without it nobody knows the songs of the nearest event.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PresenterConfig {
    /// Its address, `http://name` or `http://name:port`. Without it Presenter is not followed.
    pub url: Option<String>,
    /// The library with the songs of the band. Only there a number means the song that has this
    /// number everywhere.
    pub library: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LightsConfig {
    /// The service with the colour scenes, `http://127.0.0.1:port`. Without it the songs do not
    /// change the lights.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsConfig {
    /// The certificate is for this name.
    pub name: String,
    /// Where the page is served over HTTPS, beside its own port.
    #[serde(default = "https")]
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AiConfig {
    /// Where questions go in the way of OpenRouter, and the key with them.
    pub address: String,
    /// The name of the model there.
    pub model: String,
}

/// The port that a browser takes by itself.
fn https() -> u16 {
    443
}

impl Default for Config {
    fn default() -> Config {
        Config {
            port: DEFAULT_PORT,
            width: 1920,
            height: 1080,
            fps: 60,
            ndi: NdiConfig::default(),
            spout: None,
            backgrounds: BackgroundsConfig::default(),
            midi: MidiConfig::default(),
            sound: None,
            ableset: AbleSetConfig::default(),
            presenter: PresenterConfig::default(),
            lights: LightsConfig::default(),
            machine: None,
            ai: AiConfig::default(),
            tls: None,
            wall: None,
            song: None,
            theme: None,
        }
    }
}

impl Default for AiConfig {
    fn default() -> AiConfig {
        AiConfig {
            address: "https://openrouter.ai/api/v1".into(),
            model: "anthropic/claude-sonnet-5.6".into(),
        }
    }
}

impl Default for NdiConfig {
    fn default() -> NdiConfig {
        NdiConfig {
            name: "TXT".into(),
            runtime: None,
        }
    }
}

impl Default for SpoutConfig {
    fn default() -> SpoutConfig {
        SpoutConfig {
            texts: "wall-songs TXT".into(),
            background: "wall-songs BG".into(),
        }
    }
}

impl Default for BackgroundsConfig {
    fn default() -> BackgroundsConfig {
        BackgroundsConfig {
            name: "BG".into(),
            folders: Vec::new(),
        }
    }
}

impl Default for MidiConfig {
    fn default() -> MidiConfig {
        MidiConfig {
            listen: true,
            port: "Ableton-FOH".into(),
            from: None,
        }
    }
}

impl Default for PresenterConfig {
    fn default() -> PresenterConfig {
        PresenterConfig {
            url: None,
            library: "NEW LEVEL".into(),
        }
    }
}

impl Config {
    pub const FILE: &str = "config.toml";

    /// Reads the configuration of a root directory; a missing file is the default.
    pub fn load(root: &Path) -> Result<Config, String> {
        let (_, config) = Config::written(root)?;
        Ok(config.seen_from(root))
    }

    /// What the switch of the wall has to know.
    pub fn names(&self) -> Option<Names> {
        let behind = !self.backgrounds.folders.is_empty();
        let behind = behind.then(|| self.backgrounds.name.clone());
        let wall = self.wall.clone()?;
        Some(wall.names(self.ndi.name.clone(), behind, self.ndi.runtime.clone()))
    }

    pub fn texts_over_spout(&self) -> Option<&str> {
        self.spout.as_ref().map(|spout| spout.texts.as_str())
    }

    pub fn background_over_spout(&self) -> Option<&str> {
        self.spout.as_ref().map(|spout| spout.background.as_str())
    }

    /// What opens Resolume, and what it is told; nothing when somebody has to do it by hand.
    pub fn start_of_resolume(&self) -> Vec<String> {
        let wall = self.wall.as_ref();
        wall.map(|wall| wall.start.clone()).unwrap_or_default()
    }

    /// Whether the songs have no Resolume on this computer, only wall-songs.
    pub fn is_alone(&self) -> bool {
        self.wall.as_ref().is_some_and(|wall| !wall.resolume)
    }

    /// The text of the file and what it says, with its paths as they stand there.
    pub fn written(root: &Path) -> Result<(String, Config), String> {
        let path = root.join(Config::FILE);
        let told = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let text = crate::files::read_text(&path).map_err(|e| told(&e))?;
        let text = text.unwrap_or_default();
        let config = Config::parse(&text).map_err(|e| told(&e))?;
        Ok((text, config))
    }

    pub fn parse(text: &str) -> Result<Config, String> {
        let config: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        config.check()?;
        Ok(config)
    }

    /// The style of the event: the file that `theme` names, or the one that the page makes.
    pub fn theme_file(&self, root: &Path) -> PathBuf {
        let named = self.theme.clone();
        named.unwrap_or_else(|| root.join("themes").join("event.toml"))
    }

    /// Relative paths are seen from the root directory.
    fn seen_from(mut self, root: &Path) -> Config {
        let paths = [&mut self.song, &mut self.theme, &mut self.ndi.runtime];
        let folders = &mut self.backgrounds.folders;
        for path in paths.into_iter().flatten().chain(folders) {
            *path = root.join(&path);
        }
        self
    }

    pub fn check(&self) -> Result<(), String> {
        for (key, value, least, most) in [
            ("fps", self.fps, 1, 240),
            ("width", self.width, 16, 8192),
            ("height", self.height, 16, 8192),
        ] {
            if !(least..=most).contains(&value) {
                return Err(format!("{key} = {value} is not between {least} and {most}"));
            }
        }
        if self.backgrounds.name == self.ndi.name {
            return Err("backgrounds.name: the stream of the texts has this name".into());
        }
        if let Some(SpoutConfig { texts, background }) = &self.spout {
            for (key, name) in [("texts", texts), ("background", background)] {
                if name.trim().is_empty() {
                    return Err(format!("spout.{key}: the source has no name"));
                }
                check_name(name).map_err(|e| format!("spout.{key}: {e}"))?;
            }
            if texts == background {
                return Err("spout.background: the texts have this name".into());
            }
        }
        if self.midi.port.trim().is_empty() {
            // Every name begins with nothing: it would listen to any port.
            return Err("midi.port: the port has no name".into());
        }
        if let Some(machine) = &self.machine {
            check(machine).map_err(|e| format!("machine.{e}"))?;
        }
        if !is_private(&self.ai.address) {
            let address = &self.ai.address;
            return Err(format!(
                "ai.address: {address:?} does not begin with https://, so others could read the key"
            ));
        }
        if self.ai.model.trim().is_empty() {
            return Err("ai.model: the model has no name".into());
        }
        if let Some(tls) = &self.tls {
            if !is_public(&tls.name) {
                let name = &tls.name;
                return Err(format!(
                    "tls.name: {name:?} is no name of the internet, like songs.example.org"
                ));
            }
            if tls.port == self.port {
                return Err("tls.port: the page over plain HTTP has this port".into());
            }
        }
        if let Some(wall) = &self.wall {
            check_wall(wall, [&self.ndi.name, &self.backgrounds.name])?;
        }
        let addresses = [
            ("ableset.url", &self.ableset.url),
            ("presenter.url", &self.presenter.url),
            ("lights.url", &self.lights.url),
        ];
        for (key, url) in addresses {
            if let Some(url) = url.as_ref().filter(|url| !url.starts_with("http://")) {
                return Err(format!("{key}: {url:?} does not begin with http://"));
            }
        }
        Ok(())
    }
}

/// The check of the rig puts everything together that has one name or one address, so a blank name
/// or the address that every PC has for itself would join strangers.
fn check(machine: &Machine) -> Result<(), String> {
    if machine.name.trim().is_empty() {
        return Err("name: the name is blank".into());
    }
    for address in &machine.addresses {
        let parsed: Result<Ipv4Addr, _> = address.parse();
        if !parsed.is_ok_and(|ip| !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified())
        {
            return Err(format!(
                "addresses: {address:?} is no address in the rig, like 10.0.0.7"
            ));
        }
    }
    Ok(())
}

/// The two sources of the wall point to the others, so their names have to be new: NDI would
/// give a second source with the same name another one, and the wall would look for it in vain.
fn check_wall(wall: &Sources, ours: [&String; 2]) -> Result<(), String> {
    let named = [
        ("texts", &wall.texts),
        ("background", &wall.background),
        ("resolume_texts", &wall.resolume_texts),
        ("resolume_background", &wall.resolume_background),
    ];
    for (i, (key, name)) in named.into_iter().enumerate() {
        if name.trim().is_empty() {
            return Err(format!("wall.{key}: the source has no name"));
        }
        let before = named[..i].iter().map(|(_, name)| *name);
        if before.chain(ours).any(|other| other == name) {
            return Err(format!("wall.{key}: another source has the name {name:?}"));
        }
    }
    let program = wall.start.first();
    if program.is_some_and(|name| name.trim().is_empty()) {
        return Err("wall.start: the program has no name".into());
    }
    Ok(())
}

/// Whether nobody on the way can read what goes to this address. Within this computer nobody can.
fn is_private(address: &str) -> bool {
    let inside = ["http://127.0.0.1:", "http://localhost:"];
    address.starts_with("https://") || inside.iter().any(|begin| address.starts_with(begin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        Ok(Config::parse(text)?.seen_from(Path::new("/root")))
    }

    #[test]
    fn nothing_written_is_the_stream_the_wall_expects() {
        let config = parse("").unwrap();
        assert_eq!((config.width, config.height, config.fps), (1920, 1080, 60));
        assert_eq!((config.port, config.ndi.name.as_str()), (8940, "TXT"));
        assert_eq!(config.backgrounds.name, "BG");
        assert!(config.backgrounds.folders.is_empty(), "no second stream");
        assert_eq!(config.midi.port, "Ableton-FOH");
        assert_eq!((config.ableset.url, config.presenter.url), (None, None));
        assert_eq!(config.presenter.library, "NEW LEVEL");
        assert_eq!(config.ai.address, "https://openrouter.ai/api/v1");
        assert_eq!(config.ai.model, "anthropic/claude-sonnet-5.6");
        assert_eq!(
            (config.song, config.theme, config.ndi.runtime),
            (None, None, None)
        );
    }

    #[test]
    fn nothing_goes_over_spout_until_somebody_asks_for_it() {
        let names = |text| {
            let config = parse(text).unwrap();
            let names = [config.texts_over_spout(), config.background_over_spout()];
            names.map(|name| name.map(String::from))
        };
        let some = |name: &str| Some(name.to_string());
        assert_eq!(names(""), [None, None]);
        assert_eq!(
            names("[spout]"),
            [some("wall-songs TXT"), some("wall-songs BG")]
        );
        assert_eq!(
            names("[spout]\ntexts = \"A\"\nbackground = \"B\""),
            [some("A"), some("B")]
        );
    }

    #[test]
    fn paths_are_seen_from_the_root() {
        let absolute = if cfg!(windows) {
            "C:/ndi.dll"
        } else {
            "/opt/ndi.so"
        };
        let config = parse(&format!(
            "song = \"songs/900.toml\"\n[ndi]\nname = \"TEST\"\nruntime = \"{absolute}\"\n\
             [backgrounds]\nfolders = [\"loops\", \"{absolute}\"]"
        ))
        .unwrap();
        assert_eq!(config.song, Some(Path::new("/root").join("songs/900.toml")));
        assert_eq!(config.ndi.runtime, Some(PathBuf::from(absolute)));
        let folders = [Path::new("/root").join("loops"), PathBuf::from(absolute)];
        assert_eq!(config.backgrounds.folders, folders);
        assert_eq!(config.ndi.name, "TEST");
    }

    #[test]
    fn a_mistake_is_refused_with_its_reason() {
        for (text, reason) in [
            ("fsp = 50", "fsp"),
            ("fps = 0", "fps = 0"),
            ("fps = 241", "fps = 241 is not between 1 and 240"),
            ("width = 15", "width = 15 is not between 16 and 8192"),
            ("width = 8193", "width = 8193"),
            ("height = 15", "height = 15"),
            ("height = 8193", "height = 8193"),
            ("[ndi]\nnme = \"X\"", "nme"),
            ("[backgrounds]\nfolder = \"X\"", "folder"),
            (
                "[backgrounds]\nname = \"TXT\"",
                "backgrounds.name: the stream of the texts",
            ),
            ("[spout]\ntext = \"X\"", "text"),
            ("[spout]\ntexts = \" \"", "spout.texts: the source has no"),
            (
                "[spout]\nbackground = \"Pozadie č. 1\"",
                "spout.background: Spout cannot carry the name \"Pozadie č. 1\"",
            ),
            (
                "[spout]\ntexts = \"wall-songs BG\"",
                "spout.background: the texts have this name",
            ),
            ("[midi]\nprt = \"X\"", "prt"),
            ("[midi]\nport = \" \"", "midi.port: the port has no name"),
            ("[midi]\nfrom = \"foh\"", "\"foh\" is not"),
            ("[midi]\nfrom = \"foh:x\"", "\"foh:x\" is not"),
            ("[midi]\nfrom = \":37000\"", "\":37000\" is not"),
            ("[midi]\nfrom = \"foh:99999\"", "\"foh:99999\" is not"),
            (
                "[midi]\nfrom = \"http://foh:37000\"",
                "\"http://foh:37000\" is not",
            ),
            ("[sound]\ndevice = \"wall\"", "interface"),
            ("[machine]\nname = \"x\"", "addresses"),
            (
                "[machine]\nname = \" \"\naddresses = []",
                "machine.name: the name",
            ),
            ("[tls]", "missing field `name`"),
            ("[tls]\nname = \"a.sk\"\nmail = \"x\"", "mail"),
            (
                "port = 443\n[tls]\nname = \"a.sk\"",
                "tls.port: the page over plain HTTP has this port",
            ),
            ("[wall]\ntext = \"X\"", "text"),
            (
                "[wall]\ntexts = \" \"",
                "wall.texts: the source has no name",
            ),
            (
                "[wall]\nbackground = \"Arena - TXT\"",
                "wall.background: another source has the name \"Arena - TXT\"",
            ),
            (
                "[wall]\nresolume_texts = \"TXT\"",
                "wall.resolume_texts: another source",
            ),
            (
                "[wall]\nstart = [\" \", \"x\"]",
                "wall.start: the program has no name",
            ),
            (
                "[wall]\nresolume_background = \"BG\"",
                "wall.resolume_background: another source",
            ),
            ("[ai]\nkey = \"X\"", "key"),
            (
                "[ai]\naddress = \"http://ai.example.org\"",
                "ai.address: \"http://ai.example.org\" does not",
            ),
            (
                "[ai]\naddress = \"http://127.0.0.1.example.org\"",
                "ai.address: \"http://127.0.0.1.example.org\" does not",
            ),
            ("[ai]\nmodel = \" \"", "ai.model: the model has no name"),
            ("[ableset]\nadress = \"X\"", "adress"),
            (
                "[ableset]\nurl = \"ableset\"",
                "ableset.url: \"ableset\" does not",
            ),
            ("[presenter]\nlibary = \"X\"", "libary"),
            (
                "[presenter]\nurl = \"https://x\"",
                "presenter.url: \"https://x\" does not",
            ),
            (
                "[lights]\nurl = \"127.0.0.1:1\"",
                "lights.url: \"127.0.0.1:1\" does not",
            ),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
        assert!(parse("fps = 240\nwidth = 16\nheight = 8192").is_ok());
        assert!(parse("fps = 1\nwidth = 8192\nheight = 16").is_ok());
        for address in ["songs", "127.0.0.1", "169.254.1.2", "0.0.0.0", "fd00::7"] {
            let text = format!("[machine]\nname = \"x\"\naddresses = [\"10.0.0.7\", {address:?}]");
            let error = parse(&text).unwrap_err();
            let expected = format!("machine.addresses: {address:?} is no");
            assert!(error.starts_with(&expected), "{error}");
        }
    }

    #[test]
    fn the_rig_is_named_there() {
        let text =
            "[midi]\nfrom = \"foh:37000\"\n[machine]\nname = \"songs\"\naddresses = [\"10.0.0.7\"]";
        let config = parse(text).unwrap();
        assert_eq!(config.midi.port, "Ableton-FOH");
        assert!(config.midi.listen);
        let (name, port) = ("foh".into(), 37000);
        let sender = Sender { name, port };
        assert_eq!(String::from(sender.clone()), "foh:37000");
        assert_eq!(config.midi.from, Some(sender));
        let machine = config.machine.unwrap();
        assert_eq!(
            (machine.name.as_str(), machine.addresses.len()),
            ("songs", 1)
        );
    }

    #[test]
    fn the_page_has_a_public_name_only_when_it_is_written_there() {
        assert_eq!(parse("").unwrap().tls, None);
        let read = |name: &str| {
            let config = parse(&format!("[tls]\nname = {name:?}"))?;
            Ok::<_, String>(config.tls.unwrap())
        };
        let (label, part) = ("a".repeat(63), "b".repeat(49));
        let longest = format!("{label}.{label}.{label}.{part}.example.org");
        assert_eq!(longest.len(), 253);
        for name in ["songs.example.org", "a-1.xn--p1ai", "0.a1", &longest] {
            let tls = read(name).unwrap();
            assert_eq!((tls.name.as_str(), tls.port), (name, 443));
        }
        for name in [
            "",
            "songs",
            "songs.",
            ".example.org",
            "a..org",
            "10.0.0.7",
            "-a.org",
            "a-.org",
            "a_b.org",
            "https://a.org",
            "a.org:443",
            "*.a.org",
            &format!("{label}a.org"),
            &format!("b{longest}"),
        ] {
            let error = read(name).unwrap_err();
            let expected = format!("tls.name: {name:?} is no name of the internet");
            assert!(error.starts_with(&expected), "{error}");
        }
        let other = parse("[tls]\nname = \"a.sk\"\nport = 8443").unwrap();
        assert_eq!(other.tls.unwrap().port, 8443);
    }

    #[test]
    fn the_wall_takes_both_streams_only_when_there_are_both() {
        let ours = |text: &str| {
            let config: Config = toml::from_str(text).unwrap();
            config.names().map(|names| names.ours)
        };
        assert_eq!(ours(""), None);
        assert_eq!(ours("[wall]").unwrap(), ["TXT", "Arena - Resolume BG"]);
        let both = "[wall]\n[ndi]\nname = \"A\"\n[backgrounds]\nname = \"B\"\nfolders = [\"x\"]";
        assert_eq!(ours(both).unwrap(), ["A", "B"]);
    }

    #[test]
    fn what_opens_resolume_stands_beside_its_names() {
        let start = |text: &str| parse(text).unwrap().start_of_resolume();
        let nobody: [&str; 0] = [];
        assert_eq!(start(""), nobody);
        assert_eq!(start("[wall]"), nobody);
        let start = start("[wall]\nstart = [\"explorer.exe\", 'C:\\Resolume songs.lnk']");
        assert_eq!(start, ["explorer.exe", "C:\\Resolume songs.lnk"]);
    }

    #[test]
    fn a_missing_file_is_the_default_and_a_broken_one_names_itself() {
        let root = std::env::temp_dir().join(format!("ws-config-{}", std::process::id()));
        assert_eq!(Config::load(&root), Ok(Config::default()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(Config::FILE), "port = \"x\"").unwrap();
        let error = Config::load(&root).unwrap_err();
        assert!(error.contains("config.toml"), "{error}");
        // Something is there, but it cannot be read.
        std::fs::remove_file(root.join(Config::FILE)).unwrap();
        std::fs::create_dir(root.join(Config::FILE)).unwrap();
        let error = Config::load(&root).unwrap_err();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(error.contains("config.toml"), "{error}");
    }
}
