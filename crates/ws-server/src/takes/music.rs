//! Whether the hall heard the band. While it is closed there is other music in it, or nothing, and
//! the band plays in Ableton all the same: the drums are recorded straight from there.

use super::tapes::{Side, Tape};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Instant, SystemTime};
use tracing::{info, warn};
use ws_sound::{ALIKE, alike};

/// So many pieces of a song are compared, all over it: some have no drums for a minute.
const PIECES: usize = 12;
/// The length of one, in seconds.
const LONG: f64 = 6.0;

/// What a recording of the hall has, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Music {
    /// The band, or what a person laid there.
    Band,
    /// There are no drums that it could be compared with.
    Unknown,
    Other,
}

/// What was compared already: from which second of a recording to which one, by their bits.
#[derive(Default)]
pub struct Compared(Mutex<HashMap<(SystemTime, [u64; 2]), Music>>);

impl Compared {
    /// The first of these plays in which the hall heard the band, else the best one there is. Each
    /// is in a recording from one second to another, as `part` says.
    pub fn first<T>(
        &self,
        plays: impl IntoIterator<Item = T>,
        part: impl Fn(&T) -> (&Tape, [f64; 2]),
    ) -> Option<(T, Music)> {
        let mut best: Option<(T, Music)> = None;
        for play in plays {
            let (tape, ends) = part(&play);
            let music = self.music(tape, ends);
            if best.as_ref().is_none_or(|(_, known)| music < *known) {
                best = Some((play, music));
            }
            if music == Music::Band {
                break;
            }
        }
        best
    }

    /// It takes a second the first time.
    fn music(&self, tape: &Tape, [from, to]: [f64; 2]) -> Music {
        if tape.is_laid() {
            return Music::Band;
        }
        let ends = [from, to].map(f64::to_bits);
        // Whoever wants the same meanwhile waits for it.
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(music) = known.get(&(tape.from, ends)) {
            return *music;
        }
        let begin = Instant::now();
        let each = (to - from) / PIECES as f64;
        let half = LONG.min(each) / 2.0;
        let pieces = (0..PIECES).map(|place| {
            let middle = from + (place as f64 + 0.5) * each;
            let cuts = |side| tape.cuts(side, middle - half, middle + half);
            [Side::Hall, Side::Drums].map(cuts)
        });
        let pieces: Vec<_> = pieces.filter(|[hall, _]| !hall.is_empty()).collect();
        let goes = match alike(&pieces) {
            Ok(goes) => goes,
            // Whoever wants to hear it is told so.
            Err(why) => {
                warn!(why, "a recording cannot be compared with its drums");
                return Music::Unknown;
            }
        };
        let music = match goes {
            None => Music::Unknown,
            Some(goes) if goes >= ALIKE => Music::Band,
            Some(_) => Music::Other,
        };
        let took_ms = begin.elapsed().as_millis();
        info!(
            from,
            to,
            ?goes,
            ?music,
            took_ms,
            "the hall was compared with the drums"
        );
        known.insert((tape.from, ends), music);
        music
    }
}

#[cfg(test)]
mod tests {
    use super::super::tapes::tapes;
    use super::*;
    use crate::testing::{Folder, drums, other, struck};

    /// Recordings of so many seconds, one a day: when something is hit in the hall, and when the
    /// drums are.
    fn recorded(name: &str, seconds: usize, days: &[(&[f64], &[f64])]) -> (Folder, Vec<Tape>) {
        let folder = Folder::new(&format!("music-{name}"));
        for (day, (hall, drums)) in days.iter().enumerate() {
            for (ending, moments) in [("", hall), (".motions", drums)] {
                let name = format!("r/2026-12-1{day}T18-00-00.000000Z{ending}.wav");
                folder.write(&name, "");
                folder.write_sound(&name, &struck(seconds, moments));
            }
        }
        let mut tapes = tapes(&folder.0.join("r"));
        tapes.reverse();
        (folder, tapes)
    }

    #[test]
    fn the_first_with_the_band_is_taken_and_without_one_the_best() {
        let (ours, foreign) = (drums(), other());
        let days: [(&[f64], &[f64]); 4] = [
            (&foreign, &ours),
            // Nobody plays the drums.
            (&foreign, &[]),
            (&ours, &ours),
            (&foreign, &ours),
        ];
        let (_folder, tapes) = recorded("first", 20, &days);
        let compared = Compared::default();
        let first = |days: &[usize]| {
            let days = days.iter().map(|day| (*day, tapes[*day].clone()));
            let found = compared.first(days, |(_, tape)| (tape, [2.0, 17.0]));
            found.map(|((day, _), music)| (day, music))
        };
        assert_eq!(first(&[]), None);
        assert_eq!(first(&[0]), Some((0, Music::Other)));
        assert_eq!(first(&[0, 1]), Some((1, Music::Unknown)));
        assert_eq!(first(&[1, 0]), Some((1, Music::Unknown)));
        assert_eq!(first(&[0, 1, 2, 3]), Some((2, Music::Band)));
        let known = compared.0.lock().unwrap().len();
        assert_eq!(known, 3, "nobody has to look at what is behind the band");
    }

    #[test]
    fn a_hall_that_is_opened_during_a_recording_has_the_band_from_then_on() {
        let twice = |first: Vec<f64>| {
            let second = drums().into_iter().map(|at| at + 20.0);
            first.into_iter().chain(second).collect::<Vec<_>>()
        };
        let days: [(&[f64], &[f64]); 1] = [(&twice(other()), &twice(drums()))];
        let (folder, tapes) = recorded("opened", 40, &days);
        let compared = Compared::default();
        let music = |compared: &Compared, part| compared.music(&tapes[0], part);
        let (before, after) = ([8.0, 20.0], [20.0, 40.0]);
        assert_eq!(music(&compared, before), Music::Other);
        assert_eq!(music(&compared, after), Music::Band);
        // It is read once.
        let file = |ending: &str| format!("r/2026-12-10T18-00-00.000000Z{ending}.wav");
        folder.write(&file(""), "nothing");
        assert_eq!(music(&compared, after), Music::Band);
        assert_eq!(music(&compared, before), Music::Other);
        // What cannot be read is not other music.
        assert_eq!(music(&Compared::default(), after), Music::Unknown);
        // Without drums beside it, a person laid it there: the voices alone.
        std::fs::remove_file(folder.0.join(file(".motions"))).unwrap();
        assert_eq!(music(&Compared::default(), after), Music::Band);
    }

    #[test]
    fn a_sound_that_the_band_made_for_the_motions_is_not_the_drums() {
        let days: [(&[f64], &[f64]); 1] = [(&drums(), &other())];
        let (folder, tapes) = recorded("made", 20, &days);
        let music = || Compared::default().music(&tapes[0], [2.0, 17.0]);
        assert_eq!(music(), Music::Other, "so it looks without the drums");
        let name = "r/2026-12-10T18-00-00.000000Z.drums.wav";
        folder.write_sound(name, &struck(20, &drums()));
        assert_eq!(music(), Music::Band);
    }

    #[test]
    fn pieces_all_over_the_song_are_compared() {
        // Twelve of six seconds in two minutes: from 2 to 8, from 12 to 18 and so on.
        let in_pieces: Vec<f64> = (0..20).map(|n| 112.2 + f64::from(n) * 0.27).collect();
        let between: Vec<f64> = (0..11).map(|n| 8.2 + f64::from(n) * 10.0).collect();
        let between = [between.clone(), between.iter().map(|at| at + 1.0).collect()].concat();
        let days: [(&[f64], &[f64]); 2] = [(&in_pieces, &in_pieces), (&between, &between)];
        let (_folder, tapes) = recorded("pieces", 120, &days);
        let music = |day: usize| Compared::default().music(&tapes[day], [0.0, 120.0]);
        assert_eq!(music(0), Music::Band, "the drums come at the end");
        assert_eq!(music(1), Music::Unknown, "the rest is not read");
    }
}
