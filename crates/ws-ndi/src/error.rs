//! What can go wrong with the sources of others.

use ndi_stream::grafton_ndi;

#[derive(Debug, thiserror::Error)]
pub enum NdiError {
    #[error(transparent)]
    Start(#[from] ndi_stream::NdiError),
    #[error("the NDI source {name:?} cannot be opened: {source}")]
    Open {
        name: String,
        source: grafton_ndi::Error,
    },
    #[error("NDI calls the source {got:?} and not {name:?}: another program has that name")]
    Taken { name: String, got: String },
    #[error("the NDI source {name:?} cannot be pointed to: {source}")]
    Point {
        name: String,
        source: grafton_ndi::Error,
    },
    #[error("NDI does not say which sources there are: {0}")]
    Look(#[source] grafton_ndi::Error),
    #[error("nothing can listen whether pictures come: {0}")]
    Thread(#[source] std::io::Error),
}
