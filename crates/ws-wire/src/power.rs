//! Whether wall-songs is on: `state.json` in the root folder. The service writes it, and both
//! programs give back everything they hold while it says off.

pub use rig_service::PowerState;
use rig_service::{state_from_json, state_json};
use std::io::ErrorKind;
use std::path::Path;

const FILE: &str = "state.json";

/// Without a file it is on.
pub fn read(root: &Path) -> Result<PowerState, String> {
    match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => state_from_json(&text).map_err(|e| format!("{FILE}: {e}")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(PowerState::On),
        Err(e) => Err(format!("{FILE}: {e}")),
    }
}

pub fn write(root: &Path, state: PowerState) -> Result<(), String> {
    crate::file::replace(&root.join(FILE), &state_json(state)).map_err(|e| format!("{FILE}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_on_until_the_file_says_off() {
        let root = std::env::temp_dir().join(format!("ws-power-{}", std::process::id()));
        assert_eq!(
            read(&root),
            Ok(PowerState::On),
            "there is not even a folder"
        );
        assert!(write(&root, PowerState::Off).unwrap_err().starts_with(FILE));
        std::fs::create_dir_all(&root).unwrap();
        for state in [PowerState::Off, PowerState::On] {
            write(&root, state).unwrap();
            assert_eq!(read(&root), Ok(state));
        }
        let names = std::fs::read_dir(&root).unwrap();
        let names: Vec<_> = names.map(|file| file.unwrap().file_name()).collect();
        assert_eq!(names, [FILE], "nothing else is left there");

        std::fs::write(root.join(FILE), "off").unwrap();
        let nonsense = read(&root).unwrap_err();
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::create_dir(root.join(FILE)).unwrap();
        let unreadable = read(&root).unwrap_err();
        std::fs::remove_dir_all(&root).unwrap();
        for error in [nonsense, unreadable] {
            assert!(error.starts_with("state.json: "), "{error}");
        }
    }
}
