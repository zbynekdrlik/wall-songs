//! The two sources as they are in NDI. Everything about them that needs no NDI is in
//! [`wall`](crate::wall).

use crate::wall::{Net, Points};
use tracing::warn;
use ws_ndi::{Route, Seen, Sight};
use ws_wire::wall::Names;

/// Where the receivers find them again after every start. They lie apart, because Linux keeps a
/// port for a minute after its program has ended.
const PORTS: [u16; 2] = [5990, 5995];

/// NDI itself, by the runtime that the names were given with.
#[derive(Default)]
pub struct Ndi {
    sight: Option<Sight>,
    /// Why it cannot be told whether pictures come.
    blind: Option<String>,
}

impl Net for Ndi {
    type Source = Route;

    fn here(&mut self, names: &Names) -> Result<Option<Vec<Seen>>, String> {
        let sight = match self.sight.take() {
            Some(sight) => sight,
            None => Sight::open(names.runtime.as_deref()).map_err(|e| e.to_string())?,
        };
        self.sight.insert(sight).here().map_err(|e| e.to_string())
    }

    fn moves(
        &mut self,
        sources: [Option<&Seen>; 2],
        ours: [Option<&Seen>; 2],
    ) -> [Option<bool>; 2] {
        let Some(sight) = &mut self.sight else {
            return [None; 2];
        };
        let [texts, background] = sources;
        let moves = sight.moves([texts, background, ours[0], ours[1]]);
        let moves = moves.map(|[texts, background, ..]| [texts, background]);
        let moves = moves.map_err(|e| e.to_string());
        let blind = moves.as_ref().err().cloned();
        if blind != self.blind {
            warn!(error = ?blind, "whether pictures come");
            self.blind = blind;
        }
        moves.unwrap_or_default()
    }

    fn open(&mut self, names: &Names, which: usize, to: &str) -> Result<Route, String> {
        let library = names.runtime.as_deref();
        let route = Route::open(&names.wall[which], PORTS[which], to, library);
        route.map_err(|e| e.to_string())
    }
}

impl Points for Route {
    fn point(&mut self, to: &str) -> Result<(), String> {
        Route::point(self, to).map_err(|e| e.to_string())
    }

    fn end(self) -> Result<(), String> {
        Route::end(self).map_err(|e| e.to_string())
    }

    fn receivers(&self) -> u32 {
        Route::receivers(self)
    }
}
