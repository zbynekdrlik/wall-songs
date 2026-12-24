//! A background while somebody looks at it on the page: the same drawing as for the wall, small
//! and from its start.

use crate::films::Known;
use std::sync::mpsc::{Receiver, sync_channel};
use ws_engine::{GpuError, Laid, Lit, Mixer, Sheet, Still};
use ws_loops::{Film, Picture};
use ws_model::Loop;

/// So many pictures of a loop are read ahead.
const AHEAD: usize = 3;

/// A loop, with its pictures as they come from the disk.
struct Hung<'a> {
    sheet: Sheet,
    lit: &'a Loop,
    /// `None` when it is the one before.
    pictures: Receiver<Result<Option<Picture>, String>>,
}

pub struct Backcloth<'a> {
    mixer: &'a Mixer,
    loops: Vec<Hung<'a>>,
    /// The loops that are missing in it, as on the wall.
    pub notes: Vec<String>,
}

impl<'a> Backcloth<'a> {
    /// Opens the loops for pictures at these times. Each is read on a thread of its own: most of
    /// the time goes to the disk and the unpacking.
    pub fn new(
        mixer: &'a Mixer,
        known: &Known,
        loops: &'a [Loop],
        seconds: &[f64],
    ) -> std::io::Result<Backcloth<'a>> {
        let mut cloth = Backcloth {
            mixer,
            loops: Vec::new(),
            notes: Vec::new(),
        };
        for lit in loops {
            let film = match known.find(&lit.file) {
                Some(path) => Film::open(path),
                None => Err(format!("{}: it is not in the folders", lit.file)),
            };
            let film = match film {
                Ok(film) => film,
                Err(why) => {
                    cloth.notes.push(why);
                    continue;
                }
            };
            let facts = film.facts();
            let numbers = seconds.iter().map(|at| facts.number(*at)).collect();
            cloth.loops.push(Hung {
                sheet: mixer.sheet(facts),
                lit,
                pictures: read(film, numbers)?,
            });
        }
        Ok(cloth)
    }

    /// The picture for the next of the times. A picture of a loop that cannot be read leaves the
    /// one before.
    pub fn drawn(&mut self) -> Result<Still, GpuError> {
        for hung in &self.loops {
            match hung.pictures.recv() {
                Ok(Ok(Some(picture))) => self.mixer.put(&hung.sheet, &picture),
                Ok(Err(why)) => {
                    let note = format!("{}: {why}", hung.lit.file);
                    if !self.notes.contains(&note) {
                        self.notes.push(note);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
            }
        }
        let lit = self.loops.iter().map(|hung| Lit {
            sheet: &hung.sheet,
            over: hung.lit.over,
            strength: hung.lit.strength,
        });
        let laid = Laid {
            loops: lit.collect(),
            there: 1.0,
        };
        self.mixer.still(&[laid])
    }
}

/// Reads these pictures one after the other. It ends when nobody wants them any more.
fn read(
    mut film: Film,
    numbers: Vec<u64>,
) -> std::io::Result<Receiver<Result<Option<Picture>, String>>> {
    let (give, pictures) = sync_channel(AHEAD);
    let work = move || {
        let mut before = None;
        for number in numbers {
            let one = if before == Some(number) {
                Ok(None)
            } else {
                let mut picture = Picture::default();
                film.read(number, &mut picture).map(|()| Some(picture))
            };
            before = Some(number);
            if give.send(one).is_err() {
                return;
            }
        }
    };
    std::thread::Builder::new()
        .name("backcloth".into())
        .spawn(work)?;
    Ok(pictures)
}
