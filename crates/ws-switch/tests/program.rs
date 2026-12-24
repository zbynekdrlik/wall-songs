//! The real program, beside a service that the test plays.

use futures_util::{SinkExt, StreamExt};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use ws_wire::wall::Told;

struct Switch(Child);

impl Switch {
    fn start(root: &Path) -> Switch {
        let mut program = Command::new(env!("CARGO_BIN_EXE_wall-songs-switch"));
        let program = program.arg("--root").arg(root).stderr(Stdio::piped());
        Switch(program.spawn().unwrap())
    }
}

impl Drop for Switch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn it_does_what_the_service_says_and_a_second_one_ends() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let root = std::env::temp_dir().join(format!("ws-switch-{}", std::process::id()));
    let root = Root(root);
    std::fs::create_dir_all(&root.0).unwrap();
    // A library that is not there: the test makes no sources in the network of the site.
    let config = format!("port = {port}\n[ndi]\nruntime = \"nowhere\"\n[wall]");
    std::fs::write(root.0.join("config.toml"), config).unwrap();
    let mut first = Switch::start(&root.0);
    let test = async {
        let (connection, _) = listener.accept().await.unwrap();
        let mut socket = accept_async(connection).await.unwrap();
        let order = Message::text(r#"{"show":"wall-songs"}"#);
        socket.send(order).await.unwrap();
        loop {
            let message = socket.next().await.unwrap().unwrap();
            let told: Told = serde_json::from_str(message.to_text().unwrap()).unwrap();
            if let Some(error) = told.error {
                assert_eq!(told.shows, None);
                return error;
            }
        }
    };
    let error = tokio::time::timeout(Duration::from_secs(30), test).await;
    let error = error.expect("it says why there are no sources");
    assert!(error.contains("NDI"), "{error}");

    let mut second = Switch::start(&root.0);
    let mut said = String::new();
    let mut errors = second.0.stderr.take().unwrap();
    errors.read_to_string(&mut said).unwrap();
    assert!(
        said.contains("wall-songs-switch is running already"),
        "{said}"
    );
    assert!(
        first.0.try_wait().unwrap().is_none(),
        "the first one goes on"
    );
    let logs = std::fs::read_dir(root.0.join("logs")).unwrap();
    let names: Vec<_> = logs.map(|log| log.unwrap().file_name()).collect();
    let is_ours = |name: &std::ffi::OsString| name.to_string_lossy().starts_with("switch.");
    assert!(!names.is_empty() && names.iter().all(is_ours), "{names:?}");
}
