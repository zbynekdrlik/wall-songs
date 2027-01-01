//! Notices that something stands still which has to go on with every picture. A call to the
//! graphics card, to NDI or to Spout can wait for ever, and then the page still answers while the
//! wall keeps its last picture. So the whole program ends and is started again: nobody can take
//! a thread away from a driver (zbynekdrlik/wall-songs#136). But not for ever: when only the
//! backgrounds stand still after every start, the words must not go away with them all the time.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::error;
use ws_wire::file::replace;

/// How often is looked. The looks are counted and not the time: a computer that stood still as a
/// whole, or slept, is no reason to begin anew.
const LOOK: Duration = Duration::from_millis(250);
/// 4 s. The longest pause between two pictures on the songs PC that ended by itself was 2.5 s.
const STILL: u32 = 16;
/// 30 s until the first picture: files are read and the graphics card is opened before it.
const START: u32 = 120;
/// So often the program may end itself within [`WHILE`]. More would not help.
const ENDS: usize = 3;
const WHILE: u64 = 600;
/// When it did, in seconds since 1970.
const FILE: &str = "ends.json";

/// Everything that is watched. Its copies are the same one.
#[derive(Debug, Clone, Default)]
pub struct Guard(Arc<Mutex<Vec<Watched>>>);

/// Beats with every picture, and is watched until it is dropped.
#[derive(Debug)]
pub struct Heart {
    name: String,
    beats: AtomicU64,
}

#[derive(Debug)]
struct Watched {
    heart: Weak<Heart>,
    /// What it had at the last look, and so many looks ago it was less.
    beats: u64,
    still: u32,
}

impl Heart {
    pub fn beat(&self) {
        self.beats.fetch_add(1, Ordering::Relaxed);
    }
}

impl Guard {
    /// For a thread that draws or sends, from its start on.
    pub fn heart(&self, name: impl Into<String>) -> Arc<Heart> {
        let heart = Arc::new(Heart {
            name: name.into(),
            beats: AtomicU64::new(0),
        });
        let watched = Watched {
            heart: Arc::downgrade(&heart),
            beats: 0,
            still: 0,
        };
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push(watched);
        heart
    }

    /// The names of those that have stood still for too many looks. Behind a drawing that hangs the
    /// sending stands still too: the first one is the cause, they are in the order of their start.
    fn look(&self) -> Option<String> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found = Vec::new();
        all.retain_mut(|watched| {
            let Some(heart) = watched.heart.upgrade() else {
                return false;
            };
            let beats = heart.beats.load(Ordering::Relaxed);
            let is_still = beats == watched.beats;
            watched.still = if is_still { watched.still + 1 } else { 0 };
            watched.beats = beats;
            let patience = if beats == 0 { START } else { STILL };
            if watched.still >= patience {
                found.push(heart.name.clone());
            }
            true
        });
        (!found.is_empty()).then(|| found.join(", "))
    }

    /// The names of those that have begun to beat.
    #[cfg(test)]
    pub fn beating(&self) -> Vec<String> {
        let all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let hearts = all.iter().filter_map(|watched| watched.heart.upgrade());
        let beating = hearts.filter(|heart| heart.beats.load(Ordering::Relaxed) > 0);
        beating.map(|heart| heart.name.clone()).collect()
    }

    /// Returns when something stands still and the program should end, with its name.
    pub fn keep(&self, root: &Path) -> String {
        let (mut ends, mut said) = (Ends::read(root), None);
        loop {
            std::thread::sleep(LOOK);
            let found = self.look();
            if let Some(name) = &found {
                if ends.allow(SystemTime::now()) {
                    return name.clone();
                }
                if said != found {
                    error!("it did not help to begin anew, still standing: {name}");
                }
            }
            said = found;
        }
    }
}

/// The last times at which the program ended itself. They are kept over its starts.
struct Ends {
    file: PathBuf,
    times: Vec<u64>,
}

impl Ends {
    fn read(root: &Path) -> Ends {
        let file = root.join(FILE);
        let text = std::fs::read_to_string(&file).ok();
        let times = text.and_then(|text| serde_json::from_str(&text).ok());
        Ends {
            file,
            times: times.unwrap_or_default(),
        }
    }

    /// Whether it may end now. If so, that is written down.
    fn allow(&mut self, now: SystemTime) -> bool {
        let now = now
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        // The clock of the computer may have been set back.
        self.times.retain(|at| *at <= now && now - at < WHILE);
        if self.times.len() >= ENDS {
            return false;
        }
        self.times.push(now);
        let text = serde_json::to_string(&self.times).map_err(std::io::Error::other);
        if let Err(e) = text.and_then(|text| replace(&self.file, &text)) {
            error!(error = %e, file = %self.file.display(), "nobody will know of this end");
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn looks(guard: &Guard, count: u32) -> Vec<String> {
        (0..count).filter_map(|_| guard.look()).collect()
    }

    #[test]
    fn a_heart_that_stops_is_named_after_four_seconds() {
        assert_eq!(LOOK * STILL, Duration::from_secs(4));
        let guard = Guard::default();
        let (texts, behind) = (guard.heart("texts"), guard.heart("behind"));
        for _ in 0..STILL * 2 {
            texts.beat();
            behind.beat();
            assert_eq!(guard.look(), None);
        }
        for _ in 1..STILL {
            behind.beat();
            assert_eq!(guard.look(), None, "it may still come");
        }
        // One beat is enough for a new beginning.
        texts.beat();
        for _ in 0..STILL {
            behind.beat();
            assert_eq!(guard.look(), None);
        }
        behind.beat();
        assert_eq!(guard.look().as_deref(), Some("texts"));
        assert_eq!(looks(&guard, STILL - 1), ["texts"; STILL as usize - 1]);
        assert_eq!(guard.look().as_deref(), Some("texts, behind"));
    }

    #[test]
    fn what_is_over_is_not_watched() {
        let guard = Guard::default();
        let heart = guard.clone().heart("texts");
        heart.beat();
        assert_eq!(looks(&guard, STILL), [""; 0]);
        drop(heart);
        assert_eq!(looks(&guard, STILL * 2), [""; 0]);
        assert!(guard.0.lock().unwrap().is_empty(), "nothing piles up");
    }

    #[test]
    fn a_start_has_more_time() {
        assert_eq!(LOOK * START, Duration::from_secs(30));
        let guard = Guard::default();
        let _heart = guard.heart("the card");
        assert_eq!(looks(&guard, START - 1), [""; 0]);
        assert_eq!(looks(&guard, 1), ["the card"]);
    }

    #[test]
    fn it_ends_three_times_in_ten_minutes() {
        let root = Folder::new("ends");
        let at = |second: u64| UNIX_EPOCH + Duration::from_secs(1_800_000_000 + second);
        // Every start reads them again.
        let allow = |second| Ends::read(&root.0).allow(at(second));
        assert_eq!([0, 10, 20, 30].map(allow), [true, true, true, false]);
        assert!(!allow(599));
        assert!(allow(600), "the first one is long ago");
        assert!(!allow(609));
        assert!(allow(610));
        // The clock was wrong.
        assert!(allow(0));
        // Nobody can read it.
        root.write(FILE, "{");
        assert!(allow(0));
    }

    #[test]
    fn it_waits_until_one_stands_still() {
        let root = Folder::new("guard");
        let guard = Guard::default();
        let heart = guard.heart("texts");
        heart.beat();
        let begin = std::time::Instant::now();
        assert_eq!(guard.keep(&root.0), "texts");
        assert!(begin.elapsed() >= LOOK * STILL);
        assert_eq!(Ends::read(&root.0).times.len(), 1);
    }
}
