//! The picture of a song on its timeline. It comes in stretches of some seconds, and the sound
//! never waits for it: what would come too late is left out.

use super::film::Sheet;
use ws_api::prepare::RATE;

/// How many pictures a second can be asked for. A picture that jumps is better than one that comes
/// after the sound.
const RATES: [u32; 4] = [RATE, 12, 6, 3];
/// A stretch has so many seconds.
const LONG: u32 = 3;
/// The answer has to be here in so much less than the time that it is for.
const SPARE: f64 = 1.2;
/// So many seconds ahead of the line there are pictures while it goes on.
const AHEAD: f64 = 3.0;
/// The line stands between two pictures, and its beat was a second before.
const NEAR: f64 = 0.001;

/// The line through the song.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    pub beat: f64,
    /// Beats a minute.
    pub bpm: f64,
    /// The last beat of the song.
    pub end: f64,
    pub playing: bool,
}

/// The pictures from a beat on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub beat: f64,
    pub sheet: Sheet,
}

/// What to ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wanted {
    pub beat: f64,
    pub count: u32,
    /// So many of them are for a second.
    pub rate: u32,
}

/// What the computer that draws and the line from it are able to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// Pictures in a second.
    rate: u32,
    /// Those of a stretch.
    count: u32,
    /// So many seconds until they are here.
    takes: f64,
}

impl Default for Pace {
    /// Nobody knows it yet. The first stretch is short, so that it is known soon.
    fn default() -> Pace {
        Pace {
            rate: RATE,
            count: RATE,
            takes: 0.6,
        }
    }
}

impl Pace {
    /// After so many pictures were here in so many seconds.
    pub fn after(count: u32, took: f64) -> Pace {
        let speed = f64::from(count) / took;
        let mut rates = RATES.into_iter();
        let is_in_time = |rate: &u32| f64::from(*rate) * SPARE <= speed;
        let rate = rates.find(is_in_time).unwrap_or(RATES[3]);
        let count = rate * LONG;
        // Else the next pictures would be put farther and farther ahead.
        let takes = (f64::from(count) / speed).min(f64::from(LONG));
        Pace { rate, count, takes }
    }
}

impl At {
    fn beats(&self, seconds: f64) -> f64 {
        seconds * self.bpm / 60.0
    }

    fn seconds(&self, beats: f64) -> f64 {
        beats * 60.0 / self.bpm
    }

    /// The second of a piece at the line, if it has a picture for it.
    pub fn second(&self, piece: &Piece) -> Option<f64> {
        let second = self.seconds(self.beat - piece.beat);
        let whole = -NEAR..piece.sheet.seconds() - NEAR;
        whole.contains(&second).then_some(second.max(0.0))
    }

    /// Whether a piece is still needed: it is at the line or will be soon.
    pub fn needs(&self, piece: &Piece) -> bool {
        let from = self.seconds(piece.beat - self.beat);
        from <= AHEAD + NEAR && from + piece.sheet.seconds() >= NEAR
    }

    /// The next pictures.
    pub fn wants(&self, pieces: &[Piece], pace: Pace) -> Option<Wanted> {
        if !self.playing {
            let is_there = pieces.iter().any(|piece| self.second(piece).is_some());
            let (beat, count, rate) = (self.beat, 1, RATE);
            return (!is_there).then_some(Wanted { beat, count, rate });
        }
        let known = pieces.iter().filter(|piece| self.needs(piece));
        let ends = known.map(|piece| piece.beat + self.beats(piece.sheet.seconds()));
        let to = ends.fold(self.beat, f64::max);
        if self.seconds(to - self.beat) >= AHEAD || to >= self.end {
            return None;
        }
        let Pace { rate, count, takes } = pace;
        let beat = to.max(self.beat + self.beats(takes));
        (beat < self.end).then_some(Wanted { beat, count, rate })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two beats a second.
    const LINE: At = At {
        beat: 10.0,
        bpm: 120.0,
        end: 100.0,
        playing: true,
    };

    fn piece(beat: f64, count: u32) -> Piece {
        let sheet = Sheet {
            count,
            columns: 5,
            width: 960,
            height: 142,
            rate: 25,
        };
        Piece { beat, sheet }
    }

    fn wanted(beat: f64, count: u32) -> Option<Wanted> {
        let rate = 25;
        Some(Wanted { beat, count, rate })
    }

    /// A computer that has three seconds of pictures in so many.
    fn fast(takes: f64) -> Pace {
        Pace {
            rate: 25,
            count: 75,
            takes,
        }
    }

    #[test]
    fn a_slow_computer_is_asked_for_fewer_pictures() {
        let of = |pace: Pace| (pace.rate, pace.count);
        // The first ones are for one second.
        assert_eq!(of(Pace::default()), (25, 25));
        assert_eq!(of(Pace::after(25, 0.5)), (25, 75));
        assert_eq!(Pace::after(25, 0.5).takes, 1.5);
        // Thirty in a second are needed for 25, and so on.
        assert_eq!(of(Pace::after(75, 2.5)), (25, 75));
        assert_eq!(of(Pace::after(75, 2.6)), (12, 36));
        assert_eq!(of(Pace::after(25, 2.0)), (6, 18));
        assert_eq!(of(Pace::after(25, 5.0)), (3, 9));
        // The slowest one goes on with those that it is able to draw.
        let slow = Pace::after(9, 9.0);
        assert_eq!((of(slow), slow.takes), ((3, 9), 3.0));
        // It is asked for more again when it has the time.
        assert_eq!(of(Pace::after(9, 1.0)), (6, 18));
        // What comes of it is asked for.
        let slow = Wanted {
            beat: 13.0,
            count: 18,
            rate: 6,
        };
        let pace = Pace {
            rate: 6,
            count: 18,
            takes: 1.5,
        };
        assert_eq!(LINE.wants(&[], pace), Some(slow));
    }

    #[test]
    fn a_line_that_stands_wants_the_picture_of_its_place() {
        let line = At {
            playing: false,
            ..LINE
        };
        assert_eq!(line.wants(&[], fast(0.5)), wanted(10.0, 1));
        assert_eq!(line.wants(&[piece(10.0, 1)], fast(0.5)), None);
        assert_eq!(line.wants(&[piece(10.1, 1)], fast(0.5)), wanted(10.0, 1));
        // One of a stretch is as good.
        assert_eq!(line.wants(&[piece(5.0, 75)], fast(0.5)), None);
        assert_eq!(line.wants(&[piece(4.0, 75)], fast(0.5)), wanted(10.0, 1));
    }

    #[test]
    fn a_line_that_goes_on_has_pictures_ahead() {
        // The first ones are for the time when they come.
        assert_eq!(LINE.wants(&[], fast(0.5)), wanted(11.0, 75));
        // The picture on which it stood is no reason to begin earlier.
        assert_eq!(LINE.wants(&[piece(10.0, 1)], fast(0.5)), wanted(11.0, 75));
        // Three seconds are six beats.
        assert_eq!(LINE.wants(&[piece(11.0, 75)], fast(0.5)), None);
        assert_eq!(LINE.wants(&[piece(10.0, 75)], fast(0.5)), None);
        assert_eq!(LINE.wants(&[piece(9.9, 75)], fast(0.5)), wanted(15.9, 75));
        let both = [piece(9.9, 75), piece(15.9, 75)];
        assert_eq!(LINE.wants(&both, fast(0.5)), None);
        // On a slow line some are left out rather than all of them late.
        assert_eq!(LINE.wants(&[piece(4.5, 75)], fast(2.0)), wanted(14.0, 75));
        // Those of another place do not count.
        for far in [3.9, 16.1, 60.0] {
            assert_eq!(LINE.wants(&[piece(far, 75)], fast(0.0)), wanted(10.0, 75));
        }
    }

    #[test]
    fn nothing_is_wanted_behind_the_end() {
        let line = At { end: 14.0, ..LINE };
        assert_eq!(line.wants(&[piece(9.0, 75)], fast(0.5)), None);
        assert_eq!(line.wants(&[], fast(1.9)), wanted(13.8, 75));
        assert_eq!(line.wants(&[], fast(2.0)), None);
    }

    #[test]
    fn a_piece_has_the_picture_of_the_line_or_none() {
        assert_eq!(LINE.second(&piece(9.0, 75)), Some(0.5));
        assert_eq!(LINE.second(&piece(4.0, 75)), None);
        assert_eq!(LINE.second(&piece(10.1, 75)), None);
        // What is lost on the way there and back does not matter.
        assert_eq!(LINE.second(&piece(10.000_000_1, 1)), Some(0.0));
        for (beat, needed) in [
            (3.9, false),
            (4.1, true),
            (10.0, true),
            (16.0, true),
            (16.1, false),
        ] {
            assert_eq!(LINE.needs(&piece(beat, 75)), needed, "from {beat}");
        }
    }
}
