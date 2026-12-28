//! The words that the band's set had when AbleSet last answered. They are kept on the disk: a
//! start without AbleSet has the same times, and the library sees a change like that of any file.

use std::io::{self, ErrorKind};
use std::path::Path;
use tracing::{info, warn};
use ws_rig::ableset::Words;

/// Its path from the root folder.
pub const FILE: &str = "sung.json";

/// The words in the text of the file. Without the file there are none.
pub fn read(text: io::Result<String>) -> Result<Words, String> {
    match text {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Words::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// Keeps the words when they are others than those in the file. A set without a single word changes
/// nothing: that is also what AbleSet says while it opens one.
pub fn keep(root: &Path, words: &Words) {
    let file = root.join(FILE);
    let known = read(std::fs::read_to_string(&file));
    if words.is_empty() || known.as_ref() == Ok(words) {
        return;
    }
    let songs: Vec<_> = words.iter().map(|(song, its)| (song, its.len())).collect();
    let text = serde_json::to_string(words).map_err(|e| e.to_string());
    let kept = text.and_then(|text| {
        ws_wire::file::replace(&file, &text).map_err(|e| format!("{}: {e}", file.display()))
    });
    match kept {
        Ok(()) => info!(
            ?songs,
            "the sung words of the band's set are other ones now"
        ),
        Err(why) => warn!(why, "the sung words of the band's set cannot be kept"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use ws_rig::ableset::Word;

    #[test]
    fn the_words_stay_until_there_are_others() {
        let folder = Folder::new("sung-kept");
        let file = folder.0.join(FILE);
        let word = |text: &str| Word {
            text: text.into(),
            beat: 1.25,
            to: 2.0,
        };
        let words = |text: &str| Words::from([(163, vec![word(text)])]);
        let read = || super::read(std::fs::read_to_string(&file)).unwrap();
        keep(&folder.0, &Words::new());
        assert!(!file.exists(), "there were none and there are none");
        assert_eq!(read(), Words::new());
        let folder_itself = super::read(std::fs::read_to_string(&folder.0));
        assert!(folder_itself.is_err(), "nobody knows what is in it");
        keep(&folder.0, &words("ľúbim"));
        assert_eq!(read(), words("ľúbim"));

        let written = || std::fs::metadata(&file).unwrap().modified().unwrap();
        let before = written();
        keep(&folder.0, &words("ľúbim"));
        keep(&folder.0, &Words::new());
        assert_eq!((written(), read()), (before, words("ľúbim")));
        keep(&folder.0, &words("iné"));
        assert_eq!(read(), words("iné"));

        // One that nobody can read is written anew.
        folder.write(FILE, "{");
        assert!(super::read(Ok("{".into())).is_err());
        keep(&folder.0, &words("iné"));
        assert_eq!(read(), words("iné"));
    }
}
