//! The page under its public name. The certificate is one that the test has made and that lies
//! there from before the start, so nobody is asked for one; the port is a free one.

use super::*;
use rcgen::{CertificateParams, KeyPair, date_time_ymd};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use tokio_tungstenite::tungstenite;
use wstack_https::{Certificate, Shared, Store, Token};

const NAME: &str = "songs.example.com";

/// What the service says when it has the port.
const OPEN: &str = "the port is open for every program of this computer";

/// The service with a public name, and a browser that knows its certificate.
struct Site {
    root: Root,
    port: u16,
    browser: Arc<ClientConfig>,
}

impl Site {
    #[allow(deprecated)] // ring, as in the service
    fn new(name: &str) -> Site {
        let root = Root::new(name);
        let port = other_free_port(root.port);
        let config = std::fs::read_to_string(root.path.join("config.toml")).unwrap();
        root.write(
            "config.toml",
            &format!("{config}\n[tls]\nname = \"{NAME}\"\nport = {port}"),
        );
        let mut wanted = CertificateParams::new([NAME.to_string()]).unwrap();
        wanted.not_after = date_time_ymd(2090, 1, 1);
        let key = KeyPair::generate().unwrap();
        let made = wanted.self_signed(&key).unwrap().pem();
        let whole = Certificate::read(format!("{made}{}", key.serialize_pem()), NAME).unwrap();
        Store::new(&root.path.join("tls"))
            .keep_certificate(&whole)
            .unwrap();
        let mut trusted = RootCertStore::empty();
        let trust = CertificateDer::from_pem_slice(made.as_bytes()).unwrap();
        trusted.add(trust).unwrap();
        let provider = rustls::crypto::ring::default_provider();
        let browser = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(trusted)
            .with_no_client_auth();
        Site {
            root,
            port,
            browser: Arc::new(browser),
        }
    }

    fn connect(&self) -> StreamOwned<ClientConnection, TcpStream> {
        self.connect_to(NAME)
    }

    fn connect_to(&self, name: &'static str) -> StreamOwned<ClientConnection, TcpStream> {
        let connection = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        connection.set_read_timeout(Some(PATIENCE)).unwrap();
        let name = ServerName::try_from(name).unwrap();
        let session = ClientConnection::new(self.browser.clone(), name).unwrap();
        StreamOwned::new(session, connection)
    }

    /// The number of the answer and its text.
    fn ask(&self, method: &str, path: &str, host: &str, body: &str) -> (u16, String) {
        let mut connection = self.connect();
        write!(
            connection,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        let (head, body) = answer.split_once("\r\n\r\n").expect("an HTTP answer");
        let code = head.split(' ').nth(1).unwrap().parse().unwrap();
        (code, body.into())
    }
}

/// Another one than that of the page, and where no other test looks for one ([`free_port`]).
pub fn other_free_port(port: u16) -> u16 {
    let free = |port: &u16| TcpListener::bind(("127.0.0.1", *port)).is_ok();
    (port - 10_000..20_000).find(free).expect("a free port")
}

#[test]
fn the_whole_page_is_there_under_the_public_name_and_the_tools_for_an_ai_are_not() {
    let site = Site::new("https");
    let mut service = site.root.start();
    // Before the picture: who may see the page has nothing to do with it.
    let status = service.until(|s| s.https.as_ref().is_some_and(|https| https.until.is_some()));
    let https = status.https.unwrap();
    assert_eq!((https.name.as_str(), https.error), (NAME, None));
    logged(&site.root.path, OPEN);

    let (code, status) = site.ask("GET", "/api/status", NAME, "");
    assert_eq!(code, 200);
    let status: Status = serde_json::from_str(&status).unwrap();
    // The first of January 2090.
    assert_eq!(status.https.unwrap().until, Some(3_786_912_000));
    for page in ["/", "/live", "/prepare"] {
        assert_eq!(site.ask("GET", page, NAME, "").0, 200, "{page}");
    }
    let with_port = format!("{NAME}:{}", site.port);
    for method in ["GET", "POST", "DELETE", "OPTIONS"] {
        for host in [NAME, &with_port] {
            assert_eq!(site.ask(method, "/mcp", host, "").0, 404, "{method} {host}");
        }
        // The guard refuses the name, not the port that it comes over.
        assert_ne!(site.ask(method, "/mcp", "songs.lan", "").0, 404, "{method}");
    }

    // A foreign name can lead to this computer as well, and whoever owns it would speak for the
    // person in front of the browser.
    let foreign = "elsewhere.example.org";
    for (method, path) in [("GET", "/"), ("GET", "/api/status"), ("PUT", "/api/state")] {
        assert_eq!(site.ask(method, path, foreign, "{}").0, 421, "{path}");
    }
    assert_eq!(site.ask("GET", "/api/status", "songs.lan", "").0, 200);

    // A page of somebody else asks under our name, and says in `Origin` where it comes from. The
    // browser would let it read what comes over a WebSocket, and nothing else.
    for (origin, is_ours) in [
        ("https://elsewhere.example.org", false),
        ("null", false),
        ("https://songs.lan:1", false),
        ("http://Songs.lan", true),
    ] {
        let host = format!(
            "songs.lan\r\nOrigin: {origin}\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ=="
        );
        for path in ["/api/ws", "/api/live/ws"] {
            let told = site.ask("GET", path, &host, "").0;
            assert_eq!(told != 403, is_ours, "{origin} {path}: {told}");
        }
    }

    let url = format!("wss://{NAME}/api/ws");
    let (mut page, _) = tungstenite::client(url, site.connect()).unwrap();
    let told = page.read().unwrap().into_text().unwrap();
    let told: Status = serde_json::from_str(&told).unwrap();
    assert_eq!(told.https.unwrap().name, NAME);

    // Off is told with the address of whoever wanted it, and the page stays.
    let off = json!({ "state": "off" }).to_string();
    assert_eq!(site.ask("PUT", "/api/state", NAME, &off).0, 202);
    logged(&site.root.path, "from=127.0.0.1:");
    let (_, status) = site.ask("GET", "/api/status", NAME, "");
    let status: Status = serde_json::from_str(&status).unwrap();
    assert_eq!(status.state, ws_api::PowerState::Off);
    assert!(status.https.unwrap().until.is_some());
    // Its own port is plain HTTP as before.
    assert!(service.get("/api/status").unwrap().0.contains("200 ok"));
}

#[test]
fn without_a_public_name_there_is_only_the_page_as_before() {
    let root = Root::new("plain");
    let mut service = root.start();
    let status = service.until(|s| s.engine.pictures > 0);
    assert_eq!(status.https, None);
    assert!(!root.path.join("tls").exists());
    let log = log_of(&root.path);
    assert!(!log.contains(OPEN) && !log.contains("HTTPS"), "{log}");
}

/// SongPlayer and wall-bridge have pages of their own on the same computer, and one of them may have
/// been there first.
#[test]
fn the_public_port_is_shared_with_the_other_programs_of_the_computer() {
    const OTHER: &str = "player.example.com";
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let site = Site::new("https-shared");
    let open = || {
        let (send, told) = std::sync::mpsc::channel();
        let _in = runtime.enter();
        let address = (std::net::Ipv4Addr::UNSPECIFIED, site.port).into();
        let tell = move |why| drop(send.send(why));
        let other = Shared::open(address, vec![OTHER.into()], |_, _| true, tell);
        // Why it has no port yet can come first.
        while told.recv_timeout(PATIENCE).unwrap().is_some() {}
        other
    };
    let first = open();
    let mut service = site.root.start();
    service.until(|s| {
        let https = s.https.as_ref().unwrap();
        https.until.is_some() && https.error.is_none()
    });
    logged(
        &site.root.path,
        "another program has the port and passes the visitors on",
    );
    assert_eq!(site.ask("GET", "/", NAME, "").0, 200);

    // It ends, and the service has the port, with the same certificate as before.
    drop(first);
    logged(&site.root.path, OPEN);
    assert_eq!(site.ask("GET", "/", NAME, "").0, 200);

    // It is back, and whoever asks for its name is not shown our page.
    let mut second = open();
    let asks = std::thread::scope(|threads| {
        threads.spawn(|| {
            let mut visitor = site.connect_to(OTHER);
            let _ = visitor.conn.complete_io(&mut visitor.sock);
        });
        runtime.block_on(async {
            let came = tokio::time::timeout(PATIENCE, second.accept()).await;
            came.expect("the visitor of the other program").from
        })
    });
    assert!(asks.ip().is_loopback());
    assert_eq!(site.ask("GET", "/", NAME, "").0, 200);
}

#[test]
fn a_public_port_that_is_taken_keeps_nothing_else_away() {
    let site = Site::new("https-taken");
    let _other = TcpListener::bind(("0.0.0.0", site.port)).unwrap();
    let mut service = site.root.start();
    let status = service.until(|s| {
        let told = s.https.as_ref().and_then(|https| https.error.as_ref());
        s.engine.pictures > 0 && told.is_some()
    });
    let error = status.https.unwrap().error.unwrap();
    let expected = format!("the page is not served over HTTPS, port {}: ", site.port);
    assert!(error.starts_with(&expected), "{error}");
}

#[test]
fn the_token_is_kept_from_the_standard_input_and_never_shown() {
    let root = Root::new("token");
    let keep = |token: &str| {
        let mut child = Command::new(PROGRAM)
            .args(["cloudflare-token", "--root", root.path.to_str().unwrap()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(token.as_bytes()).unwrap();
        drop(input);
        let done = child.wait_with_output().unwrap();
        let told = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        (done.status.success(), told)
    };
    let kept = || Store::new(&root.path.join("tls")).token().unwrap();
    // Nothing that looks like a real one.
    let (wrong, good) = ("w".repeat(5), "t".repeat(24));
    let (success, told) = keep(&wrong);
    assert!(
        !success && told.contains("20 to 256") && !told.contains(&wrong),
        "{told}"
    );
    assert_eq!(kept(), None);
    let (success, told) = keep(&format!("{good}\n"));
    assert_eq!((success, told.trim_end()), (true, "the token is kept"));
    let token = Token::read(good.as_bytes()).unwrap();
    assert_eq!(kept(), Some(token));
}
