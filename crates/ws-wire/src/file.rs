//! Files that one program writes and others read at any time.

use std::io::{Result, Write};
use std::path::Path;

/// Replaces a file in one step, as far as the disk: whoever reads it sees the old one or the new
/// one, never a half of it, not even after the computer was switched off.
pub fn replace(file: &Path, text: &str) -> Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    let replaced = write(new.as_ref(), text.as_bytes()).and_then(|()| std::fs::rename(&new, file));
    if replaced.is_err() {
        // It may not be there, and the reason to tell is the first one.
        let _ = std::fs::remove_file(&new);
    }
    replaced
}

/// Writes a file as far as the disk.
pub fn write(file: &Path, text: &[u8]) -> Result<()> {
    let mut file = std::fs::File::create(file)?;
    file.write_all(text)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_attempt_leaves_nothing_behind() {
        let root = std::env::temp_dir().join(format!("ws-file-{}", std::process::id()));
        // Something that no file can take the place of.
        let taken = root.join("taken");
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        assert!(replace(&taken, "x").is_err());
        let left = std::fs::read_dir(&root).unwrap();
        assert_eq!(left.count(), 1);
        let file = root.join("file");
        for text in ["one", "two"] {
            replace(&file, text).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
