//! Files that one program writes and others read at any time.

use std::io::Write;
use std::path::Path;

/// Replaces a file in one step, as far as the disk: whoever reads it sees the old one or the new
/// one, never a half of it, not even after the computer was switched off.
pub fn replace(file: &Path, text: &str) -> std::io::Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    let mut written = std::fs::File::create(&new)?;
    written.write_all(text.as_bytes())?;
    written.sync_all()?;
    drop(written);
    std::fs::rename(&new, file)
}
