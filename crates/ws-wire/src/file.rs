//! Files that one program writes and others read at any time.

use serde::de::DeserializeOwned;
use std::fs::File;
use std::io::{ErrorKind, Result, Write};
use std::path::Path;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Replaces a file in one step, as far as the disk: whoever reads it sees the old one or the new
/// one, never a half of it, not even after the computer was switched off.
pub fn replace(file: &Path, text: &str) -> Result<()> {
    replace_by(file, |new| write(new, text.as_bytes()))
}

/// The same for a secret. No other user can read it, not even while it is being written; on
/// Windows the folder says who can.
pub fn replace_private(file: &Path, secret: &[u8]) -> Result<()> {
    replace_by(file, |new| {
        // The rights are given only to a file that is made here, so one that was left behind goes.
        if let Err(e) = std::fs::remove_file(new)
            && e.kind() != ErrorKind::NotFound
        {
            return Err(e);
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        fill(options.open(new)?, secret)
    })
}

fn replace_by(file: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".new");
    let new = Path::new(&new);
    let replaced = write(new).and_then(|()| std::fs::rename(new, file));
    if replaced.is_err() {
        // It may not be there, and the reason to tell is the first one.
        let _ = std::fs::remove_file(new);
    }
    replaced
}

/// Writes a file as far as the disk.
pub fn write(file: &Path, text: &[u8]) -> Result<()> {
    fill(File::create(file)?, text)
}

fn fill(mut file: File, text: &[u8]) -> Result<()> {
    file.write_all(text)?;
    file.sync_all()
}

/// The part of `config.toml` that a program needs; a missing file is an empty one. The rest of it
/// belongs to the service, which may be newer and have keys that are not known here.
pub fn config<T: DeserializeOwned>(root: &Path) -> std::result::Result<T, String> {
    let text = match std::fs::read_to_string(root.join("config.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("config.toml: {e}")),
    };
    toml::from_str(&text).map_err(|e| format!("config.toml: {}", e.message()))
}

/// A time that can stand in the name of a file on every system; a later one is sorted after it.
pub fn stamp(at: OffsetDateTime) -> String {
    let (hour, minute, second, micro) = at.time().as_hms_micro();
    let date = at.date();
    format!("{date}T{hour:02}-{minute:02}-{second:02}.{micro:06}Z")
}

/// The time that [`stamp`] wrote; `None` for anything else.
pub fn stamped(name: &str) -> Option<OffsetDateTime> {
    let (date, time) = name.split_once('T')?;
    let usual = format!("{date}T{}", time.replacen('-', ":", 2));
    let at = OffsetDateTime::parse(&usual, &Rfc3339).ok()?;
    (stamp(at) == name).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_can_be_the_name_of_a_file() {
        let at = OffsetDateTime::from_unix_timestamp_nanos(1_000_000_000_000_042_000).unwrap();
        assert_eq!(stamp(at), "2001-09-09T01-46-40.000042Z");
        assert_eq!(stamped(&stamp(at)), Some(at));
        for other in [
            "",
            "2001-09-09",
            "2001-09-09T01-46-40Z",
            "xTy",
            "2001-09-09T01-46-99.000042Z",
        ] {
            assert_eq!(stamped(other), None, "{other}");
        }
    }

    #[test]
    fn a_missing_configuration_is_an_empty_one_and_a_broken_one_is_told() {
        #[derive(Debug, PartialEq, serde::Deserialize)]
        struct Part {
            port: Option<u16>,
        }
        let root = std::env::temp_dir().join(format!("ws-file-config-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(config(&root), Ok(Part { port: None }));
        let file = root.join("config.toml");
        std::fs::write(&file, "port = 9000\nfps = 50").unwrap();
        assert_eq!(config(&root), Ok(Part { port: Some(9000) }));
        std::fs::write(&file, "port = \"x\"").unwrap();
        let broken = config::<Part>(&root).unwrap_err();
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        let folder = config::<Part>(&root).unwrap_err();
        std::fs::remove_dir_all(&root).unwrap();
        for error in [broken, folder] {
            assert!(error.starts_with("config.toml: "), "{error}");
        }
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

    #[test]
    fn a_secret_is_only_for_its_user_from_the_beginning() {
        let root = std::env::temp_dir().join(format!("ws-secret-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("secret");
        // Left behind by a program that was killed, and everybody can read it.
        std::fs::write(root.join("secret.new"), "left").unwrap();
        for secret in [&b"one"[..], &[0xff, 0]] {
            replace_private(&file, secret).unwrap();
            assert_eq!(std::fs::read(&file).unwrap(), secret);
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let rights = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(rights & 0o777, 0o600);
        }
        std::fs::create_dir_all(root.join("secret.new/inside")).unwrap();
        assert!(replace_private(&file, b"three").is_err());
        assert_eq!(std::fs::read(&file).unwrap(), [0xff, 0]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
