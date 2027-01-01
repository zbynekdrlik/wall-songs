//! The connection with the service.

use crate::wall::{Net, Wall};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{Instant, MissedTickBehavior, interval, sleep, timeout};
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, tungstenite};
use tracing::{info, warn};
use ws_api::Show;
use ws_wire::wall::{EVERY, PATH, SILENCE};

/// Windows takes two seconds to say that nobody is at a port. The sources are made only when it
/// is known where they point, so this is also how long they are missing at the start.
const PATIENCE: Duration = Duration::from_secs(1);
const AGAIN: Duration = Duration::from_millis(500);
/// So often the service is started when it is gone. Then it is left to its task, and so is one
/// that was there only for a moment.
const STARTS: u32 = 10;

type Socket = WebSocketStream<TcpStream>;

/// Does what the service says for as long as it is there, and shows Resolume without it. When it
/// was there and is gone, `start` has to bring it back. Returns why this program has to start again.
pub async fn follow<N: Net>(wall: &mut Wall<N>, start: impl Fn()) -> &'static str {
    let mut starts = 0;
    loop {
        wall.look();
        let lost = match timeout(PATIENCE, connect(wall.port)).await {
            Ok(Ok(socket)) => {
                info!("the service is there");
                let since = Instant::now();
                let why = talk(socket, wall).await;
                if since.elapsed() > SILENCE {
                    starts = STARTS;
                }
                Some(why)
            }
            _ => None,
        };
        // This comes first, the log later.
        wall.show(Show::Resolume);
        if let Some(why) = lost {
            warn!(why, shows = ?wall.shows(), "the service is not there");
        }
        if let Some(why) = wall.over() {
            return why;
        }
        if starts > 0 {
            starts -= 1;
            start();
        }
        sleep(AGAIN).await;
    }
}

async fn connect(port: u16) -> Result<Socket, tungstenite::Error> {
    let connection = TcpStream::connect(("127.0.0.1", port)).await?;
    // The messages are small and must not wait for each other.
    connection.set_nodelay(true)?;
    let (socket, _) = client_async(format!("ws://127.0.0.1:{port}{PATH}"), connection).await?;
    Ok(socket)
}

/// Returns why it is over.
async fn talk<N: Net>(mut socket: Socket, wall: &mut Wall<N>) -> String {
    let mut tick = interval(EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            message = socket.next() => {
                heard = Instant::now();
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                        Ok(order) => {
                            let before = wall.shows();
                            wall.obey(order);
                            if let Some(why) = wall.over() {
                                return why.into();
                            }
                            if wall.shows() != before {
                                info!(shows = ?wall.shows(), "the wall");
                            }
                        }
                        Err(e) => return format!("{text:?} is no order: {e}"),
                    },
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return e.to_string(),
                    None => return "it has ended".into(),
                }
            }
            _ = tick.tick() => {
                if heard.elapsed() > SILENCE {
                    return "it is silent".into();
                }
            }
        }
        let told = match serde_json::to_string(&wall.told()) {
            Ok(told) => told,
            Err(e) => return e.to_string(),
        };
        if let Err(e) = socket.send(Message::text(told)).await {
            return e.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wall::tests::{self, Folder, log};
    use tokio::net::TcpListener;
    use tokio_tungstenite::accept_async;
    use ws_wire::wall::{Order, Sources, Told};

    /// A service that does what the test says, and the switch beside it.
    struct Service {
        listener: TcpListener,
        root: Folder,
    }

    impl Service {
        async fn new(name: &str) -> Service {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let root = Folder::new(name);
            root.config(&format!("port = {port}\n[wall]"));
            Service { listener, root }
        }

        async fn met(&self) -> Socket {
            let (connection, _) = self.listener.accept().await.unwrap();
            accept_async(connection).await.unwrap()
        }
    }

    async fn order(socket: &mut Socket, show: Show) {
        let order = tests::order(show, Sources::default(), "TXT");
        let text = serde_json::to_string(&order).unwrap();
        socket.send(Message::text(text)).await.unwrap();
    }

    /// The next message that says this.
    async fn says(socket: &mut Socket, shows: Option<Show>) -> Told {
        loop {
            let message = socket.next().await.unwrap().unwrap();
            let told: Told = serde_json::from_str(message.to_text().unwrap()).unwrap();
            if told.shows == shows {
                return told;
            }
        }
    }

    fn never() {
        panic!("a service that was there only for a moment, or not at all, is not started");
    }

    /// Runs the switch until the test is over.
    async fn beside(service: &Service, start: impl Fn(), test: impl Future<Output = ()>) {
        let mut wall = Wall::new(service.root.0.clone(), tests::net());
        tokio::select! {
            why = follow(&mut wall, start) => panic!("{why}"),
            done = timeout(Duration::from_secs(20), test) => done.expect("in time"),
        }
    }

    #[tokio::test]
    async fn it_does_what_the_service_says_and_shows_resolume_without_it() {
        let service = Service::new("talk-lost").await;
        let test = async {
            let mut socket = service.met().await;
            says(&mut socket, None).await;
            assert_eq!(log(), [""; 0], "nobody has said yet where they point");
            order(&mut socket, Show::WallSongs).await;
            let told = says(&mut socket, Some(Show::WallSongs)).await;
            assert_eq!(told.receivers, [2, 1]);
            assert_eq!(log(), ["texts: TXT", "background: Arena - Resolume BG"]);
            // It dies.
            drop(socket);
            let lost = Instant::now();
            while log().len() < 3 {
                sleep(Duration::from_millis(1)).await;
            }
            assert!(lost.elapsed() < Duration::from_millis(400), "at once");
            assert_eq!(log()[2], "texts -> Arena - Resolume TXT");
            // The next one finds the wall as it is.
            let mut socket = service.met().await;
            says(&mut socket, Some(Show::Resolume)).await;
            order(&mut socket, Show::WallSongs).await;
            says(&mut socket, Some(Show::WallSongs)).await;
            assert_eq!(log()[3..], ["texts -> TXT"]);
        };
        beside(&service, never, test).await;
    }

    #[tokio::test]
    async fn a_service_that_hangs_is_as_good_as_none() {
        let service = Service::new("talk-hangs").await;
        let test = async {
            let mut socket = service.met().await;
            order(&mut socket, Show::WallSongs).await;
            let said = Instant::now();
            // It goes on hearing the switch, but says nothing itself.
            while let Some(Ok(_)) = socket.next().await {}
            assert!(said.elapsed() > SILENCE, "a short pause is no silence");
            assert!(said.elapsed() < SILENCE + 3 * EVERY);
            assert_eq!(log().last().unwrap(), "texts -> Arena - Resolume TXT");
        };
        beside(&service, || (), test).await;
    }

    #[tokio::test]
    async fn a_service_that_is_gone_is_started_again() {
        let service = Service::new("talk-again").await;
        let (root, listener) = (service.root, service.listener);
        let starts = std::cell::Cell::new(0);
        let start = || starts.set(starts.get() + 1);
        let mut wall = Wall::new(root.0.clone(), tests::net());
        let test = async {
            let (connection, _) = listener.accept().await.unwrap();
            let mut socket = accept_async(connection).await.unwrap();
            let since = Instant::now();
            while since.elapsed() <= SILENCE {
                order(&mut socket, Show::WallSongs).await;
                says(&mut socket, Some(Show::WallSongs)).await;
                sleep(EVERY).await;
            }
            assert_eq!(starts.get(), 0, "it is there");
            drop((socket, listener));
            let lost = Instant::now();
            while starts.get() == 0 {
                sleep(Duration::from_millis(1)).await;
            }
            assert!(lost.elapsed() < Duration::from_millis(400), "at once");
            // It does not come: the rest is left to its task. Windows refuses a connection late.
            while starts.get() < STARTS {
                sleep(AGAIN).await;
            }
            sleep((PATIENCE + AGAIN) * 2).await;
            assert_eq!(starts.get(), STARTS);
        };
        tokio::select! {
            why = follow(&mut wall, start) => panic!("{why}"),
            done = timeout(Duration::from_secs(40), test) => done.expect("in time"),
        }
    }

    #[tokio::test]
    async fn with_another_runtime_it_ends_to_start_again() {
        let service = Service::new("talk-runtime").await;
        let mut wall = Wall::new(service.root.0.clone(), tests::net());
        let test = async {
            let mut socket = service.met().await;
            order(&mut socket, Show::Resolume).await;
            says(&mut socket, Some(Show::Resolume)).await;
            let names = Sources::default().names("TXT".into(), None, Some("ndi.so".into()));
            let (show, names) = (Show::Resolume, Some(names));
            let text = serde_json::to_string(&Order { show, names }).unwrap();
            socket.send(Message::text(text)).await.unwrap();
        };
        let both = async { tokio::join!(follow(&mut wall, || ()), test).0 };
        let why = timeout(Duration::from_secs(20), both).await.unwrap();
        assert!(why.contains("runtime"), "{why}");
    }

    #[tokio::test]
    async fn nonsense_is_no_order() {
        let service = Service::new("talk-nonsense").await;
        let test = async {
            let mut socket = service.met().await;
            order(&mut socket, Show::WallSongs).await;
            says(&mut socket, Some(Show::WallSongs)).await;
            socket.send(Message::text("{}")).await.unwrap();
            let mut socket = service.met().await;
            says(&mut socket, Some(Show::Resolume)).await;
        };
        beside(&service, never, test).await;
    }

    #[tokio::test]
    async fn without_a_service_the_wall_has_resolume_soon() {
        let service = Service::new("talk-alone").await;
        let root = service.root;
        // Somebody is at the port and does not answer.
        let _silent = service.listener;
        let mut wall = Wall::new(root.0.clone(), tests::net());
        let waited = timeout(PATIENCE + AGAIN, follow(&mut wall, never)).await;
        assert!(waited.is_err());
        let resolume = [
            "texts: Arena - Resolume TXT",
            "background: Arena - Resolume BG",
        ];
        assert_eq!(log(), resolume);
        // The next connection goes where the file says.
        root.config("[wall]\nresolume_texts = \"A\"");
        let _ = timeout(PATIENCE + AGAIN, follow(&mut wall, never)).await;
        assert_eq!(log(), resolume, "nobody has said that it counts already");
        assert_eq!(wall.port, ws_api::DEFAULT_PORT);
    }
}
