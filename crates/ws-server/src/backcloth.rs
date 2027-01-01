//! Backgrounds while somebody looks at them on the page: the same drawing as for the wall, small.

use crate::films::{CANVAS, Known};
use crate::show;
use film_source::{Film, Picture};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, sync_channel};
use ws_engine::{GpuError, Laid, Lit, Mixer, Sheet, Source, Still};
use ws_model::{Colours, Flow, Light, Sound, What};

/// So many pictures of a loop are read ahead.
const AHEAD: usize = 3;

/// What the drawings follow, beside the sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub bpm: f64,
    pub colours: Colours,
}

/// A background, and when it comes over the one before. The seconds are those of the pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct Hung<'a> {
    pub lights: Cow<'a, [Light]>,
    pub calm: bool,
    pub comes: f64,
    /// So many seconds later it is all there.
    pub fade: f64,
    /// How far its drawings have come, and at which second.
    pub flow: Flow,
    pub since: f64,
}

impl<'a> Hung<'a> {
    /// One that is there from the start.
    pub fn alone(lights: &'a [Light]) -> Hung<'a> {
        Hung {
            lights: lights.into(),
            calm: false,
            comes: 0.0,
            fade: 0.0,
            flow: Flow::default(),
            since: 0.0,
        }
    }

    pub fn has_loops(&self) -> bool {
        self.lights.iter().any(|light| light.file().is_some())
    }

    /// How much of it is there.
    pub fn there(&self, at: f64) -> f64 {
        let after = at - self.comes;
        if after < 0.0 {
            return 0.0;
        }
        // Without a fade this is no number in the first moment, and `min` leaves that out.
        (after / self.fade).min(1.0)
    }
}

/// Which of them can be seen at a time: from the last one on that is all there.
pub fn seen(hung: &[Hung], at: f64) -> std::ops::Range<usize> {
    let begun = hung.iter().take_while(|one| one.comes <= at).count();
    let whole = hung[..begun].iter().rposition(|one| one.there(at) >= 1.0);
    whole.unwrap_or(0)..begun
}

/// A loop, with its pictures as they come from the disk.
struct Loop {
    sheet: Sheet,
    /// `None` when it is the one before.
    pictures: Receiver<Result<Option<Picture>, String>>,
}

pub struct Backcloth<'a> {
    mixer: &'a Mixer,
    band: Band,
    hung: Vec<Hung<'a>>,
    /// By the names that the backgrounds have for them.
    loops: BTreeMap<String, Loop>,
    /// The times that are still to come.
    seconds: std::slice::Iter<'a, f64>,
    before: f64,
    /// The loops that are missing in it, as on the wall.
    pub notes: Vec<String>,
}

impl<'a> Backcloth<'a> {
    /// Opens the loops for pictures at these times. Each is read on a thread of its own: most of
    /// the time goes to the disk and the unpacking.
    pub fn new(
        mixer: &'a Mixer,
        known: &Known,
        hung: Vec<Hung<'a>>,
        seconds: &'a [f64],
        band: Band,
    ) -> std::io::Result<Backcloth<'a>> {
        // Two backgrounds that are seen at once can have the same loop.
        let mut wanted: BTreeMap<String, BTreeMap<usize, f64>> = BTreeMap::new();
        for (place, at) in seconds.iter().enumerate() {
            let lights = hung[seen(&hung, *at)].iter().flat_map(|one| &*one.lights);
            for name in lights.filter_map(Light::file) {
                wanted.entry(name.into()).or_default().insert(place, *at);
            }
        }
        let (mut loops, mut notes) = (BTreeMap::new(), Vec::new());
        for (name, times) in wanted {
            let film = match known.find(&name) {
                Some(path) => Film::open(path, CANVAS),
                None => Err(format!("{name}: it is not in the folders")),
            };
            let film = match film {
                Ok(film) => film,
                Err(why) => {
                    notes.push(why);
                    continue;
                }
            };
            let facts = film.facts();
            let numbers = times.values().map(|at| facts.number(*at)).collect();
            let one = Loop {
                sheet: mixer.sheet(facts),
                pictures: read(film, numbers)?,
            };
            loops.insert(name, one);
        }
        Ok(Backcloth {
            mixer,
            band,
            hung,
            loops,
            seconds: seconds.iter(),
            before: 0.0,
            notes,
        })
    }

    /// The picture for the next of the times, with what is heard then. Without a sound the
    /// drawings follow a made-up drum, as the letters do. A picture of a loop that cannot be read
    /// leaves the one before.
    pub fn drawn(&mut self, sound: Option<Sound>) -> Result<Still, GpuError> {
        let at = self.seconds.next().copied().unwrap_or(self.before);
        self.before = at;
        let seen = seen(&self.hung, at);
        let lights = self.hung[seen.clone()].iter().flat_map(|one| &*one.lights);
        let mut names: Vec<&str> = lights.filter_map(Light::file).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let Some(one) = self.loops.get(name) else {
                continue;
            };
            match one.pictures.recv() {
                Ok(Ok(Some(picture))) => self.mixer.put(&one.sheet, &picture),
                Ok(Err(why)) => {
                    let note = format!("{name}: {why}");
                    if !self.notes.contains(&note) {
                        self.notes.push(note);
                    }
                }
                Ok(Ok(None)) | Err(_) => {}
            }
        }
        let sound = sound.unwrap_or_else(|| show::pulse(at, self.band.bpm));
        let loops = &self.loops;
        let lit = |light: &Light| {
            let from = match &light.what {
                What::Live(drawing) => Source::Live(*drawing),
                What::File(name) => Source::Sheet(&loops.get(name.as_str())?.sheet),
            };
            Some(Lit {
                from,
                over: light.over,
                strength: light.strength,
                pulse: light.pulse,
            })
        };
        let laid = self.hung[seen].iter_mut().map(|one| {
            one.flow.go_on(at - one.since, self.band.bpm, &sound);
            one.since = at;
            Laid {
                loops: one.lights.iter().filter_map(lit).collect(),
                there: one.there(at) as f32,
                colours: self.band.colours,
                way: one.flow.way(),
                calm: one.calm,
            }
        });
        let laid = laid.collect::<Vec<_>>();
        self.mixer.still(&laid, &sound)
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
    use film_source::Kind;
    use film_source::write::{self, alike, plain};
    use ws_model::{Colour, Drawing, Over};

    const BAND: Band = Band {
        bpm: 120.0,
        colours: Colours {
            light: Colour { r: 0, g: 0, b: 255 },
            second: Colour { r: 0, g: 0, b: 255 },
            letters: Colour { r: 0, g: 0, b: 255 },
        },
    };

    fn hung(lights: &[Light]) -> Vec<Hung<'_>> {
        vec![Hung::alone(lights)]
    }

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
            let mut cloth = Backcloth::new(&mixer, &known, hung(&lights), seconds, band).unwrap();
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
        let mut cloth = Backcloth::new(&mixer, &known, hung(&lights), &seconds, BAND).unwrap();
        let mut expected = Flow::default();
        for (at, passed) in [(0.0, 0.0), (0.1, 0.1), (0.35, 0.25), (1.25, 0.9)] {
            cloth.drawn(None).unwrap();
            expected.go_on(passed, BAND.bpm, &show::pulse(at, BAND.bpm));
            assert!(
                (cloth.hung[0].flow.way() - expected.way()).abs() < 1e-9,
                "at {at}"
            );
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
            let mut cloth = Backcloth::new(&mixer, &known, hung(&lights), &seconds, BAND).unwrap();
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
        let mut cloth = Backcloth::new(&mixer, &known, hung(&loops), &seconds, BAND).unwrap();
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

    #[test]
    fn a_background_comes_over_those_that_are_still_seen() {
        let lights = [];
        let one = |comes, fade| Hung {
            comes,
            fade,
            ..Hung::alone(&lights)
        };
        let slow = one(4.0, 2.0);
        assert_eq!(
            [3.9, 4.0, 5.0, 6.0, 9.0].map(|at| slow.there(at)),
            [0.0, 0.0, 0.5, 1.0, 1.0]
        );
        assert_eq!([3.9, 4.0].map(|at| one(4.0, 0.0).there(at)), [0.0, 1.0]);
        let all = [one(1.0, 2.0), slow, one(5.0, 2.0), one(20.0, 0.0)];
        let expected = [
            (0.9, 0..0),
            (1.0, 0..1),
            (3.9, 0..1),
            (4.0, 0..2),
            (5.0, 0..3),
            (6.0, 1..3),
            (7.0, 2..3),
            (20.0, 3..4),
        ];
        for (at, expected) in expected {
            assert_eq!(seen(&all, at), expected, "at {at}");
        }
    }

    #[test]
    fn a_loop_of_two_backgrounds_is_read_once_for_both() {
        let folder = Folder::new("backcloth-two");
        // The first picture is red, the second one green, the third one blue.
        crate::testing::film(&folder.0.join("a.mov"), [16, 16], &[0xf800, 0x07e0, 0x001f]);
        crate::testing::film(&folder.0.join("b.mov"), [16, 16], &[0xffff]);
        let known = Known::read(std::slice::from_ref(&folder.0));
        let light = |name: &str, strength| Light {
            what: What::File(name.into()),
            over: Over::Add,
            strength,
            pulse: 0.0,
        };
        let (first, both) = (
            [light("a.mov", 1.0)],
            [light("a.mov", 0.5), light("b.mov", 0.2)],
        );
        let hung = |comes| {
            let second = Hung {
                comes,
                fade: 0.08,
                ..Hung::alone(&both)
            };
            vec![Hung::alone(&first), second]
        };
        let mixer = Mixer::new(16, 16).unwrap();
        let film = |comes, seconds: &[f64]| {
            let mut cloth = Backcloth::new(&mixer, &known, hung(comes), seconds, BAND).unwrap();
            let pictures = seconds
                .iter()
                .map(|_| cloth.drawn(None).unwrap().pixel(8, 8));
            pictures.collect::<Vec<_>>()
        };
        // Half of the second one is there, and then all of it.
        let seconds = [0.0, 0.04, 0.08];
        let near = |is: [u8; 4], expected: [u8; 4]| {
            let far = is.iter().zip(expected).all(|(is, it)| is.abs_diff(it) <= 2);
            assert!(far, "{is:?} is not {expected:?}");
        };
        let seen = film(0.0, &seconds);
        near(seen[0], [255, 0, 0, 255]);
        near(seen[1], [26, 217, 26, 255]);
        near(seen[2], [51, 51, 179, 255]);
        // The same moment twice is the same picture twice.
        let again = film(9.0, &[0.04, 0.04, 0.08]);
        near(again[1], [0, 255, 0, 255]);
        near(again[2], [0, 0, 255, 255]);
    }
}
