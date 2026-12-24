//! Files that one program writes and others read at any time.

use std::io::{Result, Write};
use std::path::Path;
use time::OffsetDateTime;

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

/// A time that can stand in the name of a file on every system; a later one is sorted after it.
pub fn stamp(at: OffsetDateTime) -> String {
    let (hour, minute, second, micro) = at.time().as_hms_micro();
    let date = at.date();
    format!("{date}T{hour:02}-{minute:02}-{second:02}.{micro:06}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_can_be_the_name_of_a_file() {
        let at = OffsetDateTime::from_unix_timestamp_nanos(1_000_000_000_000_042_000).unwrap();
        assert_eq!(stamp(at), "2001-09-09T01-46-40.000042Z");
    }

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
