//! The band's own track for what moves on the wall, beside the drums. Only one of the two drives.
//!
//! The ears choose, because they hear both. Which song it is, and whether the track had a sound in
//! it before, only the service knows. It says so at the address that the messages of the ears come
//! from: at once when something changes, and again and again.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The service says it this often,
pub const AGAIN: Duration = Duration::from_secs(1);
/// and after so long without it the ears do not know the song any more.
pub const OVER: Duration = Duration::from_secs(5);

/// How the track does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Own {
    /// Whether anybody sends it.
    pub connected: bool,
    /// The motions follow it now, and else the drums.
    pub drives: bool,
    /// The song that is played, once the track has had a sound in it.
    pub sounded: Option<u16>,
}

/// What is played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Playing {
    /// `None` when nobody knows.
    pub song: Option<u16>,
    /// The track had a sound in this song when it was played last.
    pub own: bool,
}

impl Playing {
    pub fn write(&self) -> Vec<u8> {
        // Numbers can always be written.
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// `None` when it is something else.
    pub fn read(bytes: &[u8]) -> Option<Playing> {
        serde_json::from_slice(bytes).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hall::WISH;

    #[test]
    fn what_is_played_is_told_apart_from_the_wish() {
        let song = Playing {
            song: Some(143),
            own: true,
        };
        assert_eq!(song.write(), br#"{"song":143,"own":true}"#);
        for playing in [song, Playing::default()] {
            assert_eq!(Playing::read(&playing.write()), Some(playing));
            assert_ne!(playing.write(), WISH);
        }
        assert_eq!(Playing::read(WISH), None);
        assert_eq!(Playing::read(b""), None);
    }
}
