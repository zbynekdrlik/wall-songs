//! An NDI source without a picture of its own: it only tells whoever receives it where to take
//! the picture. They take it straight from there, so nothing of it goes through this program, and
//! they go on when it ends.

use crate::error::NdiError;
use ndi_stream::grafton_ndi::routing::{Router, RouterOptions};
use ndi_stream::grafton_ndi::{Ndi, Source};
use ndi_stream::name::{beside, is};
use ndi_stream::ports::Apart;
use ndi_stream::start;
use std::path::Path;

pub struct Route {
    router: Router,
    /// As the network knows it, `COMPUTER (NAME)`.
    own: String,
}

impl Route {
    /// Makes the source `name` that points to the source `to` of this computer. Two programs of
    /// one computer cannot have a source of the same name: the second one gets none. Its receivers
    /// find it at `port` again. The runtime is `library` when given, otherwise the installed one.
    pub fn open(
        name: &str,
        port: u16,
        to: &str,
        library: Option<&Path>,
    ) -> Result<Route, NdiError> {
        let (ndi, _): (Ndi, _) = start(library)?;
        let _apart = Apart::before(port);
        let open = |source| NdiError::Open {
            name: name.into(),
            source,
        };
        let router = Router::new(&ndi, &RouterOptions::new(name)).map_err(open)?;
        let own = router.source().map_err(open)?.name().to_string();
        if !is(&own, name) {
            let name = name.into();
            return Err(NdiError::Taken { name, got: own });
        }
        let mut route = Route { router, own };
        // At once: whoever receives it before gets an empty picture.
        route.point(to)?;
        Ok(route)
    }

    /// The next picture comes from `to`. It need not be there yet.
    pub fn point(&mut self, to: &str) -> Result<(), NdiError> {
        let turn = |source| NdiError::Point {
            name: to.into(),
            source,
        };
        let source = Source::new(beside(&self.own, to)).map_err(turn)?;
        self.router.set_route(&source).map_err(turn)
    }

    /// Ends it so that its receivers look for its name again and find it at another program of this
    /// computer. Without that, as when this program is killed, they keep the source that it pointed
    /// to, and never go back to its own name (measured on #23).
    pub fn end(mut self) -> Result<(), NdiError> {
        let name = self.own.clone();
        let cleared = self.router.clear_route();
        cleared.map_err(|source| NdiError::Point { name, source })
    }

    /// How many programs receive it now.
    pub fn receivers(&self) -> u32 {
        self.router.connection_count().unwrap_or(0)
    }
}
