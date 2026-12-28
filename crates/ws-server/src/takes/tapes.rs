//! The recordings on the disk: which files belong together, and where in them a moment is.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tracing::{debug, warn};
use ws_sound::Cut;
use ws_wire::file::stamped;

/// How the names of the files end: of what the hall hears, of what drives the motions, and of the
/// drums. The last one is there only when the band has another sound for the motions; else they
/// are the second one. The others contain the first ending.
const HALL: &str = ".wav";
const MOTIONS: &str = ".motions.wav";
const DRUMS: &str = ".drums.wav";
/// An hour of samples and an hour of the clock differ by some milliseconds. A file that begins
/// this close to the end of the one before goes on with it.
const TOGETHER: f64 = 1.0;

/// What of a recording is wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Hall,
    Motions,
    Drums,
}

#[derive(Debug, Clone, PartialEq)]
struct File {
    /// The path without the ending.
    path: PathBuf,
    /// Seconds since the start of the recording.
    from: f64,
    to: f64,
}

impl File {
    fn name(&self, ending: &str) -> PathBuf {
        named(&self.path, ending)
    }
}

/// A path with an ending more.
fn named(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// One recording. After an hour it goes on in another file.
#[derive(Debug, Clone, PartialEq)]
pub struct Tape {
    pub from: SystemTime,
    files: Vec<File>,
}

impl Tape {
    /// The end, as far as it is written.
    pub fn to(&self) -> SystemTime {
        let to = self.files.last().map_or(0.0, |file| file.to);
        self.from + Duration::from_secs_f64(to)
    }

    /// wall-songs always writes the drums beside the hall. A file without them is one that a person
    /// laid there, like the voices alone.
    pub fn is_laid(&self) -> bool {
        !self.files.iter().any(|file| file.name(MOTIONS).exists())
    }

    /// The files between two times in seconds since the start. What is missing between two of
    /// them is left out.
    pub fn cuts(&self, side: Side, from: f64, to: f64) -> Vec<Cut> {
        let named = |file: &File| match side {
            Side::Hall => file.name(HALL),
            Side::Motions => file.name(MOTIONS),
            Side::Drums => Some(file.name(DRUMS))
                .filter(|drums| drums.exists())
                .unwrap_or_else(|| file.name(MOTIONS)),
        };
        let cuts = self.files.iter().map(|file| Cut {
            file: named(file),
            from: from.max(file.from) - file.from,
            to: to.min(file.to) - file.from,
        });
        cuts.filter(|cut| cut.from < cut.to).collect()
    }
}

/// The length of all pieces.
pub fn length(cuts: &[Cut]) -> f64 {
    cuts.iter().map(|cut| cut.to - cut.from).sum()
}

/// The recordings in a folder, the newest first.
pub fn tapes(folder: &Path) -> Vec<Tape> {
    let mut files = match names(folder) {
        Ok(files) => files,
        Err(e) => {
            warn!(folder = %folder.display(), error = %e, "the recordings cannot be looked through");
            return Vec::new();
        }
    };
    files.sort_unstable();
    let mut tapes: Vec<Tape> = Vec::new();
    for (at, path) in files {
        let length = |ending: &str| ws_sound::seconds(&named(&path, ending));
        let seconds = match (length(HALL), length(MOTIONS)) {
            (Ok(hall), Ok(motions)) => hall.min(motions),
            // Without the motions it is said once somebody wants to hear them.
            (Ok(hall), Err(_)) => hall,
            // It has only just begun.
            (Err(why), _) => {
                debug!(why, "a recording has no length");
                continue;
            }
        };
        let since = |tape: &Tape| at.duration_since(tape.from).unwrap_or_default();
        let goes_on = |tape: &&mut Tape| {
            let end = tape.files.last().map_or(0.0, |file| file.to);
            (since(tape).as_secs_f64() - end).abs() <= TOGETHER
        };
        if let Some(tape) = tapes.last_mut().filter(goes_on) {
            let from = since(tape).as_secs_f64();
            // The new file knows better where it begins.
            if let Some(last) = tape.files.last_mut() {
                last.to = last.to.min(from);
            }
            let to = from + seconds;
            tape.files.push(File { path, from, to });
        } else {
            let (from, to) = (0.0, seconds);
            let files = vec![File { path, from, to }];
            tapes.push(Tape { from: at, files });
        }
    }
    tapes.reverse();
    tapes
}

/// The recordings by the moment in their names, with their paths without the ending.
fn names(folder: &Path) -> std::io::Result<Vec<(SystemTime, PathBuf)>> {
    let entries = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        // Those of the motions and of the drums are not a moment without this ending.
        let moment = name.to_str().and_then(|name| name.strip_suffix(HALL));
        if let Some((name, at)) = moment.and_then(|name| Some((name, stamped(name)?))) {
            names.push((at.into(), folder.join(name)));
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn at(time: &str) -> SystemTime {
        stamped(&format!("2026-12-22T{time}Z")).unwrap().into()
    }

    /// The names of the files and where they are cut, rounded to milliseconds.
    fn told(cuts: &[Cut]) -> Vec<(String, f64, f64)> {
        let round = |seconds: f64| (seconds * 1000.0).round() / 1000.0;
        let cuts = cuts.iter().map(|Cut { file, from, to }| {
            let name = file.file_name().unwrap().to_str().unwrap();
            let name = name.split_once('T').unwrap().1;
            (name.to_string(), round(*from), round(*to))
        });
        cuts.collect()
    }

    fn cut(name: &str, from: f64, to: f64) -> (String, f64, f64) {
        (name.into(), from, to)
    }

    #[test]
    fn files_without_a_hole_between_them_are_one_recording() {
        let folder = Folder::new("tapes");
        let quiet = |seconds: f64| vec![0.0; (seconds * 48_000.0) as usize];
        // The first ends 50 ms after the second begins, by the clock; the last is on its own.
        let files = [
            ("18-00-00.000000", 3.05),
            ("18-00-03.000000", 2.0),
            ("18-00-05.900000", 1.0),
            ("18-00-07.950000", 1.0),
        ];
        for (name, seconds) in files {
            for ending in [HALL, MOTIONS] {
                let name = format!("r/2026-12-22T{name}Z{ending}");
                folder.write(&name, "");
                folder.write_sound(&name, &quiet(seconds));
            }
        }
        // From the second file on the band had a sound of its own for the motions.
        for name in ["18-00-03.000000", "18-00-05.900000"] {
            folder.write(&format!("r/2026-12-22T{name}Z{DRUMS}"), "");
        }
        // What is no recording, and one that has only just begun.
        folder.write("r/notes.wav", "");
        folder.write("r/2026-12-22T19-00-00.000000Z.txt", "");
        folder.write("r/2026-12-22T19-00-00.000000Z.wav", "");
        let tapes = tapes(&folder.0.join("r"));
        let ends: Vec<_> = tapes.iter().map(|tape| (tape.from, tape.to())).collect();
        let expected = [
            (at("18-00-07.950000"), at("18-00-08.950000")),
            (at("18-00-00.000000"), at("18-00-06.900000")),
        ];
        assert_eq!(ends, expected);

        let whole = tapes[1].cuts(Side::Motions, -1.0, 100.0);
        let expected = [
            cut("18-00-00.000000Z.motions.wav", 0.0, 3.0),
            cut("18-00-03.000000Z.motions.wav", 0.0, 2.0),
            cut("18-00-05.900000Z.motions.wav", 0.0, 1.0),
        ];
        assert_eq!(told(&whole), expected);
        assert!((length(&whole) - 6.0).abs() < 1e-6);
        let drums = tapes[1].cuts(Side::Drums, -1.0, 100.0);
        let expected = [
            cut("18-00-00.000000Z.motions.wav", 0.0, 3.0),
            cut("18-00-03.000000Z.drums.wav", 0.0, 2.0),
            cut("18-00-05.900000Z.drums.wav", 0.0, 1.0),
        ];
        assert_eq!(told(&drums), expected);
        let piece = tapes[1].cuts(Side::Hall, 2.5, 4.0);
        let expected = [
            cut("18-00-00.000000Z.wav", 2.5, 3.0),
            cut("18-00-03.000000Z.wav", 0.0, 1.0),
        ];
        assert_eq!(told(&piece), expected);
        assert_eq!(tapes[1].cuts(Side::Hall, 5.0, 5.9), []);
        assert_eq!(tapes[1].cuts(Side::Hall, 2.0, 2.0), []);
    }

    #[test]
    fn a_recording_is_as_long_as_the_shorter_of_its_files() {
        let folder = Folder::new("tapes-short");
        let name = |ending| format!("r/2026-12-22T18-00-00.000000Z{ending}");
        folder.write(&name(HALL), "");
        folder.write_sound(&name(HALL), &[0.0; 96_000]);
        let length = || {
            let tapes = tapes(&folder.0.join("r"));
            tapes[0].to().duration_since(tapes[0].from).unwrap()
        };
        assert_eq!(length(), Duration::from_secs(2), "the other one is missing");
        folder.write_sound(&name(MOTIONS), &[0.0; 48_000]);
        assert_eq!(length(), Duration::from_secs(1));
        folder.write_sound(&name(HALL), &[0.0; 24_000]);
        assert_eq!(length(), Duration::from_millis(500));
    }

    #[test]
    fn without_a_folder_there_are_none() {
        let folder = Folder::new("tapes-none");
        assert_eq!(tapes(&folder.0.join("recordings")), []);
        let file = folder.write("file", "");
        assert_eq!(tapes(&file), [], "this cannot be read");
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_one_that_is_not_there() {
        let folder = Folder::new("nofolder");
        let file = folder.write("file", "");
        assert_eq!(names(&folder.0.join("recordings")).unwrap(), []);
        assert!(names(&file).is_err());
        assert_eq!(tapes(&file), []);
    }
}
