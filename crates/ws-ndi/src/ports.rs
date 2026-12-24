//! Where a source is found again.
//!
//! NDI gives a source the first free port, and a receiver that has lost its source goes back to
//! the port where it was. When the ports are dealt out in another order meanwhile, it gets another
//! source there, whatever its name, and keeps it (measured on the songs PC, #23). So sources that
//! somebody receives for months have to come back to the port that they had.

use std::net::{Ipv4Addr, TcpListener};
use std::ops::Range;

/// The first port that NDI deals out. The one below belongs to NDI itself.
const FIRST: u16 = 5961;

/// As long as this lives, the free ports of NDI before one look busy, so a source gets that one,
/// or the next when the system still keeps it for the program before. Far enough up nobody else
/// gets there: that would take as many sources on one computer.
#[derive(Debug)]
pub struct Apart {
    _held: Vec<TcpListener>,
}

impl Apart {
    pub fn before(port: u16) -> Apart {
        Apart::of(FIRST..port)
    }

    fn of(ports: Range<u16>) -> Apart {
        let hold = |port| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).ok();
        Apart {
            _held: ports.filter_map(hold).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ports_before_ours_are_busy_while_it_lives() {
        let is_free = |port| TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok();
        let somebody = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let busy = somebody.local_addr().unwrap().port();
        // The last ones that a computer deals out by itself may be in use by another test.
        let ports = busy - 3..busy + 1;
        let free: Vec<u16> = ports.clone().filter(|port| is_free(*port)).collect();
        assert!(!free.is_empty() && !free.contains(&busy));
        let apart = Apart::of(ports);
        assert!(free.iter().all(|port| !is_free(*port)));
        drop(apart);
        assert!(free.iter().all(|port| is_free(*port)));
        assert!(Apart::before(FIRST)._held.is_empty());
    }
}
