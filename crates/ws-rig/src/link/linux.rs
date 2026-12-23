//! The connections as Linux has them.

use super::Pair;
use procfs::net::{TcpState, tcp, tcp6};

pub fn established() -> Result<Vec<Pair>, procfs::ProcError> {
    let all = tcp()?.into_iter().chain(tcp6()?);
    let up = all.filter(|entry| entry.state == TcpState::Established);
    Ok(up
        .map(|entry| [entry.local_address, entry.remote_address])
        .collect())
}
