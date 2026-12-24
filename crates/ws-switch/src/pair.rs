//! The two sources as they are in NDI. Everything about them that needs no NDI is in
//! [`wall`](crate::wall).

use crate::wall::{Names, Points};
use tracing::info;
use ws_ndi::{Apart, Route};

pub struct Pair([Route; 2]);

impl Pair {
    pub fn open(names: &Names, to: &[String; 2]) -> Result<Pair, String> {
        let library = names.runtime.as_deref();
        let _apart = Apart::hold();
        let open = |i: usize| Route::open(&names.wall[i], &to[i], library);
        let pair = open(0).and_then(|texts| Ok(Pair([texts, open(1)?])));
        let pair = pair.map_err(|e| e.to_string())?;
        // After every start they have to be the same.
        info!(ports = ?pair.0.each_ref().map(Route::port), "the sources of the wall are there");
        Ok(pair)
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
