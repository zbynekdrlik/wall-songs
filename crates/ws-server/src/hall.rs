//! The sound of the hall for a page. The ears make packets of it as long as somebody listens
//! ([`ws_wire::hall`]), and each of them goes to every page that does.

use crate::board::Board;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket};
use std::sync::Arc;
use tokio::sync::broadcast::{self, error::RecvError};
use tracing::info;
use wstack_listen::send::{Beat, Line, newest, within};

/// Packets that a slow page can miss before it is told: more than a second.
const ROOM: usize = 64;

pub struct Hall(broadcast::Sender<Bytes>);

impl Default for Hall {
    fn default() -> Hall {
        Hall(broadcast::Sender::new(ROOM))
    }
}

impl Hall {
    /// Whether a page listens.
    pub fn is_wanted(&self) -> bool {
        self.0.receiver_count() > 0
    }

    /// The next packet.
    pub fn came(&self, packet: &[u8]) {
        // Without anybody it is gone.
        let _ = self.0.send(Bytes::copy_from_slice(packet));
    }
}

/// One page that listens, until it goes away.
pub async fn play(mut socket: WebSocket, board: Arc<Board>) {
    let mut packets = board.hall.0.subscribe();
    let mut line = Line::new();
    let silence = || board.status().sound.no_hall().map(String::from);
    info!("a page listens to the hall");
    let mut why = silence();
    if let Some(why) = &why
        && !within(socket.send(Message::text(why))).await
    {
        return;
    }
    loop {
        line.silent(why.clone());
        let message = tokio::select! {
            packet = newest(&mut packets) => match packet {
                Ok(packet) if why.is_none() && line.takes() => Message::Binary(packet),
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            },
            beat = line.beat() => match beat {
                Beat::Ping(number) => Message::Ping(number.into()),
                Beat::Say(said) => {
                    why = silence();
                    Message::text(said)
                }
                Beat::Gone => break,
            },
            message = socket.recv() => match message {
                Some(Ok(Message::Pong(number))) => {
                    line.pong(&number);
                    continue;
                }
                Some(Ok(_)) => {
                    line.heard();
                    continue;
                }
                Some(Err(_)) | None => break,
            },
        };
        if !within(socket.send(message)).await {
            break;
        }
    }
    info!("a page does not listen to the hall any more");
}
