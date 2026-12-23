//! Until when the real sound of the songs is recorded: `recording.json` in the root folder. The
//! service writes it, the program that listens looks at it. A recording ends by itself, also when
//! nobody is there to end it.

use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime};

const FILE: &str = "recording.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    /// Seconds since 1970.
    until: u64,
}

/// `None` when nobody has ever asked for one. A moment that is over says that nobody wants it now.
pub fn read(root: &Path) -> Result<Option<SystemTime>, String> {
    let told = |e: String| format!("{FILE}: {e}");
    let text = match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(told(e.to_string())),
    };
    let written: Written = serde_json::from_str(&text).map_err(|e| told(e.to_string()))?;
    let until = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(written.until));
    until
        .map(Some)
        .ok_or_else(|| told("this moment never comes".into()))
}

pub fn write(root: &Path, until: SystemTime) -> Result<(), String> {
    let told = |e: String| format!("{FILE}: {e}");
    let since = until.duration_since(SystemTime::UNIX_EPOCH);
    let until = since.map_err(|e| told(e.to_string()))?.as_secs();
    let text = serde_json::to_string(&Written { until }).map_err(|e| told(e.to_string()))?;
    crate::file::replace(&root.join(FILE), &text).map_err(|e| told(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_wants_it_until_the_file_says_so() {
        let root = std::env::temp_dir().join(format!("ws-recording-{}", std::process::id()));
        assert_eq!(read(&root), Ok(None), "there is not even a folder");
        std::fs::create_dir_all(&root).unwrap();
        let until = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        write(&root, until + Duration::from_millis(900)).unwrap();
        assert_eq!(read(&root), Ok(Some(until)));
        let before = write(&root, SystemTime::UNIX_EPOCH - Duration::from_secs(1));
        let mut wrong = vec![before.unwrap_err()];
        for text in ["{\"until\": -1}", &format!("{{\"until\": {}}}", u64::MAX)] {
            std::fs::write(root.join(FILE), text).unwrap();
            wrong.push(read(&root).unwrap_err());
        }
        // Something that is there and cannot be read is not the same as nothing.
        std::fs::remove_file(root.join(FILE)).unwrap();
        std::fs::create_dir(root.join(FILE)).unwrap();
        wrong.push(read(&root).unwrap_err());
        std::fs::remove_dir_all(&root).unwrap();
        for error in wrong {
            assert!(error.starts_with("recording.json: "), "{error}");
        }
    }
}
