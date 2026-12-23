//! The connections as Windows has them. Only those of IPv4: the rig has no other addresses.

use super::Pair;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR, WIN32_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{GetTcpTable, MIB_TCP_STATE_ESTAB};

/// Between the question for the size and the answer more connections may come.
const TRIES: usize = 5;

pub fn established() -> io::Result<Vec<Pair>> {
    let mut size = 0;
    let mut table: Vec<u32> = Vec::new();
    for _ in 0..TRIES {
        match ask(&mut table, &mut size) {
            NO_ERROR => return Ok(read(&table)),
            ERROR_INSUFFICIENT_BUFFER => table.resize(size.div_ceil(4) as usize, 0),
            error => return Err(io::Error::from_raw_os_error(error.0 as i32)),
        }
    }
    Err(io::Error::other(
        "the table of connections does not stand still",
    ))
}

#[allow(unsafe_code)] // one call that fills a buffer of the size it is told
fn ask(table: &mut [u32], size: &mut u32) -> WIN32_ERROR {
    *size = size_of_val(table) as u32;
    let buffer = (!table.is_empty()).then(|| table.as_mut_ptr().cast());
    // The buffer is as long as `size` says and stands at a multiple of four, as the table wants.
    WIN32_ERROR(unsafe { GetTcpTable(buffer, size, false) })
}

/// The number of rows, then the rows: state, address and port here, address and port there.
fn read(table: &[u32]) -> Vec<Pair> {
    let Some((count, rows)) = table.split_first() else {
        return Vec::new();
    };
    // Both are written as they go over the network, a port in the first two of four bytes.
    let end = |address: u32, port: u32| {
        let [high, low, ..] = port.to_ne_bytes();
        let address = Ipv4Addr::from(address.to_ne_bytes());
        SocketAddr::from((address, u16::from_be_bytes([high, low])))
    };
    let (rows, _) = rows.as_chunks::<5>();
    let rows = rows.iter().take(*count as usize);
    rows.filter(|row| row[0] as i32 == MIB_TCP_STATE_ESTAB.0)
        .map(|[_, here, here_port, there, there_port]| {
            [end(*here, *here_port), end(*there, *there_port)]
        })
        .collect()
}
