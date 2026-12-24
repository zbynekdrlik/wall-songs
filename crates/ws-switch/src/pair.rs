//! The two sources as they are in NDI. Everything about them that needs no NDI is in
//! [`wall`](crate::wall).

use crate::wall::{Names, Points};
use ws_ndi::{Apart, Route};

/// Where the receivers find them again after every start. They lie apart, because Linux keeps a
/// port for a minute after its program has ended.
const PORTS: [u16; 2] = [5990, 5995];

pub struct Pair([Route; 2]);

impl Pair {
    pub fn open(names: &Names, to: &[String; 2]) -> Result<Pair, String> {
        let library = names.runtime.as_deref();
        let open = |i: usize| {
            let _apart = Apart::before(PORTS[i]);
            Route::open(&names.wall[i], &to[i], library)
        };
        let pair = open(0).and_then(|texts| Ok(Pair([texts, open(1)?])));
        pair.map_err(|e| e.to_string())
    }
}

impl Points for Pair {
    fn point(&mut self, to: &[String; 2]) -> Result<(), String> {
        for (route, to) in self.0.iter_mut().zip(to) {
            route.point(to).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn receivers(&self) -> [u32; 2] {
        self.0.each_ref().map(Route::receivers)
    }
}
