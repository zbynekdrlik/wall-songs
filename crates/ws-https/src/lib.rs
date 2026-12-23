//! The page over HTTPS under its public name (zbynekdrlik/wall-songs#18), beside plain HTTP on the
//! port of the service. Let's Encrypt gives the certificate, by a record that only the owner of
//! the name can write (DNS-01, at Cloudflare), so it works in a network that nobody reaches from
//! outside.
//!
//! [`serve`] is all that the service needs. The [`door`] listens and shows the certificate, the
//! [`keeper`] gets the next one in time. Neither ends because of the other or because of an error,
//! and an old certificate is shown until a new one is there.
//!
//! The code follows fohmixer's (`acme.rs`, `tls.rs`, `cloudflare.rs`), which has kept its own name
//! this way since zbynekdrlik/fohmixer#17.

mod acme;
mod certificate;
mod cloudflare;
mod door;
mod http;
mod keeper;
mod sealed;
mod state;
mod store;
#[cfg(test)]
mod testing;
mod token;

pub use certificate::Certificate;
pub use store::Store;
pub use token::Token;

use acme::Acme;
use axum::Router;
use axum_server::Handle;
use keeper::Keeper;
use rustls::crypto::CryptoProvider;
use state::State;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::task::JoinSet;
use ws_api::Https;

/// Serves `web` at `address` under `name` until it is dropped, and tells how that goes whenever it
/// changes.
pub async fn serve(
    store: Store,
    name: String,
    address: SocketAddr,
    web: Router,
    tell: impl Fn(Https) + Send + Sync + 'static,
) -> Infallible {
    let state = Arc::new(State::new(&name, tell));
    let (shown, handle) = (Arc::default(), Handle::new());
    let acme = Acme::new(&name, store.clone());
    let keeper = Keeper::new(acme, store, name, Arc::clone(&shown), Arc::clone(&state));
    // Windows can take ten seconds to check whom it talks to, and the thread waits with it. In a
    // task of its own that holds up neither this one nor whatever the caller does beside it. The
    // set ends the task when this is dropped.
    let mut keeping = JoinSet::new();
    keeping.spawn(keeper.keep());
    door::open(address, &handle, &web, &shown, &state).await
}

/// The cryptography of every connection here. rustls advises against ring since 0.23.48, because it
/// has nothing against the quantum computers of the future. What goes over these connections is
/// worth nothing by then, and ring is what fohmixer uses and what builds for Windows on Linux.
#[allow(deprecated)]
fn provider() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

/// Files take their time: not on the threads of the page.
async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|e| e.to_string())?
}

/// With what is behind it: the first level often says only that a request failed.
fn reason(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text = format!("{text}: {error}");
        source = error.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Folder, NAME};
    use std::sync::{Mutex, mpsc};
    use std::time::Duration;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_keeper_that_hangs_holds_nobody_up() {
        let root = Folder::new("hangs");
        let (hangs, mut hung) = tokio::sync::mpsc::unbounded_channel();
        let (go, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        // The keeper finds no token, and telling that hangs until somebody else has done something.
        let tell = move |https: Https| {
            if https.error.is_some() {
                hangs.send(false).unwrap();
                let went = wait.lock().unwrap().recv_timeout(Duration::from_secs(10));
                hangs.send(went.is_ok()).unwrap();
            }
        };
        let beside = async {
            assert_eq!(hung.recv().await, Some(false));
            go.send(()).unwrap();
            hung.recv().await
        };
        let address = ([127, 0, 0, 1], 0).into();
        let went = tokio::select! {
            never = serve(Store::new(&root.0), NAME.into(), address, Router::new(), tell) => match never {},
            went = beside => went,
        };
        assert_eq!(went, Some(true), "the caller was held up");
    }
}
