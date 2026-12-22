//! What every question over HTTP has in common.

use std::time::Duration;

/// A client that waits this long for a whole answer.
///
/// It takes a new connection for every question. The programs of the site close one that was
/// silent for a while, and a question that meets the closing would get no answer.
pub(crate) fn client(patience: Duration) -> Result<reqwest::Client, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .pool_max_idle_per_host(0)
        .timeout(patience);
    client.build().map_err(|e| reason(&e))
}

/// With what is behind it: the first level says only that a request failed.
pub(crate) fn reason(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        text = format!("{text}: {error}");
        source = error.source();
    }
    text
}
