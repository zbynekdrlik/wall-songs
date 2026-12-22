//! A run without Ableton and Presenter: what arrives and the sound come from files, so the same
//! moment gives the same picture at every try.

use crate::choices::Choices;
use crate::cues::{Cues, Want};
use crate::hearing::Sounds;
use crate::input::Arrived;
use crate::library::{Library, Prepared};
use crate::recording::Recording;
use crate::show;
use crate::texts::Texts;
use std::collections::VecDeque;
use std::path::Path;
use std::time::{Duration, Instant};
use ws_engine::{SHUTTER, Scene};
use ws_sound::Recorded;

/// The run at one of its moments.
pub struct Run {
    start: Instant,
    /// The moment, in seconds from the start and by the clock of the notes.
    seconds: f64,
    now: Instant,
    /// What comes after the moment.
    list: VecDeque<Arrived>,
    cues: Cues,
    /// `true` when the library does not know them yet.
    texts: (Texts, bool),
    want: Want,
    sound: Option<Recorded>,
}

impl Run {
    /// Both files begin at the start of the run. Without notes the song plays by itself. The
    /// texts of the slides are there from the start, moving as `choices` say.
    pub fn read(
        notes: Option<&Path>,
        sound: Option<&Path>,
        choices: Choices,
    ) -> Result<Run, String> {
        let start = Instant::now();
        let recording = notes.map(Recording::read).transpose()?.unwrap_or_default();
        let arrived = |(time, input)| Arrived {
            at: start + time,
            input,
        };
        Ok(Run {
            start,
            seconds: 0.0,
            now: start,
            texts: (Texts::recorded(&recording, choices), true),
            list: recording.list.into_iter().map(arrived).collect(),
            cues: Cues::default(),
            want: Want::Alone,
            sound: sound.map(Recorded::read).transpose()?,
        })
    }

    /// Goes on to a moment, never back. `true` when another song of `library` belongs to it, or
    /// the same one in another way.
    pub fn go_to(&mut self, seconds: f64, library: &mut Library) -> Result<bool, String> {
        let time = Duration::try_from_secs_f64(seconds.max(0.0)).ok();
        let now = time.and_then(|time| self.start.checked_add(time));
        self.now = now.ok_or_else(|| format!("{seconds} seconds cannot be counted"))?;
        self.seconds = seconds;
        let (texts, changed) = &mut self.texts;
        while let Some(arrived) = self.list.pop_front_if(|next| next.at <= self.now) {
            if texts.take(&arrived.input) {
                *changed = true;
            } else {
                self.cues.push(arrived);
            }
        }
        let changed = std::mem::take(changed);
        if changed {
            library.set_texts(texts);
        }
        let index = library.index();
        self.cues.advance(self.now, &index);
        let before = std::mem::replace(&mut self.want, self.cues.want(&index));
        Ok(changed || self.want != before)
    }

    /// The song that belongs to the moment.
    pub fn want(&self) -> &Want {
        &self.want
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
        match &self.want {
            _ if self.cues.black() => Scene::black(),
            Want::Alone => show::alone(song, self.seconds, self.sounds()),
            want => show::led(song, &self.cues, want, self.now, self.sounds()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::testing::{Folder, tone};
    use std::sync::Arc;
    use ws_model::Sound;

    /// The sample, and one song with phrases for the notes.
    const SONG: &str = include_str!("../../../assets/sample/song.toml");

    fn library(folder: &Folder) -> Library {
        folder.write("songs/a.toml", SONG);
        folder.write("decks.toml", "6 = 900");
        Library::open(&folder.0, &Config::default()).unwrap()
    }

    fn sample(library: &mut Library) -> Arc<Prepared> {
        library.song(&Want::Phrases(900)).unwrap().unwrap()
    }

    fn read(notes: Option<&Path>, sound: Option<&Path>) -> Result<Run, String> {
        Run::read(notes, sound, Choices::default())
    }

    #[test]
    fn the_notes_and_the_sound_are_those_of_the_moment() {
        let folder = Folder::new("run");
        let mut library = library(&folder);
        let notes = folder.write("notes.txt", "1 deck 6\n2 main 1\n4 tap black on\n");
        let sound = folder.write_sound("tone.wav", &tone(2.5, 4.0));
        let mut run = read(Some(&notes), Some(&sound)).unwrap();
        let song = sample(&mut library);
        assert!((run.quiet_from().unwrap() - 4.0).abs() < 0.01);

        assert_eq!(run.go_to(0.5, &mut library), Ok(true), "the first one");
        assert_eq!(run.want(), &Want::Alone);
        let silent = Some([Sound::SILENCE; 2]);
        assert_eq!(run.scene(&song), show::alone(&song, 0.5, silent));
        assert_eq!(run.go_to(1.5, &mut library), Ok(true));
        assert_eq!(run.want(), &Want::Phrases(900));
        assert_eq!(run.scene(&song), Scene::default());
        // The phrase began at 2 s, and the tone is on.
        assert_eq!(run.go_to(3.25, &mut library), Ok(false));
        assert_eq!(run.want(), &Want::Phrases(900));
        assert!(run.sounds().unwrap()[0].low > 0.9);
        let expected = |sound| show::alone(&song, 1.25, sound);
        let first = |scene: Scene| scene.glyphs[0];
        assert_eq!(first(run.scene(&song)), first(expected(run.sounds())));
        assert_ne!(first(run.scene(&song)), first(expected(silent)));
        // The tone ends at 4 s: a picture later its end is seen in the blur.
        assert_eq!(run.go_to(4.0 + SHUTTER / 2.0, &mut library), Ok(false));
        let [now, before] = run.sounds().unwrap();
        assert!(now.low < before.low, "{now:?} {before:?}");
        assert_eq!(run.scene(&song), Scene::black());
    }

    #[test]
    fn a_slide_moves_as_its_type_says_at_that_moment() {
        let folder = Folder::new("run-slides");
        let mut library = library(&folder);
        let notes = "0 text 163 Haj\n3 tap type 163 Silno\n4 text oznam Vitajte\n";
        let notes = folder.write("notes.txt", notes);
        let mut run = read(Some(&notes), None).unwrap();
        let mut at = |seconds| {
            let other = run.go_to(seconds, &mut library).unwrap();
            let song = library.song(run.want()).unwrap().unwrap();
            (other, song.title(), run.scene(&song))
        };
        let (other, title, scene) = at(2.0);
        assert_eq!((other, &*title), (true, "163 (záznam)"));
        assert_eq!(scene.glyphs.len(), 3);
        assert!(!at(2.5).0);
        assert!(at(3.0).0, "another type, so the song is made again");
        let (other, title, _) = at(4.0);
        assert_eq!((other, &*title), (true, "oznam (záznam)"));
    }

    #[test]
    fn without_files_the_song_plays_by_itself_with_the_made_up_drum() {
        let folder = Folder::new("run-alone");
        let mut library = library(&folder);
        let mut run = read(None, None).unwrap();
        let song = sample(&mut library);
        let mut go_to = |seconds| {
            let gone = run.go_to(seconds, &mut library);
            gone.map(|_| (run.want().clone(), run.scene(&song)))
        };
        let by_itself = |seconds| Ok((Want::Alone, show::alone(&song, seconds, None)));
        assert_eq!(go_to(1.25), by_itself(1.25));
        assert_eq!(go_to(-1.0), by_itself(-1.0));
        for seconds in [f64::INFINITY, 1e30] {
            let error = go_to(seconds).unwrap_err();
            assert!(error.contains("cannot be counted"), "{error}");
        }
        assert_eq!((run.sounds(), run.quiet_from()), (None, None));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let folder = Folder::new("run-files");
        let broken = folder.write("broken.txt", "soon deck 6");
        let error = |notes, sound| read(notes, sound).err().unwrap();
        for file in [error(Some(&broken), None), error(None, Some(&broken))] {
            assert!(file.contains("broken.txt: "), "{file}");
        }
    }
}
