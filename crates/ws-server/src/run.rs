//! A run without Ableton: its notes and its sound come from files, so the same moment gives the
//! same picture at every try.

use crate::cues::{Cues, Want};
use crate::hearing::Sounds;
use crate::library::Prepared;
use crate::recording::Recording;
use crate::show;
use std::path::Path;
use std::time::{Duration, Instant};
use ws_engine::{SHUTTER, Scene};
use ws_midi::Heard;
use ws_sound::Recorded;

/// The run at one of its moments.
pub struct Run {
    start: Instant,
    /// The moment, in seconds from the start and by the clock of the notes.
    seconds: f64,
    now: Instant,
    cues: Cues,
    sound: Option<Recorded>,
}

impl Run {
    /// Both files begin at the start of the run. Without notes the song plays by itself.
    pub fn read(notes: Option<&Path>, sound: Option<&Path>) -> Result<Run, String> {
        let start = Instant::now();
        let mut cues = Cues::default();
        if let Some(file) = notes {
            for (time, note) in Recording::read(file)?.0 {
                let at = start + time;
                cues.push(Heard { at, note });
            }
        }
        Ok(Run {
            start,
            seconds: 0.0,
            now: start,
            cues,
            sound: sound.map(Recorded::read).transpose()?,
        })
    }

    /// Goes on to a moment, never back, and says which song belongs to it.
    pub fn go_to(&mut self, seconds: f64) -> Result<Want, String> {
        let time = Duration::try_from_secs_f64(seconds.max(0.0)).ok();
        let now = time.and_then(|time| self.start.checked_add(time));
        self.now = now.ok_or_else(|| format!("{seconds} seconds cannot be counted"))?;
        self.seconds = seconds;
        self.cues.advance(self.now);
        Ok(self.cues.want())
    }

    /// The sound of the moment; `None` when the run has none.
    pub fn sounds(&self) -> Option<Sounds> {
        let sound = self.sound.as_ref()?;
        Some([self.seconds, self.seconds - SHUTTER].map(|seconds| sound.at(seconds)))
    }

    /// When the sound is over, in seconds from the start.
    pub fn quiet_from(&self) -> Option<f64> {
        self.sound.as_ref().map(Recorded::seconds)
    }

    /// The picture of the moment, with the song that belongs to it.
    pub fn scene(&self, song: &Prepared) -> Scene {
        match self.cues.want() {
            Want::Alone => show::alone(song, self.seconds, self.sounds()),
            _ => show::led(song, &self.cues, self.now, self.sounds()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::library::Library;
    use crate::testing::{Folder, tone};
    use ws_model::Sound;

    fn sample() -> std::sync::Arc<Prepared> {
        let mut library = Library::open(Path::new("/nowhere"), &Config::default()).unwrap();
        library.song(Want::Alone).unwrap().unwrap()
    }

    #[test]
    fn the_notes_and_the_sound_are_those_of_the_moment() {
        let folder = Folder::new("run");
        let notes = folder.write("notes.txt", "1 deck 6\n2 main 1\n");
        let sound = folder.write_sound("tone.wav", &tone(2.5, 4.0));
        let mut run = Run::read(Some(&notes), Some(&sound)).unwrap();
        let song = sample();
        assert!((run.quiet_from().unwrap() - 4.0).abs() < 0.01);

        assert_eq!(run.go_to(0.5), Ok(Want::Alone));
        let silent = Some([Sound::SILENCE; 2]);
        assert_eq!(run.scene(&song), show::alone(&song, 0.5, silent));
        assert_eq!(run.go_to(1.5), Ok(Want::Deck(6)));
        assert_eq!(run.scene(&song), Scene::default());
        // The phrase began at 2 s, and the tone is on.
        assert_eq!(run.go_to(3.25), Ok(Want::Deck(6)));
        assert!(run.sounds().unwrap()[0].low > 0.9);
        let expected = |sound| show::alone(&song, 1.25, sound);
        let first = |scene: Scene| scene.glyphs[0];
        assert_eq!(first(run.scene(&song)), first(expected(run.sounds())));
        assert_ne!(first(run.scene(&song)), first(expected(silent)));
        // The tone ends at 4 s: a picture later its end is seen in the blur.
        assert_eq!(run.go_to(4.0 + SHUTTER / 2.0), Ok(Want::Deck(6)));
        let [now, before] = run.sounds().unwrap();
        assert!(now.low < before.low, "{now:?} {before:?}");
    }

    #[test]
    fn without_files_the_song_plays_by_itself_with_the_made_up_drum() {
        let mut run = Run::read(None, None).unwrap();
        let song = sample();
        assert_eq!(run.go_to(1.25), Ok(Want::Alone));
        assert_eq!((run.sounds(), run.quiet_from()), (None, None));
        assert_eq!(run.scene(&song), show::alone(&song, 1.25, None));
        assert_eq!(run.go_to(-1.0), Ok(Want::Alone));
        for seconds in [f64::INFINITY, 1e30, 1e19] {
            let error = run.go_to(seconds).unwrap_err();
            assert!(error.contains("cannot be counted"), "{error}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let folder = Folder::new("run-files");
        let broken = folder.write("broken.txt", "soon deck 6");
        let error = |notes, sound| Run::read(notes, sound).err().unwrap();
        for file in [error(Some(&broken), None), error(None, Some(&broken))] {
            assert!(file.contains("broken.txt: "), "{file}");
        }
    }
}
