//! Files that do not have to be there.

use std::io::{ErrorKind, Result};
use std::path::Path;

/// What is in the file; `None` when there is no such file.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    there(std::fs::read(path))
}

/// The same for a text.
pub fn read_text(path: &Path) -> Result<Option<String>> {
    there(std::fs::read_to_string(path))
}

fn there<T>(read: Result<T>) -> Result<Option<T>> {
    match read {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_missing_file_is_nothing_and_one_that_cannot_be_read_is_an_error() {
        let folder = Folder::new("files");
        let file = folder.write("a.txt", "ľ");
        assert_eq!(read_text(&file).unwrap().as_deref(), Some("ľ"));
        assert_eq!(read(&file).unwrap(), Some("ľ".as_bytes().to_vec()));
        let missing = folder.0.join("b.txt");
        assert_eq!(read_text(&missing).unwrap(), None);
        assert_eq!(read(&missing).unwrap(), None);
        assert!(read_text(&folder.0).is_err(), "a folder is not a text");
        assert!(read(&folder.0).is_err());
    }
}
