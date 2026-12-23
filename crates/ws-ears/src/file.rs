//! What the ears need to know from `config.toml`. The rest of it belongs to the service, which
//! may be newer and have keys that are not known here.

use serde::Deserialize;
use std::io::ErrorKind;
use std::path::Path;
use ws_wire::Settings;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct File {
    /// The number of the service's page; the messages go to the same number.
    pub port: u16,
    pub sound: Option<Settings>,
}

impl Default for File {
    fn default() -> File {
        File {
            port: ws_api::DEFAULT_PORT,
            sound: None,
        }
    }
}

impl File {
    /// A missing file is an empty one.
    pub fn read(root: &Path) -> Result<File, String> {
        let text = match std::fs::read_to_string(root.join("config.toml")) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("config.toml: {e}")),
        };
        toml::from_str(&text).map_err(|e| format!("config.toml: {}", e.message()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_an_empty_one_and_one_that_cannot_be_read_is_told() {
        let root = std::env::temp_dir().join(format!("ws-ears-file-{}", std::process::id()));
        assert_eq!(File::read(&root), Ok(File::default()));
        std::fs::create_dir_all(root.join("config.toml")).unwrap();
        let folder = File::read(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(folder.unwrap_err().starts_with("config.toml: "));
    }
}
