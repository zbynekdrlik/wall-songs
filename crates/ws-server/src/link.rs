//! Watches whether the computer that sends the notes is connected.

use crate::board::Board;
use crate::config::Sender;
use std::convert::Infallible;
use tracing::{info, warn};
use ws_api::{Link, LinkState};
use ws_rig::link::{Told, follow as follow_computer};

/// Watches it until this is dropped; without a name there is nothing to watch.
pub async fn follow(from: Option<&Sender>, board: &Board) -> Infallible {
    match from {
        Some(Sender { name, port }) => {
            let with = format!("{name}:{port}");
            hand_on(&with, LinkState::Starting, None, board);
            follow_computer(name, *port, |told| tell(&with, told, board)).await
        }
        None => std::future::pending().await,
    }
}

fn tell(with: &str, told: Told, board: &Board) {
    match told {
        Told::Up => {
            info!(with, "the computer that sends the notes is connected");
            hand_on(with, LinkState::Up, None, board);
        }
        Told::Down => {
            warn!(with, "the computer that sends the notes is not connected");
            hand_on(with, LinkState::Down, None, board);
        }
        Told::Unknown(why) => {
            warn!(
                with,
                why, "is the computer that sends the notes there? nobody knows"
            );
            hand_on(with, LinkState::Unknown, Some(why), board);
        }
    }
}

fn hand_on(with: &str, state: LinkState, error: Option<String>, board: &Board) {
    let with = with.into();
    let link = Some(Link { with, state, error });
    board.midi(|midi| midi.link = link);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_about_the_computer_is_on_the_board() {
        let board = Board::default();
        assert_eq!(board.status().midi.link, None);
        for (told, state, error) in [
            (Told::Up, LinkState::Up, None),
            (
                Told::Unknown("no name".into()),
                LinkState::Unknown,
                Some("no name".into()),
            ),
            (Told::Down, LinkState::Down, None),
        ] {
            tell("foh:37000", told, &board);
            let with = "foh:37000".into();
            let expected = Link { with, state, error };
            assert_eq!(board.status().midi.link, Some(expected));
        }
    }
}
