//! In which songs the band's own track drives the motions. The ears choose between it and the drums
//! and hear whether it has a sound; which song that is, and how it was the last time, is known
//! here ([`ws_wire::own`]).

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tracing::{info, warn};
use ws_wire::own::{AGAIN, Own, Playing};

/// The songs that had a sound on the track when they were played last, by their numbers.
const FILE: &str = "own.json";
/// A song that was played for so long without one has none any more. Shorter, it was only tried.
const LONG: Duration = Duration::from_secs(60);

/// Which song AbleSet plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct At {
    /// The last one it played, also while it stands still. `None` when nobody knows.
    pub song: Option<u16>,
    pub plays: bool,
}

pub struct Songs {
    file: PathBuf,
    songs: BTreeSet<u16>,
    song: Option<u16>,
    /// How long it has been played without a sound on the track.
    silent: Duration,
    /// When the ears said something the last time.
    last: Instant,
    /// What they were told, and when.
    told: Option<(Instant, Playing)>,
}

impl Songs {
    pub fn read(root: &Path, now: Instant) -> Songs {
        let file = root.join(FILE);
        let songs = kept(&file).unwrap_or_else(|why| {
            // They are found again while the songs are played.
            warn!(file = FILE, why, "it cannot be read");
            BTreeSet::new()
        });
        Songs {
            file,
            songs,
            song: None,
            silent: Duration::ZERO,
            last: now,
            told: None,
        }
    }

    /// Takes what the ears say about the track, and returns what they have to be told now.
    pub fn hear(&mut self, own: Own, at: At, now: Instant) -> Option<Playing> {
        let since = now.saturating_duration_since(self.last);
        self.last = now;
        if at.song != self.song {
            if self.silent >= LONG
                && let Some(song) = self.song
            {
                self.is(song, false);
            }
            (self.song, self.silent) = (at.song, Duration::ZERO);
        }
        if let Some(song) = own.sounded {
            self.is(song, true);
        }
        // A song with a sound can be played again without one, but not in the same go.
        if own.sounded == self.song {
            self.silent = Duration::ZERO;
        } else if own.connected && at.plays {
            self.silent += since;
        }
        let playing = Playing {
            song: self.song,
            own: self.song.is_some_and(|song| self.songs.contains(&song)),
        };
        let is_known = |(at, told): &(Instant, Playing)| {
            *told == playing && now.saturating_duration_since(*at) < AGAIN
        };
        if self.told.as_ref().is_some_and(is_known) {
            return None;
        }
        self.told = Some((now, playing));
        Some(playing)
    }

    /// Whether the song has a sound on the track.
    fn is(&mut self, song: u16, has: bool) {
        let is_new = if has {
            self.songs.insert(song)
        } else {
            self.songs.remove(&song)
        };
        if !is_new {
            return;
        }
        info!(song, has, "the band's own track in a song");
        let text = serde_json::to_string(&self.songs).map_err(|e| e.to_string());
        let kept = text
            .and_then(|text| ws_wire::file::replace(&self.file, &text).map_err(|e| e.to_string()));
        if let Err(why) = kept {
            warn!(file = FILE, why, "it cannot be kept");
        }
    }
}

/// What was written there; nothing before the first song with a sound.
fn kept(file: &Path) -> Result<BTreeSet<u16>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    const CONNECTED: Own = Own {
        connected: true,
        drives: false,
        sounded: None,
    };

    fn plays(song: u16) -> At {
        At {
            song: Some(song),
            plays: true,
        }
    }

    /// The ears speak twice in these milliseconds, at their end the second time.
    struct Try {
        folder: Folder,
        songs: Songs,
        now: Instant,
    }

    impl Try {
        fn new(name: &str) -> Try {
            let folder = Folder::new(&format!("own-{name}"));
            let now = Instant::now();
            let songs = Songs::read(&folder.0, now);
            Try { folder, songs, now }
        }

        fn hear(&mut self, ms: u64, own: Own, at: At) -> Option<Playing> {
            self.now += Duration::from_millis(ms);
            self.songs.hear(own, at, self.now)
        }

        fn file(&self) -> String {
            std::fs::read_to_string(self.folder.0.join(FILE)).unwrap_or_default()
        }

        /// What a new start tells the ears about the song.
        fn own(&self, song: u16) -> bool {
            let mut songs = Songs::read(&self.folder.0, self.now);
            let told = songs.hear(CONNECTED, plays(song), self.now).unwrap();
            assert_eq!(told.song, Some(song));
            told.own
        }
    }

    fn sounded(song: u16) -> Own {
        Own {
            sounded: Some(song),
            ..CONNECTED
        }
    }

    #[test]
    fn the_ears_are_told_at_once_and_again_and_again() {
        let mut both = Try::new("again");
        let nobody = Some(Playing::default());
        assert_eq!(both.hear(0, CONNECTED, At::default()), nobody);
        assert_eq!(both.hear(999, CONNECTED, At::default()), None);
        assert_eq!(both.hear(1, CONNECTED, At::default()), nobody);
        let song = Playing {
            song: Some(143),
            own: false,
        };
        assert_eq!(both.hear(1, CONNECTED, plays(143)), Some(song));
        assert_eq!(both.hear(998, CONNECTED, plays(143)), None);
        let own = Playing { own: true, ..song };
        assert_eq!(both.hear(1, sounded(143), plays(143)), Some(own));
        assert_eq!(both.hear(999, sounded(143), plays(143)), None);
        assert_eq!(both.hear(1, sounded(143), plays(143)), Some(own));
    }

    #[test]
    fn a_song_with_a_sound_is_known_until_it_is_played_without_one() {
        let mut both = Try::new("known");
        both.hear(0, CONNECTED, plays(143));
        assert!(!both.own(143) && both.file().is_empty());
        both.hear(5_000, sounded(143), plays(143));
        assert_eq!(both.file(), "[143]");
        // The ears have not heard of the next song yet.
        both.hear(1, sounded(143), plays(144));
        assert_eq!((both.own(143), both.own(144)), (true, false));
        both.hear(1, sounded(145), plays(145));
        assert_eq!(both.file(), "[143,145]");

        // Nobody plays it to the end, or the track is not sent, or AbleSet stands still.
        let unsent = Own::default();
        let still = At {
            plays: false,
            ..plays(143)
        };
        both.hear(1, CONNECTED, plays(143));
        both.hear(30_000, CONNECTED, plays(143));
        both.hear(90_000, unsent, plays(143));
        both.hear(90_000, CONNECTED, still);
        both.hear(29_998, CONNECTED, plays(143));
        both.hear(1, CONNECTED, plays(144));
        assert!(both.own(143));
        // A minute of it says that the band took the track away.
        both.hear(1, CONNECTED, plays(143));
        both.hear(59_999, CONNECTED, plays(143));
        assert!(both.own(143), "it may still come");
        both.hear(1, CONNECTED, plays(144));
        assert_eq!(both.file(), "[145]");
    }

    #[test]
    fn a_long_silence_after_a_sound_takes_nothing_away() {
        let mut both = Try::new("silence");
        both.hear(0, CONNECTED, plays(143));
        both.hear(59_000, CONNECTED, plays(143));
        for _ in 0..10 {
            both.hear(59_000, sounded(143), plays(143));
        }
        both.hear(1_000, CONNECTED, plays(144));
        assert!(both.own(143));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_written_anew() {
        let mut both = Try::new("broken");
        let file = both.folder.0.join(FILE);
        assert_eq!(kept(&file), Ok(BTreeSet::new()), "nothing is no fault");
        assert!(kept(&both.folder.0).is_err(), "a folder is one");
        both.folder.write(FILE, "{");
        assert!(kept(&file).is_err());
        assert!(!both.own(143));
        both.hear(1, sounded(143), plays(143));
        assert_eq!(both.file(), "[143]");
    }
}
