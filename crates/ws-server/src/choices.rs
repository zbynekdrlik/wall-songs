//! Which type of animation the operator chose for the texts of Presenter. What is said last
//! counts: a type for all songs also ends the choices made for single ones.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tracing::warn;

/// One choice of the operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choose {
    /// The song as [`crate::texts::key_of`] names it; `None` is all songs.
    pub song: Option<String>,
    /// The type by its name; `None` is what the song file or the theme says.
    pub name: Option<String>,
}

/// All of them. This is also the file `live.toml` in the root folder, which only the service
/// writes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choices {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    all: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    songs: BTreeMap<String, String>,
}

const FILE: &str = "live.toml";

/// Keeps the choices for the next start.
pub struct Keeper {
    file: PathBuf,
    choices: Choices,
}

impl Keeper {
    pub fn new(root: &Path, choices: Choices) -> Keeper {
        let file = root.join(FILE);
        Keeper { file, choices }
    }

    pub fn keep(&mut self, choose: &Choose) -> Result<(), String> {
        self.choices.set(choose);
        self.choices.write(&self.file)
    }
}

impl Choices {
    pub fn set(&mut self, choose: &Choose) {
        let name = choose.name.clone();
        match (&choose.song, name) {
            (None, name) => {
                self.all = name;
                self.songs.clear();
            }
            (Some(song), Some(name)) => {
                self.songs.insert(song.clone(), name);
            }
            (Some(song), None) => {
                self.songs.remove(song);
            }
        }
    }

    /// The type chosen for this song, and whether it is for this one alone.
    pub fn of(&self, song: &str) -> Option<(&str, bool)> {
        let own = self.songs.get(song).map(|name| (name.as_str(), true));
        own.or_else(|| Some((self.all.as_deref()?, false)))
    }

    /// The type chosen for all songs.
    pub fn all(&self) -> Option<&str> {
        self.all.as_deref()
    }

    /// As the operator left them. A preview uses them too, but only the service changes them.
    pub fn left(root: &Path) -> Choices {
        Choices::read(root).unwrap_or_else(|e| {
            warn!(error = e, "nobody knows which types were chosen");
            Choices::default()
        })
    }

    /// Those of the last run. A missing file is no choice.
    pub fn read(root: &Path) -> Result<Choices, String> {
        let file = &root.join(FILE);
        let told = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let text = crate::files::read_text(file).map_err(|e| told(&e))?;
        toml::from_str(&text.unwrap_or_default()).map_err(|e| told(&e))
    }

    fn write(&self, file: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        let text = format!("# Written by wall-songs: what was chosen on the page /live.\n{text}");
        ws_wire::file::replace(file, &text).map_err(|e| format!("{}: {e}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choose(song: Option<&str>, name: Option<&str>) -> Choose {
        Choose {
            song: song.map(String::from),
            name: name.map(String::from),
        }
    }

    #[test]
    fn what_is_said_last_counts() {
        let mut choices = Choices::default();
        assert_eq!(choices.of("163"), None);
        choices.set(&choose(None, Some("Silno")));
        choices.set(&choose(Some("163"), Some("Hravo")));
        assert_eq!(choices.of("163"), Some(("Hravo", true)));
        assert_eq!(choices.of("54"), Some(("Silno", false)));
        choices.set(&choose(Some("163"), None));
        assert_eq!(choices.of("163"), Some(("Silno", false)));
        choices.set(&choose(Some("163"), Some("Hravo")));
        choices.set(&choose(None, Some("Zdola")));
        assert_eq!(choices.of("163"), Some(("Zdola", false)));
        choices.set(&choose(None, None));
        assert_eq!(choices, Choices::default());
        assert_eq!(choices.all(), None);
        choices.set(&choose(None, Some("Silno")));
        assert_eq!(choices.all(), Some("Silno"));
    }

    #[test]
    fn it_is_the_same_after_a_restart() {
        let root = std::env::temp_dir().join(format!("ws-choices-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(Choices::read(&root), Ok(Choices::default()));
        let mut keeper = Keeper::new(&root, Choices::default());
        for (song, name) in [
            (None, Some("Slovo po slove")),
            (Some("163"), Some("Silno")),
            (Some("a-b"), Some("Zľahka")),
            (Some("163"), None),
        ] {
            keeper.keep(&choose(song, name)).unwrap();
            let read = Choices::read(&root).unwrap();
            assert_eq!(read, keeper.choices);
            // The next run goes on from there.
            keeper = Keeper::new(&root, read);
        }
        assert_eq!(keeper.choices.of("163"), Some(("Slovo po slove", false)));
        assert_eq!(keeper.choices.of("a-b"), Some(("Zľahka", true)));

        std::fs::write(root.join(FILE), "typ = 1").unwrap();
        let error = Choices::read(&root).unwrap_err();
        assert!(
            error.contains("live.toml") && error.contains("typ"),
            "{error}"
        );
        std::fs::remove_dir_all(&root).unwrap();
        let error = keeper.keep(&choose(None, None)).unwrap_err();
        assert!(error.contains("live.toml"), "{error}");
    }
}
