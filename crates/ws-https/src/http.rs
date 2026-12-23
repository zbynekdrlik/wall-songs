//! The way to Cloudflare and to Let's Encrypt.

use crate::provider;
use axum::body::HttpBody;
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;

pub type Http<B> = Client<HttpsConnector<HttpConnector>, B>;

/// A client that trusts whom this computer trusts. Plain HTTP is there for the tests: outside of
/// them every address is written in this crate and begins with `https://`.
pub fn client<B: HttpBody<Data: Send> + Send>() -> Result<Http<B>, String> {
    let trusting = HttpsConnectorBuilder::new()
        .with_provider_and_platform_verifier(provider())
        .map_err(|e| format!("nobody can be trusted here: {e}"))?;
    let connector = trusting.https_or_http().enable_http1().build();
    Ok(Client::builder(TokioExecutor::new()).build(connector))
}
