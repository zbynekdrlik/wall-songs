//! What the drawing hears.

use std::sync::{Arc, OnceLock};
use std::time::Instant;
use ws_model::Sound;
use ws_sound::Recorded;

/// Where the sound of a picture comes from.
pub enum Hearing {
    /// From nowhere: a made-up drum takes its place.
    Nothing,
    /// From a file that is played beside the notes, from the moment they start.
    File(Recorded, Arc<OnceLock<Instant>>),
}

impl Hearing {
    /// The sound at `now`. It is there or it is not, nobody waits for it.
    pub fn at(&self, now: Instant) -> Option<Sound> {
        match self {
            Hearing::Nothing => None,
            Hearing::File(sound, start) => {
                let since = start
                    .get()
                    .map(|start| now.saturating_duration_since(*start));
                Some(since.map_or(Sound::SILENCE, |since| sound.at(since.as_secs_f64())))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, tone};
    use std::time::Duration;

    #[test]
    fn a_file_is_heard_from_the_moment_the_notes_begin() {
        let folder = Folder::new("hearing");
        let file = folder.write_sound("tone.wav", &tone(1.0, 2.0));
        let start = Arc::new(OnceLock::new());
        let hearing = Hearing::File(Recorded::read(&file).unwrap(), start.clone());
        let begin = Instant::now() + Duration::from_secs(5);
        let low = |ms| {
            let sound = hearing.at(begin + Duration::from_millis(ms));
            sound.unwrap().low
        };
        assert_eq!(low(1_500), 0.0, "nothing has begun");
        start.set(begin).unwrap();
        assert_eq!(low(900), 0.0);
        assert!(low(1_500) > 0.9, "{}", low(1_500));
        assert_eq!(low(2_500), 0.0, "it is over");
        let before = hearing.at(begin - Duration::from_secs(1));
        assert_eq!(before, Some(Sound::SILENCE));
        assert_eq!(Hearing::Nothing.at(begin), None);
    }
}
