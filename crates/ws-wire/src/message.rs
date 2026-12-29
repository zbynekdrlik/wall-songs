//! One message.

use crate::own::Own;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use ws_model::{Hit, Hits, Sound};

/// Goes up when a reader of the version before would misunderstand a message. A field that it can
/// do without does not need that.
pub const VERSION: u32 = 1;

/// There is a message at least this often, also when nothing is heard.
pub const EVERY: Duration = Duration::from_millis(250);

/// How the listening goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// `config.toml` has no `[sound]`.
    Unset,
    /// The network card is not there or has no address yet, or the device is about to start.
    Waiting,
    /// The network does not let this program in: it is not on the list of the Dante network.
    Refused,
    /// The device does not start; it is tried again.
    Failed(String),
    /// It runs, but its channels get nothing.
    Unconnected,
    Hearing,
}

/// How the recording of the real sound of the songs goes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tape {
    /// Whether anybody sends it.
    pub connected: bool,
    /// Until when somebody wants it, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    /// The name of the file that is written now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Why none is written although somebody wants it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub state: State,
    /// The name of the device in the Dante network.
    pub device: Option<String>,
    /// The sound with its moment by [`crate::clock`]; none while nothing runs.
    pub sound: Option<(i64, Sound)>,
    /// None when there are no channels for it.
    pub tape: Option<Tape>,
    /// The band's own track; none when there are no channels for it.
    pub own: Option<Own>,
}

/// As it is written: short names, 375 of them go by in a second.
#[derive(Serialize, Deserialize)]
struct Written {
    version: u32,
    state: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sound: Option<WrittenSound>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tape: Option<Tape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own: Option<Own>,
}

#[derive(Serialize, Deserialize)]
struct WrittenSound {
    at: i64,
    low: f32,
    mid: f32,
    high: f32,
    level: f32,
    mood: f32,
    /// Seconds since the hit and its strength, the newest first.
    kick: Vec<(f64, f32)>,
    snare: Vec<(f64, f32)>,
}

impl Message {
    pub fn write(&self) -> Vec<u8> {
        let list = |hits: Hits| {
            let hits = hits.0.into_iter().flatten();
            hits.map(|hit| (hit.seconds, hit.strength)).collect()
        };
        let written = Written {
            version: VERSION,
            state: self.state.clone(),
            tape: self.tape.clone(),
            own: self.own,
            device: self.device.clone(),
            sound: self.sound.map(|(at, sound)| WrittenSound {
                at,
                low: sound.low,
                mid: sound.mid,
                high: sound.high,
                level: sound.level,
                mood: sound.mood,
                kick: list(sound.kick),
                snare: list(sound.snare),
            }),
        };
        // Numbers and texts can always be written.
        serde_json::to_vec(&written).unwrap_or_default()
    }

    /// `Err` with the version when the other program speaks another one, and `None` when it is no
    /// message at all.
    pub fn read(bytes: &[u8]) -> Result<Message, Option<u32>> {
        #[derive(Deserialize)]
        struct Head {
            version: u32,
        }
        let head: Head = serde_json::from_slice(bytes).map_err(|_| None)?;
        if head.version != VERSION {
            return Err(Some(head.version));
        }
        let written: Written = serde_json::from_slice(bytes).map_err(|_| None)?;
        let hits = |list: Vec<(f64, f32)>| {
            let mut hits = Hits::default();
            for (place, (seconds, strength)) in hits.0.iter_mut().zip(list) {
                *place = Some(Hit { seconds, strength });
            }
            hits
        };
        Ok(Message {
            state: written.state,
            device: written.device,
            tape: written.tape,
            own: written.own,
            sound: written.sound.map(|sound| {
                let WrittenSound {
                    at,
                    low,
                    mid,
                    high,
                    level,
                    mood,
                    kick,
                    snare,
                } = sound;
                let sound = Sound {
                    low,
                    mid,
                    high,
                    level,
                    mood,
                    kick: hits(kick),
                    snare: hits(snare),
                };
                (at, sound)
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> Message {
        let hit = |seconds, strength| Some(Hit { seconds, strength });
        let sound = Sound {
            low: 0.1,
            mid: 0.2,
            high: 0.3,
            level: 0.4,
            mood: 0.5,
            kick: Hits([hit(0.01, 1.0), hit(0.5, 0.5), None, None]),
            snare: Hits([hit(0.25, 0.75), None, None, None]),
        };
        Message {
            state: State::Hearing,
            device: Some("wall".into()),
            sound: Some((123_456_789_012_345, sound)),
            tape: None,
            own: None,
        }
    }

    #[test]
    fn what_is_written_is_read() {
        let mut message = message();
        let states = [
            State::Hearing,
            State::Unset,
            State::Waiting,
            State::Refused,
            State::Failed("no such name".into()),
            State::Unconnected,
        ];
        for state in states {
            message.state = state;
            assert_eq!(Message::read(&message.write()), Ok(message.clone()));
        }
        (message.device, message.sound) = (None, None);
        for (connected, file, error) in [
            (false, None, None),
            (true, Some("x.wav"), None),
            (true, None, Some("no room")),
        ] {
            message.tape = Some(Tape {
                connected,
                until: connected.then_some(1_798_000_000),
                file: file.map(String::from),
                error: error.map(String::from),
            });
            assert_eq!(Message::read(&message.write()), Ok(message.clone()));
        }
        for part in 0..3 {
            message.own = Some(Own {
                connected: part == 0,
                drives: part == 1,
                sounded: (part == 2).then_some(143),
            });
            assert_eq!(Message::read(&message.write()), Ok(message.clone()));
        }
    }

    /// The two programs are not always updated together, so this text must not change without a
    /// new [`VERSION`].
    #[test]
    fn it_is_written_like_this() {
        let written = r#"{"version":1,"state":"hearing","device":"wall","sound":{"at":123456789012345,"low":0.1,"mid":0.2,"high":0.3,"level":0.4,"mood":0.5,"kick":[[0.01,1.0],[0.5,0.5]],"snare":[[0.25,0.75]]}}"#;
        assert_eq!(String::from_utf8(message().write()).unwrap(), written);
        let failed = Message {
            state: State::Failed("x".into()),
            device: None,
            sound: None,
            tape: None,
            own: None,
        };
        let written = r#"{"version":1,"state":{"failed":"x"}}"#;
        assert_eq!(String::from_utf8(failed.write()).unwrap(), written);
    }

    #[test]
    fn a_newer_program_can_say_more_and_another_version_is_told_apart() {
        let more = r#"{"version":1,"state":"waiting","colour":"red"}"#;
        let read = Message::read(more.as_bytes()).unwrap();
        assert_eq!((read.state, read.sound), (State::Waiting, None));
        let other = r#"{"version":2,"mood":{}}"#;
        assert_eq!(Message::read(other.as_bytes()), Err(Some(2)));
        for nonsense in ["", "hello", "{}", r#"{"version":1}"#] {
            assert_eq!(Message::read(nonsense.as_bytes()), Err(None), "{nonsense}");
        }
        let many = r#"{"version":1,"state":"hearing","sound":{"at":1,"low":0,"mid":0,"high":0,
                       "level":0,"mood":0,"kick":[[1,1],[2,1],[3,1],[4,1],[5,1]],"snare":[]}}"#;
        let (_, sound) = Message::read(many.as_bytes()).unwrap().sound.unwrap();
        assert_eq!(
            sound.kick.0.map(|hit| hit.unwrap().seconds),
            [1.0, 2.0, 3.0, 4.0]
        );
    }

    #[test]
    fn it_fits_into_one_datagram_of_every_network_card() {
        let tape = Tape {
            connected: true,
            until: Some(1_798_000_000),
            file: Some("2026-12-24T05-00-00.000000Z.wav".into()),
            error: Some("x".repeat(200)),
        };
        let message = Message {
            tape: Some(tape),
            own: Some(Own::default()),
            ..message()
        };
        assert!(message.write().len() < 1_000);
    }
}
