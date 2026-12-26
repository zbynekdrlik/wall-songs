//! A background while somebody looks at it on the page: the same drawing as for the wall, small
//! and from its start.

use crate::films::Known;
use crate::show;
use std::sync::mpsc::{Receiver, sync_channel};
use ws_engine::{GpuError, Laid, Lit, Mixer, Sheet, Source, Still};
use ws_loops::{Film, Picture};
use ws_model::{Colours, Drawing, Flow, Light, Sound, What};

/// So many pictures of a loop are read ahead.
const AHEAD: usize = 3;

/// What the drawings follow, beside the sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub bpm: f64,
    pub colours: Colours,
}

/// A light of the background.
struct Hung<'a> {
    from: From<'a>,
    light: &'a Light,
}

enum From<'a> {
    Live(Drawing),
    /// A loop, with its pictures as they come from the disk.
    File {
        name: &'a str,
        sheet: Sheet,
        /// `None` when it is the one before.
        pictures: Receiver<Result<Option<Picture>, String>>,
    },
}

pub struct Backcloth<'a> {
    mixer: &'a Mixer,
    band: Band,
    lights: Vec<Hung<'a>>,
    /// The times that are still to come.
    seconds: std::slice::Iter<'a, f64>,
    /// The time of the last picture, and how far the drawings had come.
    before: f64,
    flow: Flow,
    /// The loops that are missing in it, as on the wall.
    pub notes: Vec<String>,
}

impl<'a> Backcloth<'a> {
    /// Opens the loops for pictures at these times. Each is read on a thread of its own: most of
    /// the time goes to the disk and the unpacking.
    pub fn new(
        mixer: &'a Mixer,
        known: &Known,
        lights: &'a [Light],
        seconds: &'a [f64],
        band: Band,
    ) -> std::io::Result<Backcloth<'a>> {
        let mut cloth = Backcloth {
            mixer,
            band,
            lights: Vec::new(),
            seconds: seconds.iter(),
            before: 0.0,
            flow: Flow::default(),
            notes: Vec::new(),
        };
        for light in lights {
            let name = match &light.what {
                What::File(name) => name,
                What::Live(drawing) => {
                    let from = From::Live(*drawing);
                    cloth.lights.push(Hung { from, light });
                    continue;
                }
            };
            let film = match known.find(name) {
                Some(path) => Film::open(path),
                None => Err(format!("{name}: it is not in the folders")),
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
            let from = From::File {
                name,
                sheet: mixer.sheet(facts),
                pictures: read(film, numbers)?,
            };
            cloth.lights.push(Hung { from, light });
        }
        Ok(cloth)
    }

    /// The picture for the next of the times, with what is heard then. Without a sound the
    /// drawings follow a made-up drum, as the letters do. A picture of a loop that cannot be read
    /// leaves the one before.
    pub fn drawn(&mut self, sound: Option<Sound>) -> Result<Still, GpuError> {
        for hung in &self.lights {
            let From::File {
                name,
                sheet,
                pictures,
            } = &hung.from
            else {
                continue;
            };
            match pictures.recv() {
                Ok(Ok(Some(picture))) => self.mixer.put(sheet, &picture),
                Ok(Err(why)) => {
                    let note = format!("{name}: {why}");
                    if !self.notes.contains(&note) {
                        self.notes.push(note);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
            }
        }
        let lit = self.lights.iter().map(|hung| Lit {
            from: match &hung.from {
                From::Live(drawing) => Source::Live(*drawing),
                From::File { sheet, .. } => Source::Sheet(sheet),
            },
            over: hung.light.over,
            strength: hung.light.strength,
            pulse: hung.light.pulse,
        });
        let loops = lit.collect();
        let at = self.seconds.next().copied().unwrap_or(self.before);
        let sound = sound.unwrap_or_else(|| show::pulse(at, self.band.bpm));
        self.flow.go_on(at - self.before, self.band.bpm, &sound);
        self.before = at;
        let laid = Laid {
            loops,
            there: 1.0,
            colours: self.band.colours,
            way: self.flow.way(),
        };
        self.mixer.still(&[laid], &sound)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use ws_loops::Kind;
    use ws_loops::write::{self, alike, plain};
    use ws_model::{Colour, Over};

    const BAND: Band = Band {
        bpm: 120.0,
        colours: Colours {
            light: Colour { r: 0, g: 0, b: 255 },
            second: Colour { r: 0, g: 0, b: 255 },
            letters: Colour { r: 0, g: 0, b: 255 },
        },
    };

    #[test]
    fn a_drawing_goes_on_by_the_times_with_the_made_up_drum() {
        let mixer = Mixer::new(64, 36).unwrap();
        let known = Known::read(&[]);
        let lights = [Light {
            what: What::Live(Drawing::Rings),
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        }];
        let film = |seconds: &[f64], band| {
            let mut cloth = Backcloth::new(&mixer, &known, &lights, seconds, band).unwrap();
            let pictures = seconds.iter().map(|_| cloth.drawn(None).unwrap());
            pictures.collect::<Vec<_>>()
        };
        let seconds = [0.0, 0.1, 0.35, 1.25];
        let slow = film(&seconds, BAND);
        let [first, _, third, _] = &slow[..] else {
            panic!("{}", slow.len());
        };
        assert!(first != third);
        let light = |still: &Still| still.rgba.iter().map(|part| u64::from(*part)).sum::<u64>();
        // The drum is on the beat, and all the light is blue.
        assert!(light(&slow[1]) > light(first));
        assert_eq!(slow[1].pixel(32, 18)[..2], [0, 0]);
        let twice = Band { bpm: 240.0, ..BAND };
        assert!(film(&seconds, twice)[3] != slow[3]);
        assert!(film(&seconds, BAND) == slow);
        // A drawing goes on by the time between two pictures, whatever that is.
        let mut cloth = Backcloth::new(&mixer, &known, &lights, &seconds, BAND).unwrap();
        let mut expected = Flow::default();
        for (at, passed) in [(0.0, 0.0), (0.1, 0.1), (0.35, 0.25), (1.25, 0.9)] {
            cloth.drawn(None).unwrap();
            expected.go_on(passed, BAND.bpm, &show::pulse(at, BAND.bpm));
            assert!((cloth.flow.way() - expected.way()).abs() < 1e-9, "at {at}");
        }
    }

    #[test]
    fn a_drawing_follows_the_sound_that_was_heard() {
        let mixer = Mixer::new(64, 36).unwrap();
        let known = Known::read(&[]);
        let lights = [Light {
            what: What::Live(Drawing::Rings),
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        }];
        let film = |sound: &dyn Fn(f64) -> Option<Sound>| {
            let seconds = [0.0, 0.1, 0.35, 1.25];
            let mut cloth = Backcloth::new(&mixer, &known, &lights, &seconds, BAND).unwrap();
            let pictures = seconds.map(|at| cloth.drawn(sound(at)).unwrap());
            pictures.to_vec()
        };
        let made_up = film(&|_| None);
        assert!(film(&|at| Some(show::pulse(at, BAND.bpm))) == made_up);
        let silent = film(&|_| Some(Sound::SILENCE));
        assert!(silent[1] != made_up[1] && silent[3] != made_up[3]);
    }

    #[test]
    fn a_picture_that_cannot_be_read_leaves_the_one_before_and_is_told_once() {
        let folder = Folder::new("backcloth");
        let red = plain(Kind::Bc1, &alike([16, 16], 0xf800));
        let film = write::Loop {
            size: [16, 16],
            rate: 10,
            pictures: vec![red.clone(), vec![0; 20], vec![0; 20], red],
        };
        film.save(&folder.0.join("red.mov")).unwrap();
        let known = Known::read(std::slice::from_ref(&folder.0));
        let loops = [Light {
            what: What::File("red.mov".into()),
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        }];
        let mixer = Mixer::new(16, 16).unwrap();
        // The second picture comes twice: at another time, and again when the loop goes round.
        let seconds = [0.05, 0.15, 0.25, 0.55, 0.75];
        let mut cloth = Backcloth::new(&mixer, &known, &loops, &seconds, BAND).unwrap();
        for _ in seconds {
            let still = cloth.drawn(None).unwrap();
            assert_eq!(still.pixel(8, 8), [255, 0, 0, 255]);
        }
        let path = folder.0.join("red.mov");
        assert!(cloth.notes[0].starts_with("red.mov: "), "{path:?}");
        let [one, two] = &cloth.notes[..] else {
            panic!("{:?}", cloth.notes);
        };
        assert!(one.contains("picture 1 ") && two.contains("picture 2 "));
    }
}
