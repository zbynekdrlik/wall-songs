//! Whether another computer is connected to this one. The notes of Ableton come over Bome
//! Network, which gives them out here at a MIDI port that is there also when nobody plays into
//! it. So the port says nothing about the other computer; the connection between the two says it.

#[cfg_attr(windows, path = "link/windows.rs")]
#[cfg_attr(not(windows), path = "link/linux.rs")]
mod table;

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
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

/// Looks for a connection with the computer `name` until this is dropped, and tells every change.
/// The port can be on either side, because either of the two can have called.
///
/// A computer that lost its power has not said goodbye: its connection counts until the system
/// gives up on it.
pub async fn follow(name: &str, port: u16, mut tell: impl FnMut(Told)) -> Infallible {
    let mut tick = interval(EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut known = Vec::new();
    let mut before = None;
    loop {
        tick.tick().await;
        let now = look(name, port, &mut known).await;
        if before.as_ref() != Some(&now) {
            tell(now.clone());
            before = Some(now);
        }
    }
}

/// `known` are the addresses of the other computer. Its name is asked for only when somebody is
/// connected who may be that computer: a computer that is off often has no name either, and the
/// answer can take long.
async fn look(name: &str, port: u16, known: &mut Vec<IpAddr>) -> Told {
    let others = match table::established() {
        Ok(all) => with_port(&all, port),
        Err(e) => return Told::Unknown(e.to_string()),
    };
    let there = |known: &[IpAddr]| others.iter().any(|other| known.contains(other));
    if others.is_empty() {
        return Told::Down;
    }
    if there(known) {
        return Told::Up;
    }
    match tokio::net::lookup_host((name, port)).await {
        Ok(found) => *known = found.map(|end| end.ip().to_canonical()).collect(),
        Err(e) if known.is_empty() => return Told::Unknown(format!("{name}: {e}")),
        Err(_) => {}
    }
    match there(known) {
        true => Told::Up,
        false => Told::Down,
    }
}

/// The two ends of a connection, this computer first.
type Pair = [SocketAddr; 2];

/// Who is connected over this port, whichever side it is on.
fn with_port(all: &[Pair], port: u16) -> Vec<IpAddr> {
    let over = all
        .iter()
        .filter(|pair| pair.iter().any(|end| end.port() == port));
    over.map(|[_, there]| there.ip().to_canonical()).collect()
}

#[cfg(test)]
mod tests;
