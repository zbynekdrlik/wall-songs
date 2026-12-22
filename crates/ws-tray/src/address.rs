//! Where the page is, seen from this PC and from the others.

use serde::Deserialize;
use std::net::{IpAddr, UdpSocket};
use ws_api::DEFAULT_PORT;

/// The port in the text of the service's `config.toml`. The rest of the file is the service's
/// business; when it cannot be read, the service uses the usual port and so does the tray.
pub fn port_of(config: &str) -> u16 {
    #[derive(Deserialize)]
    struct Port {
        port: Option<u16>,
    }
    let port = toml::from_str::<Port>(config).ok().and_then(|c| c.port);
    port.unwrap_or(DEFAULT_PORT)
}

/// The page on this PC: it works whatever address the network gives the PC.
pub fn local(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

/// The page for the other machines, or the local one when this PC has no network.
pub fn shared(address: Option<IpAddr>, port: u16) -> String {
    match address {
        Some(IpAddr::V4(ip)) if !ip.is_unspecified() => format!("http://{ip}:{port}/"),
        _ => local(port),
    }
}

/// The address of this PC on the network that leads out, read now because it can change while
/// the tray runs. Connecting a UDP socket only picks the route; nothing is sent.
pub fn of_this_pc() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_is_the_one_the_service_uses() {
        assert_eq!(port_of(""), DEFAULT_PORT);
        assert_eq!(port_of("port = 9000\nfps = 50\n[ndi]\nname = \"X\""), 9000);
        assert_eq!(port_of("port = \"broken\""), DEFAULT_PORT);
    }

    #[test]
    fn the_shared_address_can_be_opened_from_another_machine() {
        let ip = |text: &str| Some(text.parse().unwrap());
        assert_eq!(shared(ip("192.0.2.7"), 8940), "http://192.0.2.7:8940/");
        assert_eq!(shared(ip("0.0.0.0"), 8940), "http://127.0.0.1:8940/");
        assert_eq!(shared(None, 9000), "http://127.0.0.1:9000/");
    }
}
