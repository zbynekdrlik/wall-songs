//! The picture of a song on its timeline. It comes in stretches of some seconds, and the sound
//! never waits for it: what would come too late is left out.

use super::film::Sheet;

/// Pictures in a stretch, three seconds of them.
const COUNT: u32 = 75;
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

    /// The next pictures, when an answer takes so many seconds.
    pub fn wants(&self, pieces: &[Piece], takes: f64) -> Option<Wanted> {
        if !self.playing {
            let is_there = pieces.iter().any(|piece| self.second(piece).is_some());
            let (beat, count) = (self.beat, 1);
            return (!is_there).then_some(Wanted { beat, count });
        }
        let known = pieces.iter().filter(|piece| self.needs(piece));
        let ends = known.map(|piece| piece.beat + self.beats(piece.sheet.seconds()));
        let to = ends.fold(self.beat, f64::max);
        if self.seconds(to - self.beat) >= AHEAD || to >= self.end {
            return None;
        }
        let beat = to.max(self.beat + self.beats(takes));
        let count = COUNT;
        (beat < self.end).then_some(Wanted { beat, count })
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
        Some(Wanted { beat, count })
    }

    #[test]
    fn a_line_that_stands_wants_the_picture_of_its_place() {
        let line = At {
            playing: false,
            ..LINE
        };
        assert_eq!(line.wants(&[], 0.5), wanted(10.0, 1));
        assert_eq!(line.wants(&[piece(10.0, 1)], 0.5), None);
        assert_eq!(line.wants(&[piece(10.1, 1)], 0.5), wanted(10.0, 1));
        // One of a stretch is as good.
        assert_eq!(line.wants(&[piece(5.0, 75)], 0.5), None);
        assert_eq!(line.wants(&[piece(4.0, 75)], 0.5), wanted(10.0, 1));
    }

    #[test]
    fn a_line_that_goes_on_has_pictures_ahead() {
        // The first ones are for the time when they come.
        assert_eq!(LINE.wants(&[], 0.5), wanted(11.0, 75));
        // The picture on which it stood is no reason to begin earlier.
        assert_eq!(LINE.wants(&[piece(10.0, 1)], 0.5), wanted(11.0, 75));
        // Three seconds are six beats.
        assert_eq!(LINE.wants(&[piece(11.0, 75)], 0.5), None);
        assert_eq!(LINE.wants(&[piece(10.0, 75)], 0.5), None);
        assert_eq!(LINE.wants(&[piece(9.9, 75)], 0.5), wanted(15.9, 75));
        let both = [piece(9.9, 75), piece(15.9, 75)];
        assert_eq!(LINE.wants(&both, 0.5), None);
        // On a slow line some are left out rather than all of them late.
        assert_eq!(LINE.wants(&[piece(4.5, 75)], 2.0), wanted(14.0, 75));
        // Those of another place do not count.
        for far in [3.9, 16.1, 60.0] {
            assert_eq!(LINE.wants(&[piece(far, 75)], 0.0), wanted(10.0, 75));
        }
    }

    #[test]
    fn nothing_is_wanted_behind_the_end() {
        let line = At { end: 14.0, ..LINE };
        assert_eq!(line.wants(&[piece(9.0, 75)], 0.5), None);
        assert_eq!(line.wants(&[], 1.9), wanted(13.8, 75));
        assert_eq!(line.wants(&[], 2.0), None);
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
