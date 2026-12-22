//! What the band sounds like at one moment, as numbers a lane can follow.

use serde::Deserialize;

/// The sound right now. The strengths go from 0 (silence) to 1; they are evened out, rise fast
/// and fall slowly.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sound {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    /// The whole sound together.
    pub level: f32,
    /// How loud the last few seconds were: tells a quiet verse from a full chorus.
    pub mood: f32,
    pub kick: Hits,
    pub snare: Hits,
}

/// One hit of a drum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Since the hit, by the clock of the sound.
    pub seconds: f64,
    /// From 0 to 1.
    pub strength: f32,
}

/// The last hits of one drum, the newest first. More than one, so that what a hit started can
/// come to its end while the next one starts already.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hits(pub [Option<Hit>; 4]);

/// Which part of the sound a lane follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Band {
    Low,
    Mid,
    High,
    Level,
    Mood,
}

impl Sound {
    pub const SILENCE: Sound = Sound {
        low: 0.0,
        mid: 0.0,
        high: 0.0,
        level: 0.0,
        mood: 0.0,
        kick: Hits([None; 4]),
        snare: Hits([None; 4]),
    };

    /// The value of one band, always within 0..=1.
    pub fn band(&self, band: Band) -> f32 {
        let value = match band {
            Band::Low => self.low,
            Band::Mid => self.mid,
            Band::High => self.high,
            Band::Level => self.level,
            Band::Mood => self.mood,
        };
        value.clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_band_reads_its_own_value() {
        let sound = Sound {
            low: 0.1,
            mid: 0.2,
            high: 0.3,
            level: 0.4,
            mood: 0.5,
            ..Sound::SILENCE
        };
        assert_eq!(sound.band(Band::Low), 0.1);
        assert_eq!(sound.band(Band::Mid), 0.2);
        assert_eq!(sound.band(Band::High), 0.3);
        assert_eq!(sound.band(Band::Level), 0.4);
        assert_eq!(sound.band(Band::Mood), 0.5);
    }

    #[test]
    fn a_value_out_of_range_is_limited() {
        let sound = Sound {
            low: 1.7,
            mid: -0.5,
            ..Sound::SILENCE
        };
        assert_eq!(sound.band(Band::Low), 1.0);
        assert_eq!(sound.band(Band::Mid), 0.0);
    }
}
