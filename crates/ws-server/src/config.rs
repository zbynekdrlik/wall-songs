//! `config.toml` in the root directory. Every key is optional.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use ws_api::DEFAULT_PORT;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    pub port: u16,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub ndi: NdiConfig,
    pub midi: MidiConfig,
    pub ableset: AbleSetConfig,
    pub presenter: PresenterConfig,
    /// The song that plays by itself until the first note.
    pub song: Option<PathBuf>,
    /// The style of the event; without it that of the built-in sample.
    pub theme: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NdiConfig {
    /// The name of the NDI source.
    pub name: String,
    /// The library of the NDI runtime when it is not where its installer puts it.
    pub runtime: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MidiConfig {
    /// How the name of the port begins on which Ableton sends its notes.
    pub port: String,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AbleSetConfig {
    /// `http://name`. Without it nobody knows the songs of the nearest event.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PresenterConfig {
    /// Its address, `http://name` or `http://name:port`. Without it Presenter is not followed.
    pub url: Option<String>,
    /// The library with the songs of the band. Only there a number means the song that has this
    /// number everywhere.
    pub library: String,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            port: DEFAULT_PORT,
            width: 1920,
            height: 1080,
            fps: 60,
            ndi: NdiConfig::default(),
            midi: MidiConfig::default(),
            ableset: AbleSetConfig::default(),
            presenter: PresenterConfig::default(),
            song: None,
            theme: None,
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

impl Default for MidiConfig {
    fn default() -> MidiConfig {
        MidiConfig {
            port: "Ableton-FOH".into(),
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
        let path = root.join(Config::FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Config::parse(&text, root).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Relative paths are seen from the root directory.
    fn parse(text: &str, root: &Path) -> Result<Config, String> {
        let mut config: Config = toml::from_str(text).map_err(|e| e.to_string())?;
        if !(1..=240).contains(&config.fps) {
            return Err(format!("fps = {} is not between 1 and 240", config.fps));
        }
        if !(16..=8192).contains(&config.width) || !(16..=8192).contains(&config.height) {
            let Config { width, height, .. } = config;
            return Err(format!("a picture of {width} x {height} cannot be drawn"));
        }
        if config.midi.port.trim().is_empty() {
            // Every name begins with nothing: it would listen to any port.
            return Err("midi: the port has no name".into());
        }
        let addresses = [
            ("ableset", &config.ableset.url),
            ("presenter", &config.presenter.url),
        ];
        for (name, url) in addresses {
            if let Some(url) = url.as_ref().filter(|url| !url.starts_with("http://")) {
                return Err(format!("{name}: {url:?} does not begin with http://"));
            }
        }
        let paths = [&mut config.song, &mut config.theme, &mut config.ndi.runtime];
        for path in paths.into_iter().flatten() {
            *path = root.join(&path);
        }
        Ok(config)
    }
}

/// Where the configuration, the fonts and the logs are unless `--root` says otherwise.
pub fn default_root() -> PathBuf {
    let base = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        base("ProgramData")
            .unwrap_or_else(|| r"C:\ProgramData".into())
            .join("wall-songs")
    } else {
        base("HOME")
            .unwrap_or_default()
            .join(".local/share/wall-songs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        Config::parse(text, Path::new("/root"))
    }

    #[test]
    fn nothing_written_is_the_stream_the_wall_expects() {
        let config = parse("").unwrap();
        assert_eq!((config.width, config.height, config.fps), (1920, 1080, 60));
        assert_eq!((config.port, config.ndi.name.as_str()), (8940, "TXT"));
        assert_eq!(config.midi.port, "Ableton-FOH");
        assert_eq!((config.ableset.url, config.presenter.url), (None, None));
        assert_eq!(config.presenter.library, "NEW LEVEL");
        assert_eq!(
            (config.song, config.theme, config.ndi.runtime),
            (None, None, None)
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
            "song = \"songs/900.toml\"\n[ndi]\nname = \"TEST\"\nruntime = \"{absolute}\""
        ))
        .unwrap();
        assert_eq!(config.song, Some(Path::new("/root").join("songs/900.toml")));
        assert_eq!(config.ndi.runtime, Some(PathBuf::from(absolute)));
        assert_eq!(config.ndi.name, "TEST");
    }

    #[test]
    fn a_mistake_is_refused_with_its_reason() {
        for (text, reason) in [
            ("fsp = 50", "fsp"),
            ("fps = 0", "fps = 0"),
            ("fps = 241", "between 1 and 240"),
            ("width = 15", "15 x 1080"),
            ("height = 8193", "1920 x 8193"),
            ("[ndi]\nnme = \"X\"", "nme"),
            ("[midi]\nprt = \"X\"", "prt"),
            ("[midi]\nport = \" \"", "no name"),
            ("[ableset]\nadress = \"X\"", "adress"),
            (
                "[ableset]\nurl = \"ableset\"",
                "ableset: \"ableset\" does not",
            ),
            ("[presenter]\nlibary = \"X\"", "libary"),
            (
                "[presenter]\nurl = \"https://x\"",
                "presenter: \"https://x\" does not",
            ),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
        assert!(parse("fps = 240\nwidth = 16\nheight = 8192").is_ok());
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

    #[test]
    fn the_usual_root_is_a_directory_of_its_own() {
        let root = default_root();
        assert!(
            root.is_absolute() && root.ends_with("wall-songs"),
            "{root:?}"
        );
    }
}
