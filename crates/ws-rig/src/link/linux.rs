//! The connections as Linux has them.

use super::Pair;
use procfs::ProcError;
use procfs::net::{TcpState, tcp, tcp6};

pub fn established() -> Result<Vec<Pair>, ProcError> {
    let all = tcp()?.into_iter().chain(if_there(tcp6())?);
    let up = all.filter(|entry| entry.state == TcpState::Established);
    Ok(up
        .map(|entry| [entry.local_address, entry.remote_address])
        .collect())
}

/// A computer without IPv6 has no table of it, and no such connections.
fn if_there<T>(table: Result<Vec<T>, ProcError>) -> Result<Vec<T>, ProcError> {
    match table {
        Err(ProcError::NotFound(_)) => Ok(Vec::new()),
        table => table,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_that_is_not_there_is_empty_and_one_that_cannot_be_read_is_told() {
        assert_eq!(if_there(Ok(vec![1, 2])).unwrap(), [1, 2]);
        let none: Vec<u8> = Vec::new();
        assert_eq!(if_there(Err(ProcError::NotFound(None))).unwrap(), none);
        let closed = if_there::<u8>(Err(ProcError::PermissionDenied(None)));
        assert!(matches!(closed, Err(ProcError::PermissionDenied(_))));
    }
}
