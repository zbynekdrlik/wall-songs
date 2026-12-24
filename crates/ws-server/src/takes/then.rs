//! What the phrases of a song were at an earlier time: whoever saves a song keeps the version
//! before beside it.

use crate::bench::{parse, versions};
use crate::words;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::SystemTime;
use tracing::warn;
use ws_model::{Song, Track};
use ws_wire::file::stamp;

pub struct Then {
    path: PathBuf,
    /// The older versions, the oldest first. The name ends with the moment at which the version
    /// was replaced.
    older: Vec<PathBuf>,
    /// Those that were read; `None` when one cannot be.
    read: BTreeMap<PathBuf, Option<Song>>,
}

impl Then {
    /// Of a song file.
    pub fn new(path: PathBuf) -> Then {
        let mut older = versions(&path).unwrap_or_else(|e| {
            warn!(file = %path.display(), error = %e, "the older versions cannot be found");
            Vec::new()
        });
        older.sort_unstable();
        let read = BTreeMap::new();
        Then { path, older, read }
    }

    /// The words that a phrase had then; none when it was not there.
    pub fn words(&mut self, track: Track, number: u16, at: SystemTime) -> Vec<String> {
        let mut end = self.path.as_os_str().to_owned();
        end.push(format!(".{}", stamp(at.into())));
        let later = self
            .older
            .iter()
            .find(|version| *version.as_os_str() > *end);
        let path = later.unwrap_or(&self.path);
        let song = self.read.entry(path.clone()).or_insert_with(|| {
            let text = std::fs::read_to_string(path).map_err(|e| e.to_string());
            let song = text.and_then(|text| parse(&text));
            let song = song.map_err(|why| warn!(file = %path.display(), why, "what a song was"));
            song.ok()
        });
        let mut phrases = song.iter().flat_map(|song| song.track(track));
        let phrase = phrases.find(|phrase| phrase.number == number);
        phrase.map_or_else(Vec::new, |phrase| words::of(&phrase.text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn a_phrase_has_the_words_of_the_version_of_that_time() {
        let folder = Folder::new("then");
        let song = |text: &str| {
            format!("number = 9\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\ntext = \"{text}\"")
        };
        let path = folder.write("009.toml", &song("Haj"));
        let day = |day| format!("009.toml.2026-12-{day}T18-00-00.000000Z");
        folder.write(&day(20), &song("Radujme sa!"));
        folder.write(&day(22), "number = ");
        folder.write(&day(21), &song("Narodil sa"));
        folder.write("010.toml.2026-12-30T18-00-00.000000Z", &song("Iná"));
        let mut then = Then::new(path);
        let mut words = |time: &str, number| {
            let at = ws_wire::file::stamped(&format!("2026-12-{time}Z")).unwrap();
            then.words(Track::Main, number, at.into()).join(" ")
        };
        assert_eq!(words("01T00-00-00.000000", 1), "radujme sa");
        assert_eq!(words("20T17-59-59.999999", 1), "radujme sa");
        // From the moment it was replaced on.
        assert_eq!(words("20T18-00-00.000000", 1), "narodil sa");
        assert_eq!(words("21T19-00-00.000000", 1), "", "this one was broken");
        assert_eq!(words("22T18-00-00.000000", 1), "haj");
        assert_eq!(
            words("22T18-00-00.000000", 2),
            "",
            "there is no such phrase"
        );
        let mut nowhere = Then::new(folder.0.join("no/009.toml"));
        assert_eq!(nowhere.words(Track::Main, 1, SystemTime::now()), [""; 0]);
    }
}
