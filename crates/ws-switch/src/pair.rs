//! The two sources as they are in NDI. Everything about them that needs no NDI is in
//! [`wall`](crate::wall).

use crate::wall::{Net, Points};
use ws_ndi::{Route, Seen, Sight};
use ws_wire::wall::Names;

/// Where the receivers find them again after every start. They lie apart, because Linux keeps a
/// port for a minute after its program has ended.
const PORTS: [u16; 2] = [5990, 5995];

/// NDI itself, by the runtime that the names were given with.
#[derive(Default)]
pub struct Ndi(Option<Sight>);

impl Net for Ndi {
    type Source = Route;

    fn here(&mut self, names: &Names) -> Result<Option<Vec<Seen>>, String> {
        let sight = match self.0.take() {
            Some(sight) => sight,
            None => Sight::open(names.runtime.as_deref()).map_err(|e| e.to_string())?,
        };
        self.0.insert(sight).here().map_err(|e| e.to_string())
    }

    fn moves(&mut self, sources: [Option<&Seen>; 2]) -> [Option<bool>; 2] {
        sources.map(|_| None)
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
