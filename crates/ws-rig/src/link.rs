//! Whether another computer is connected to this one. The notes of Ableton come over Bome
//! Network, which gives them out here at a MIDI port that is there also when nobody plays into
//! it. So the port says nothing about the other computer; the connection between the two says it.

#[cfg_attr(windows, path = "link/windows.rs")]
#[cfg_attr(not(windows), path = "link/linux.rs")]
mod table;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::{MissedTickBehavior, interval};

/// How often it looks.
const EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    Up,
    Down,
    /// Nobody can say it, and why.
    Unknown(String),
}

/// Looks for a connection with the computer `with` (`name:port`) until this is dropped, and tells
/// every change. The port can be on either side, because either of the two can have called.
///
/// A computer that lost its power has not said goodbye: its connection counts until the system
/// gives up on it.
pub async fn follow(with: &str, mut tell: impl FnMut(Told)) -> Infallible {
    let mut tick = interval(EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut ends = Vec::new();
    let mut before = None;
    loop {
        tick.tick().await;
        let now = look(with, &mut ends).await;
        if before.as_ref() != Some(&now) {
            tell(now.clone());
            before = Some(now);
        }
    }
}

/// `ends` are the addresses of the other computer. They stay while its name cannot be looked up.
async fn look(with: &str, ends: &mut Vec<SocketAddr>) -> Told {
    let found = tokio::net::lookup_host(with).await;
    match found {
        Ok(found) => *ends = found.collect(),
        Err(e) if ends.is_empty() => return Told::Unknown(format!("{with}: {e}")),
        Err(_) => {}
    }
    match table::established() {
        Ok(all) if all.iter().any(|pair| joins(*pair, ends)) => Told::Up,
        Ok(_) => Told::Down,
        Err(e) => Told::Unknown(e.to_string()),
    }
}

/// The two ends of a connection, this computer first.
type Pair = [SocketAddr; 2];

fn joins([here, there]: Pair, ends: &[SocketAddr]) -> bool {
    let same = |end: &SocketAddr| {
        let port = end.port();
        there.ip().to_canonical() == end.ip().to_canonical()
            && (there.port() == port || here.port() == port)
    };
    ends.iter().any(same)
}

#[cfg(test)]
mod tests;
