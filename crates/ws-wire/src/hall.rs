//! The sound of the hall on its way from the ears to the service, while a page listens.
//!
//! The service asks for it at the address that the messages of the ears come from, again and again
//! ([`WISH`]). As long as it does, there is a datagram with 20 ms of sound beside the messages.

use std::time::Duration;

/// What the service says.
pub const WISH: &[u8] = b"hall";
/// It says it this often,
pub const AGAIN: Duration = Duration::from_secs(1);
/// and after so long without it nobody listens any more.
pub const OVER: Duration = Duration::from_secs(3);

/// A message never begins with this.
const MARK: u8 = 0;

/// The datagram for a packet of Opus.
pub fn write(packet: &[u8]) -> Vec<u8> {
    [&[MARK], packet].concat()
}

/// The packet in a datagram; `None` when it is something else.
pub fn read(bytes: &[u8]) -> Option<&[u8]> {
    bytes.strip_prefix(&[MARK])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, State};

    #[test]
    fn a_packet_and_a_message_are_told_apart() {
        let packet = [0xfc, 0xff, 0xfe];
        assert_eq!(read(&write(&packet)), Some(&packet[..]));
        assert_eq!(Message::read(&write(&packet)), Err(None));
        let message = Message {
            state: State::Unset,
            device: None,
            sound: None,
            tape: None,
            own: None,
        };
        assert_eq!(read(&message.write()), None);
        assert_eq!(read(&[]), None);
    }
}
