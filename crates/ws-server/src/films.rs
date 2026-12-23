//! The files for the backgrounds: loops and photos in the folders that the configuration names.
//! A song names a file by its name alone, so the folders can be sorted in any way.

use crate::engine::Running;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tracing::{info, warn};

/// How often the folders are looked through.
const LOOK: Duration = Duration::from_secs(10);
const ENDS: [&str; 4] = ["mov", "jpg", "jpeg", "png"];

/// What is in the folders.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// By the name in small letters, as Windows sees it.
    files: BTreeMap<String, PathBuf>,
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
            Ok(files) => inside.extend(files.iter().map(std::fs::DirEntry::path)),
            Err(e) => self.errors.push(format!("{}: {e}", folder.display())),
        }
        // Of two files with one name the first counts, the same one every time.
        inside.sort_unstable();
        for path in inside {
            // A link may lead back to where it is.
            if path.is_dir() && !path.is_symlink() {
                self.add(&path);
            } else if let (Some(name), Some(end)) = (path.file_name(), path.extension())
                && ENDS.iter().any(|known| end.eq_ignore_ascii_case(known))
            {
                let name = name.to_string_lossy().to_lowercase();
                self.files.entry(name).or_insert(path);
            }
        }
    }

    pub fn find(&self, name: &str) -> Option<&Path> {
        self.files.get(&name.to_lowercase()).map(PathBuf::as_path)
    }
}

/// `None` until the folders were looked through for the first time.
pub type Films = Arc<Mutex<Option<Arc<Known>>>>;

pub fn known(films: &Films) -> Option<Arc<Known>> {
    films.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Looks through the folders again and again, on a thread of its own: a slow disk must not hold
/// up the pictures.
pub fn start(folders: Vec<PathBuf>) -> std::io::Result<(Films, Running)> {
    let films = Films::default();
    let told = films.clone();
    let work = move |stop: &AtomicBool| {
        while !stop.load(Ordering::Relaxed) {
            let now = Known::read(&folders);
            let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
            if told.as_deref() != Some(&now) {
                info!(files = now.files.len(), "the folders of the backgrounds");
                for error in &now.errors {
                    warn!(error, "a folder of the backgrounds cannot be read");
                }
                *told = Some(Arc::new(now));
            }
            drop(told);
            std::thread::park_timeout(LOOK);
        }
        Ok(())
    };
    let running = Running::start("films", work, |_| {})?;
    Ok((films, running))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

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
    fn the_folders_are_looked_through_beside_the_work() {
        let folder = Folder::new("films-beside");
        let photo = folder.write("photo.jpg", "");
        let (films, running) = start(vec![folder.0.clone()]).unwrap();
        let known = crate::testing::soon(|| known(&films));
        assert_eq!(known.find("photo.jpg"), Some(&*photo));
        drop(running);
    }
}
