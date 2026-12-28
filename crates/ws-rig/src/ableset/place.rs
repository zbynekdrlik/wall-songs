//! Where in a song AbleSet is while it plays.

use super::numbered;
use serde::Deserialize;

/// So many beats off, what was told last is not right any more. A phrase starts within a beat of
/// the passage it belongs to, so less than that needs no news.
const OFF: f64 = 0.25;

/// A moment of a song that is being played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// The number the song has everywhere.
    pub song: u16,
    /// Beats since its start in AbleSet, where a count-in belongs to it.
    pub beat: f64,
    /// Beats a minute.
    pub bpm: f64,
}

impl Place {
    /// Where it is after so many seconds when nobody stops it or jumps.
    pub fn after(self, seconds: f64) -> Place {
        Place {
            beat: self.beat + seconds * self.bpm / 60.0,
            ..self
        }
    }

    fn is_near(&self, other: &Place) -> bool {
        self.song == other.song && self.bpm == other.bpm && (self.beat - other.beat).abs() <= OFF
    }
}

/// Whether `now` says more than what was told so many seconds ago.
pub(super) fn is_news(told: Option<(Place, f64)>, now: Option<Place>) -> bool {
    match (told, now) {
        (None, None) => false,
        (Some((told, seconds)), Some(now)) => !told.after(seconds).is_near(&now),
        _ => true,
    }
}

/// `GET /api/global/status`. All songs stand one after another on one line of beats.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Transport {
    song_time: f64,
    tempo: f64,
    is_playing: bool,
}

/// Where the songs begin on that line, in the order of the line. What is not a song has no number.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Starts(Vec<(f64, Option<u16>)>);

impl Starts {
    /// Of the entries of the setlist: their names and times. Its order is another one.
    pub fn new<'a>(entries: impl Iterator<Item = (&'a str, f64)>) -> Starts {
        let numbers = entries.map(|(name, time)| (time, numbered(name).map(|(number, _)| number)));
        let mut starts: Vec<_> = numbers.collect();
        starts.sort_by(|a, b| a.0.total_cmp(&b.0));
        Starts(starts)
    }

    /// The song that is there on the line, and where it begins.
    pub fn song_at(&self, beat: f64) -> Option<(u16, f64)> {
        let begun = self.0.partition_point(|(start, _)| *start <= beat);
        let (start, number) = self.0[..begun].last()?;
        Some(((*number)?, *start))
    }

    /// `None` when nothing plays, or something that is not a song.
    pub fn place(&self, transport: &Transport) -> Option<Place> {
        let Transport {
            song_time,
            tempo,
            is_playing,
        } = *transport;
        let (song, start) = self.song_at(song_time)?;
        (is_playing && tempo > 0.0).then_some(Place {
            song,
            beat: song_time - start,
            bpm: tempo,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(song: u16, beat: f64) -> Place {
        let bpm = 120.0;
        Place { song, beat, bpm }
    }

    #[test]
    fn the_place_is_in_the_last_song_that_has_begun() {
        // The setlist has the songs in the order of the event, not of the line.
        let entries = [("902 b", 200.5), ("MODE a", 100.0), ("901 a", 40.0)];
        let starts = Starts::new(entries.into_iter());
        let place = |song_time, tempo, is_playing| {
            starts.place(&Transport {
                song_time,
                tempo,
                is_playing,
            })
        };
        assert_eq!(place(40.0, 120.0, true), Some(at(901, 0.0)));
        assert_eq!(place(99.0, 120.0, true), Some(at(901, 59.0)));
        assert_eq!(place(500.0, 120.0, true), Some(at(902, 299.5)));
        assert_eq!(place(39.0, 120.0, true), None, "before all songs");
        assert_eq!(place(150.0, 120.0, true), None, "this is no song");
        assert_eq!(place(50.0, 120.0, false), None, "nothing plays");
        assert_eq!(place(50.0, 0.0, true), None, "a time without a tempo");
    }

    #[test]
    fn only_a_jump_a_stop_or_another_tempo_is_news() {
        // Two beats a second.
        let told = Some((at(901, 10.0), 3.0));
        for beat in [15.8, 16.0, 16.2] {
            assert!(!is_news(told, Some(at(901, beat))), "{beat}");
        }
        for now in [at(901, 15.7), at(901, 16.3), at(902, 16.0)] {
            assert!(is_news(told, Some(now)), "{now:?}");
        }
        let slower = Place {
            bpm: 119.0,
            ..at(901, 16.0)
        };
        assert!(is_news(told, Some(slower)));
        assert!(is_news(told, None));
        assert!(is_news(None, Some(at(901, 0.0))));
        assert!(!is_news(None, None));
    }

    #[test]
    fn it_goes_on_with_its_tempo() {
        assert_eq!(at(901, 10.0).after(0.0), at(901, 10.0));
        assert_eq!(at(901, 10.0).after(1.5), at(901, 13.0));
    }
}
