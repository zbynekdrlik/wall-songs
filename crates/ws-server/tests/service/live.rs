//! What the page of the operator sees and hears of the wall and of the hall.

use super::prepare::ask_at;
use super::*;
use tokio_tungstenite::tungstenite::Message as Said;
use ws_wire::{Tape, hall};

/// The band leaves the wall as low as it is.
const THEME: &str = r##"name = "Sviatok"
[wall]
width = 2560
height = 380
[style]
font = "Sora"
weight = 700
size = 1.0
capitals = false
colour = "#ffffff"
glow = "#88aaff"
"##;

#[test]
fn the_page_sees_the_wall_as_it_is_cut() {
    let root = Root::with_songs("picture");
    root.write("event.toml", THEME);
    let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
    root.write("config.toml", &format!("theme = \"event.toml\"\n{config}"));
    let mut service = root.replay("0 deck 6\n0 main 1\n");
    service.until(|s| s.engine.pictures > 0);
    let end = Instant::now() + PATIENCE;
    let seen = || loop {
        // Before somebody looks there is none.
        let answer = ask_at(&service, "GET", "/api/live/picture", "text/plain", "");
        if answer.is(200) {
            assert!(
                answer.head.contains("content-type: image/jpeg"),
                "{}",
                answer.head
            );
            assert!(
                answer.head.contains("cache-control: no-store"),
                "{}",
                answer.head
            );
            let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(answer.body));
            let points = decoder.decode().unwrap();
            return (decoder.dimensions().unwrap(), points);
        }
        assert!(answer.is(204), "{}", answer.head);
        assert!(Instant::now() < end, "there is no picture");
        std::thread::sleep(Duration::from_millis(50));
    };
    // The text is there, also when it is just coming.
    let points = loop {
        let (size, points) = seen();
        assert_eq!(size, (640, 95));
        if points.iter().any(|point| *point > 200) {
            break points;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(points.iter().filter(|point| **point < 20).count() > points.len() / 3);
    // A page that opens knows how high the picture will be.
    assert_eq!(service.live().wall, [2560, 380]);
}

#[test]
fn the_page_hears_the_hall_while_it_wants_to() {
    let root = Root::new("listens");
    let mut service = root.start();
    service.until(|s| s.engine.pictures > 0);
    let ears = UdpSocket::bind("127.0.0.1:0").unwrap();
    ears.set_nonblocking(true).unwrap();
    let to = ("127.0.0.1", root.port);
    let tell = |connected| {
        let message = ws_wire::Message {
            state: State::Hearing,
            device: Some("wall".into()),
            sound: None,
            tape: Some(Tape {
                connected,
                ..Tape::default()
            }),
            own: None,
        };
        ears.send_to(&message.write(), to).unwrap();
    };
    let asked = || {
        let mut bytes = [0; 100];
        let asked = std::iter::from_fn(|| ears.recv(&mut bytes).ok()).count();
        assert!(asked == 0 || bytes.starts_with(hall::WISH));
        asked
    };
    // Nobody listens yet.
    for _ in 0..20 {
        tell(false);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(asked(), 0);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let url = format!("ws://127.0.0.1:{}/api/live/sound", root.port);
    let (mut page, _) = runtime
        .block_on(tokio_tungstenite::connect_async(url))
        .unwrap();
    // The next word or packet; the ears go on meanwhile.
    let mut next = |connected: bool, packet: Option<&[u8]>| {
        let end = Instant::now() + PATIENCE;
        loop {
            tell(connected);
            if let Some(packet) = packet {
                ears.send_to(&hall::write(packet), to).unwrap();
            }
            let soon = Duration::from_millis(20);
            let next = async { tokio::time::timeout(soon, page.next()).await };
            match runtime.block_on(next) {
                Ok(message) => {
                    let message = message.expect("the page was left alone").unwrap();
                    if !matches!(message, Said::Ping(_)) {
                        return message;
                    }
                }
                Err(_) => assert!(Instant::now() < end, "it hears nothing"),
            }
        }
    };
    let packet = [0xfc, 0xff, 0xfe];
    let why = "v Dante Controlleri mu nikto neposiela zvuk sály";
    while next(false, Some(&packet)) != Said::text(why) {}
    while next(true, Some(&packet)) != Said::binary(packet.to_vec()) {}
    assert!(asked() > 0, "the ears are asked for it");
    // Once a second, or the ears would stop.
    let start = Instant::now();
    while start.elapsed() < hall::AGAIN * 5 / 2 {
        next(true, Some(&packet));
    }
    let count = asked();
    assert!((1..=4).contains(&count), "{count}");
    // It says why there is nothing again.
    while next(false, Some(&packet)) != Said::text(why) {}
    drop(page);
    let end = Instant::now() + PATIENCE;
    loop {
        // More than a question is left over.
        asked();
        for _ in 0..30 {
            tell(true);
            std::thread::sleep(Duration::from_millis(50));
        }
        if asked() == 0 {
            break;
        }
        assert!(Instant::now() < end, "it goes on asking");
    }
}
