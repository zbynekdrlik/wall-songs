//! The files for the backgrounds: loops and photos in the folders that the configuration names.
//! A song names a file by its name alone, so the folders can be sorted in any way.
//!
//! Each of them is looked at once, so that a person can choose by looking, and a file that cannot
//! be used is known before the event. What was seen stays while wall-songs is off.

use crate::engine::Running;
use crate::gallery::{self, Seen};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tracing::{info, warn};
use ws_api::prepare::{LoopFile, Loops};

/// How often the folders are looked through.
const LOOK: Duration = Duration::from_secs(10);
const ENDS: [&str; 4] = ["mov", "jpg", "jpeg", "png"];
/// The points of the picture that a film or a photo has to fill.
pub const CANVAS: [u32; 2] = [ws_engine::CANVAS[0] as u32, ws_engine::CANVAS[1] as u32];

/// A file as it was found.
#[derive(Debug, PartialEq, Eq)]
struct File {
    path: PathBuf,
    /// As it is written, not in small letters.
    name: String,
    /// Another one when the file is another one.
    version: String,
}

/// What is in the folders.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// By the name in small letters, as Windows sees it.
    files: BTreeMap<String, File>,
    /// The folders that cannot be read.
    pub errors: Vec<String>,
}

impl Known {
    pub fn read(folders: &[PathBuf]) -> Known {
        let mut known = Known::default();
        for folder in folders {
            known.add(folder);
        }
        known
    }

    fn add(&mut self, folder: &Path) {
        let mut inside = Vec::new();
        let files = std::fs::read_dir(folder);
        match files.and_then(|files| files.collect::<Result<Vec<_>, _>>()) {
            Ok(files) => inside = files,
            Err(e) => self.errors.push(format!("{}: {e}", folder.display())),
        }
        // Of two files with one name the first counts, the same one every time.
        inside.sort_unstable_by_key(std::fs::DirEntry::path);
        for entry in inside {
            let path = entry.path();
            // A link may lead back to where it is.
            if path.is_dir() && !path.is_symlink() {
                self.add(&path);
            } else if let (Some(name), Some(end)) = (path.file_name(), path.extension())
                && ENDS.iter().any(|known| end.eq_ignore_ascii_case(known))
            {
                let name = name.to_string_lossy().into_owned();
                let version = version(&entry);
                self.files.entry(name.to_lowercase()).or_insert(File {
                    path,
                    name,
                    version,
                });
            }
        }
    }

    pub fn find(&self, name: &str) -> Option<&Path> {
        let file = self.files.get(&name.to_lowercase())?;
        Some(&file.path)
    }
}

/// Its length and when it was written. One that does not say it is always the same.
fn version(entry: &std::fs::DirEntry) -> String {
    let facts = entry.metadata().ok().map(|facts| {
        let written = facts.modified().ok();
        let written = written.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
        (facts.len(), written.unwrap_or_default().as_nanos())
    });
    let (length, written) = facts.unwrap_or_default();
    format!("{length:x}-{written:x}")
}

#[derive(Default)]
struct Inside {
    /// `None` until the folders were looked through for the first time.
    known: Option<Arc<Known>>,
    /// By the same names, with the version that was looked at.
    seen: BTreeMap<String, (String, Arc<Result<Seen, String>>)>,
}

impl Inside {
    fn seen(&self, key: &str, file: &File) -> Option<&Arc<Result<Seen, String>>> {
        let (version, seen) = self.seen.get(key)?;
        (*version == file.version).then_some(seen)
    }

    /// A file that nobody has looked at yet.
    fn unseen(&self) -> Option<(String, PathBuf, String)> {
        let mut files = self.known.iter().flat_map(|known| &known.files);
        let (key, file) = files.find(|(key, file)| self.seen(key, file).is_none())?;
        Some((key.clone(), file.path.clone(), file.version.clone()))
    }
}

/// What all of them know of the files: those who play them, and those who choose.
#[derive(Clone, Default)]
pub struct Films(Arc<Mutex<Inside>>);

impl Films {
    fn inside(&self) -> MutexGuard<'_, Inside> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `None` until the folders were looked through for the first time.
    pub fn known(&self) -> Option<Arc<Known>> {
        self.inside().known.clone()
    }

    /// Everything that a background can be made of.
    pub fn loops(&self) -> Loops {
        let inside = self.inside();
        let Some(known) = &inside.known else {
            return Loops::default();
        };
        let mut unseen = 0;
        let file = |(key, file): (&String, &File)| {
            let seen = inside.seen(key, file);
            unseen += usize::from(seen.is_none());
            let seen = seen.map(|seen| seen.as_ref().as_ref());
            LoopFile {
                name: file.name.clone(),
                version: seen.map(|_| file.version.clone()),
                pace: gallery::pace(&file.name),
                shade: seen.and_then(|seen| Some(seen.ok()?.shade)),
                trouble: seen.and_then(|seen| Some(seen.err()?.clone())),
            }
        };
        Loops {
            files: known.files.iter().map(file).collect(),
            unseen,
            errors: known.errors.clone(),
        }
    }

    /// What was seen of a file, or why it cannot be used. `None` when there is no such file, or
    /// nobody has looked at it yet.
    pub fn seen(&self, name: &str) -> Option<Arc<Result<Seen, String>>> {
        let inside = self.inside();
        let key = name.to_lowercase();
        let file = inside.known.as_ref()?.files.get(&key)?;
        inside.seen(&key, file).cloned()
    }

    fn find(&self, folders: &[PathBuf]) {
        let now = Known::read(folders);
        let mut inside = self.inside();
        if inside.known.as_deref() == Some(&now) {
            return;
        }
        info!(files = now.files.len(), "the folders of the backgrounds");
        for error in &now.errors {
            warn!(error, "a folder of the backgrounds cannot be read");
        }
        inside.seen.retain(|key, _| now.files.contains_key(key));
        inside.known = Some(Arc::new(now));
    }

    /// Looks at a file that nobody has looked at yet. `false` when there is none.
    fn look(&self) -> bool {
        let Some((key, path, version)) = self.inside().unseen() else {
            return false;
        };
        let seen = gallery::look(&path);
        if let Err(error) = &seen {
            warn!(error, "a loop cannot be used");
        }
        let seen = (version, Arc::new(seen));
        self.inside().seen.insert(key, seen);
        true
    }
}

impl Films {
    /// Finds the files and looks at every one that nobody has looked at yet, unless it has to stop.
    /// Returns how many there were.
    pub fn look_through(&self, folders: &[PathBuf], stop: &AtomicBool) -> Option<NonZeroU32> {
        self.find(folders);
        let mut count = None;
        loop {
            let before = Instant::now();
            if stop.load(Ordering::Relaxed) || !self.look() {
                return count;
            }
            count = NonZeroU32::MIN.checked_add(count.map_or(0, NonZeroU32::get));
            // The disk is free for the wall half of the time.
            std::thread::park_timeout(before.elapsed());
        }
    }
}

/// Looks through the folders again and again, on a thread of its own: a slow disk must not hold
/// up the pictures.
pub fn start(folders: Vec<PathBuf>, films: Films) -> std::io::Result<Running> {
    let work = move |stop: &AtomicBool| {
        while !stop.load(Ordering::Relaxed) {
            let start = Instant::now();
            if let Some(count) = films.look_through(&folders, stop) {
                let took_ms = start.elapsed().as_millis();
                info!(count, took_ms, "the backgrounds were looked at");
            }
            // Whoever stops it wakes it only once, and that can have ended a pause between two files.
            if !stop.load(Ordering::Relaxed) {
                std::thread::park_timeout(LOOK);
            }
        }
        Ok(())
    };
    Running::start("films", work, |_| {})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, film, soon};
    use ws_api::prepare::{Pace, Shade};

    #[test]
    fn a_file_is_found_by_its_name_wherever_it_is() {
        let folder = Folder::new("films");
        let deep = folder.write("a/b/Neon Dots.MOV", "");
        folder.write("c/neon dots.mov", "");
        let photo = folder.write("photo.jpg", "");
        folder.write("sound.wav", "");
        let known = Known::read(&[folder.0.clone(), folder.0.join("nowhere")]);
        assert_eq!(known.find("neon dots.mov"), Some(&*deep));
        assert_eq!(known.find("Photo.JPG"), Some(&*photo));
        assert_eq!((known.find("sound.wav"), known.files.len()), (None, 2));
        let [error] = &known.errors[..] else {
            panic!("{:?}", known.errors);
        };
        assert!(error.contains("nowhere: "), "{error}");
    }

    #[test]
    fn all_files_are_looked_at_unless_somebody_stops_it() {
        let folder = Folder::new("films-all");
        let films = Films::default();
        let look = |stop| {
            let count = films.look_through(std::slice::from_ref(&folder.0), &AtomicBool::new(stop));
            count.map(NonZeroU32::get)
        };
        assert_eq!(look(false), None);
        for name in ["a.mov", "b.mov", "c.mov"] {
            save(&folder, name, 0xf800);
        }
        assert_eq!((look(true), films.loops().unseen), (None, 3));
        assert_eq!((look(false), films.loops().unseen), (Some(3), 0));
    }

    #[test]
    fn it_ends_at_once_also_while_it_looks_at_the_files() {
        let folder = Folder::new("films-end");
        for name in ["a.mov", "b.mov", "c.mov"] {
            save(&folder, name, 0xf800);
        }
        for _ in 0..5 {
            let films = Films::default();
            let running = start(vec![folder.0.clone()], films.clone()).unwrap();
            soon(|| films.known());
            let asked = Instant::now();
            drop(running);
            let took = asked.elapsed();
            assert!(took < LOOK / 2, "it took {took:?}");
        }
    }

    fn save(folder: &Folder, name: &str, colour: u16) {
        film(&folder.0.join(name), [16, 16], &[colour]);
    }

    #[test]
    fn every_file_is_looked_at_once_and_again_when_it_is_another() {
        let folder = Folder::new("films-seen");
        save(&folder, "Neon - Fast.mov", 0xf800);
        folder.write("broken.mov", "nothing");
        let folders = [folder.0.clone()];
        let films = Films::default();
        assert_eq!(films.loops(), Loops::default());
        assert!(films.known().is_none() && !films.look());
        films.find(&folders);
        let loops = films.loops();
        assert_eq!((loops.files.len(), loops.unseen), (2, 2));
        let fresh = LoopFile {
            name: "Neon - Fast.mov".into(),
            pace: Some(Pace::Fast),
            ..LoopFile::default()
        };
        assert_eq!(loops.files[1], fresh);
        assert!(films.seen("Neon - Fast.mov").is_none());

        assert!(films.look() && films.look() && !films.look());
        let loops = films.loops();
        let [broken, neon] = &loops.files[..] else {
            panic!("{loops:?}");
        };
        assert_eq!((loops.unseen, neon.shade), (0, Some(Shade::Red)));
        assert!(neon.version.is_some() && neon.trouble.is_none());
        let trouble = broken.trouble.as_ref().unwrap();
        assert!(trouble.contains("broken.mov: "), "{trouble}");
        assert_eq!(broken.shade, None);
        let seen = films.seen("neon - fast.MOV").unwrap();
        assert!(
            seen.as_ref()
                .as_ref()
                .is_ok_and(|seen| !seen.jpeg.is_empty())
        );

        // Nothing has changed, then one file is longer and the other one is gone.
        films.find(&folders);
        assert!(!films.look());
        std::fs::remove_file(folder.0.join("broken.mov")).unwrap();
        film(&folder.0.join("Neon - Fast.mov"), [32, 16], &[0x001f]);
        films.find(&folders);
        assert!(films.seen("Neon - Fast.mov").is_none(), "it is another one");
        assert!(films.look() && !films.look());
        let now = films.loops();
        assert_eq!(
            (now.files.len(), now.files[0].shade),
            (1, Some(Shade::Blue))
        );
        assert_ne!(now.files[0].version, neon.version);
        assert_eq!(films.inside().seen.len(), 1);
    }

    #[test]
    fn the_folders_are_looked_through_beside_the_work() {
        let folder = Folder::new("films-beside");
        save(&folder, "one.mov", 0xf800);
        save(&folder, "two.mov", 0xf800);
        let films = Films::default();
        let running = start(vec![folder.0.clone()], films.clone()).unwrap();
        let known = soon(|| films.known());
        assert!(known.find("one.mov").is_some());
        soon(|| (films.loops().unseen == 0).then_some(()));
        drop(running);
        assert!(films.seen("two.mov").is_some(), "what was seen stays");
    }
}
