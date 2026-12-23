use super::*;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;

async fn next(told: &mut UnboundedReceiver<Told>) -> Told {
    let patience = Duration::from_secs(20);
    timeout(patience, told.recv()).await.unwrap().unwrap()
}

/// Follows on the side: a test ends before it does.
fn following(name: &'static str, port: u16) -> UnboundedReceiver<Told> {
    let (tell, told) = unbounded_channel();
    tokio::spawn(async move { follow(name, port, |news| tell.send(news).unwrap_or(())).await });
    told
}

const NOBODY: &str = "no-such-computer.invalid";

#[tokio::test]
async fn a_connection_is_seen_come_go_and_come_again() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let with = listener.local_addr().unwrap();
    // The name is looked up like that of any computer.
    let mut told = following("localhost", with.port());
    assert_eq!(next(&mut told).await, Told::Down, "somebody only listens");
    for _ in 0..2 {
        let caller = TcpStream::connect(with).await.unwrap();
        let (called, _) = listener.accept().await.unwrap();
        assert_eq!(next(&mut told).await, Told::Up);
        drop((caller, called));
        assert_eq!(next(&mut told).await, Told::Down);
    }
}

#[tokio::test]
async fn without_any_connection_over_the_port_the_name_does_not_matter() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut told = following(NOBODY, port);
    assert_eq!(next(&mut told).await, Told::Down);

    // Now somebody is there, and nobody can say who.
    let _caller = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let Told::Unknown(why) = next(&mut told).await else {
        panic!("nobody can say it");
    };
    assert!(why.starts_with("no-such-computer.invalid: "), "{why}");
}

#[tokio::test]
async fn the_address_stays_while_the_name_cannot_be_looked_up() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let _caller = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    for (address, expected) in [("127.0.0.1", Told::Up), ("10.0.0.7", Told::Down)] {
        let before = vec![address.parse().unwrap()];
        let mut known = before.clone();
        assert_eq!(look(NOBODY, port, &mut known).await, expected);
        assert_eq!(known, before);
    }
}

#[tokio::test]
async fn another_address_of_the_same_name_is_found() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let _caller = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let mut known = vec!["10.0.0.7".parse().unwrap()];
    assert_eq!(look("localhost", port, &mut known).await, Told::Up);
    assert!(known.contains(&"127.0.0.1".parse().unwrap()), "{known:?}");
}

#[test]
fn the_port_counts_on_either_side() {
    for (here, there, expected) in [
        ("10.0.0.2:37000", "10.0.0.7:50123", Some("10.0.0.7")),
        ("10.0.0.2:50123", "10.0.0.7:37000", Some("10.0.0.7")),
        (
            "10.0.0.2:50123",
            "[::ffff:10.0.0.7]:37000",
            Some("10.0.0.7"),
        ),
        ("[fd00::2]:37000", "[fd00::7]:50123", Some("fd00::7")),
        ("10.0.0.2:50123", "10.0.0.7:445", None),
    ] {
        let pair = [here, there].map(|end| end.parse().unwrap());
        let expected: Vec<IpAddr> = expected.iter().map(|ip| ip.parse().unwrap()).collect();
        assert_eq!(with_port(&[pair], 37000), expected, "{here} {there}");
    }
}
