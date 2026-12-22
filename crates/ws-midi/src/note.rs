//! A note.

use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    /// Counted from 1, as people and programs show it.
    pub channel: u8,
    pub number: u8,
    /// 0 when the key is released.
    pub velocity: u8,
}

/// A note and the moment it arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heard {
    pub at: Instant,
    pub note: Note,
}

/// Where the notes go. It is called on the thread of the MIDI driver and must return at once.
pub type Sink = Arc<dyn Fn(Heard) + Send + Sync>;

impl Note {
    /// Reads one MIDI message; `None` for everything that is not a note.
    pub fn from_message(message: &[u8]) -> Option<Note> {
        let &[status, number, velocity] = message else {
            return None;
        };
        let velocity = match status >> 4 {
            0x9 => velocity,
            0x8 => 0,
            _ => return None,
        };
        Some(Note {
            channel: (status & 0x0f) + 1,
            number,
            velocity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_notes_are_read_and_channels_count_from_one() {
        let note = |channel, number, velocity| {
            Some(Note {
                channel,
                number,
                velocity,
            })
        };
        assert_eq!(Note::from_message(&[0x90, 0, 1]), note(1, 0, 1));
        assert_eq!(Note::from_message(&[0x9b, 4, 100]), note(12, 4, 100));
        assert_eq!(Note::from_message(&[0x9f, 127, 127]), note(16, 127, 127));
        assert_eq!(Note::from_message(&[0x9b, 4, 0]), note(12, 4, 0));
        assert_eq!(
            Note::from_message(&[0x8b, 4, 64]),
            note(12, 4, 0),
            "how fast the key was released does not matter"
        );
        for other in [
            &[0xbb, 4, 100][..],
            &[0xf8],
            &[0xc0, 1],
            &[0xe0, 0, 64],
            &[],
        ] {
            assert_eq!(Note::from_message(other), None, "{other:x?}");
        }
    }
}
