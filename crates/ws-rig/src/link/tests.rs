use super::*;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;

async fn next(told: &mut UnboundedReceiver<Told>) -> Told {
    let patience = Duration::from_secs(20);
    timeout(patience, told.recv()).await.unwrap().unwrap()
}

/// Follows on the side: a test ends before it does.
fn following(with: String) -> UnboundedReceiver<Told> {
    let (tell, told) = unbounded_channel();
    tokio::spawn(async move { follow(&with, |news| tell.send(news).unwrap_or(())).await });
    told
}

#[tokio::test]
async fn a_connection_is_seen_come_go_and_come_again() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let with = listener.local_addr().unwrap();
    // The name is looked up like that of any computer.
    let mut told = following(format!("localhost:{}", with.port()));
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
async fn a_name_that_nobody_knows_is_told_and_does_not_count_as_down() {
    let mut told = following("no-such-computer.invalid:37000".into());
    let Told::Unknown(why) = next(&mut told).await else {
        panic!("nobody can say it");
    };
    assert!(why.starts_with("no-such-computer.invalid:37000: "), "{why}");
}

#[tokio::test]
async fn the_address_stays_while_the_name_cannot_be_looked_up() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let with = listener.local_addr().unwrap();
    let _caller = TcpStream::connect(with).await.unwrap();
    let mut ends = vec![with];
    let nobody = "no-such-computer.invalid:37000";
    assert_eq!(look(nobody, &mut ends).await, Told::Up);
    assert_eq!(ends, [with]);
}

#[test]
fn the_port_counts_on_either_side_and_only_with_that_computer() {
    let pair = |here: &str, there: &str| [here.parse().unwrap(), there.parse().unwrap()];
    let ends: Vec<SocketAddr> = ["[fd00::7]:37000", "10.0.0.7:37000"]
        .map(|end| end.parse().unwrap())
        .to_vec();
    for (here, there, expected) in [
        ("10.0.0.2:37000", "10.0.0.7:50123", true),
        ("10.0.0.2:50123", "10.0.0.7:37000", true),
        ("10.0.0.2:50123", "[::ffff:10.0.0.7]:37000", true),
        ("[fd00::2]:37000", "[fd00::7]:50123", true),
        ("10.0.0.2:50123", "10.0.0.7:445", false),
        ("10.0.0.2:37000", "10.0.0.8:50123", false),
        ("10.0.0.7:37000", "10.0.0.8:37000", false),
    ] {
        assert_eq!(joins(pair(here, there), &ends), expected, "{here} {there}");
        assert!(!joins(pair(here, there), &[]));
    }
}
