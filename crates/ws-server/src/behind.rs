//! What is behind the texts: the loops and drawings of the song that is on, in a stream of their
//! own. The engine only says what is asked for and what it hears ([`Asker`]); everything else happens on the thread here,
//! with a graphics card of its own, so nothing that goes wrong with a loop reaches the texts.

use crate::board::Board;
use crate::config::Config;
use crate::engine::{Counts, Running};
use crate::films::{self, CANVAS, Films, Known};
use crate::library::Index;
use crate::output::{self, Job};
use crate::pace::{Every, Pace};
use film_source::{Player, is_photo};
use ndi_stream::Refused;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tracing::{info, warn};
use ws_api::EngineState;
use ws_engine::{Laid, Lit, Mixer, Sheet, Source};
use ws_model::{Background, Calm, Colours, Flow, Light, Over, Sound, What};
use ws_sound::later;

/// How often the counters go to the board.
const REPORT: Duration = Duration::from_secs(1);
/// A loop that cannot be opened is tried again: it may be just being copied there.
const AGAIN: Duration = Duration::from_secs(5);
/// The first background of a song is there after this time: too short to wait for it, and not a
/// flash.
pub const BEGINS: Duration = Duration::from_millis(333);
/// Beats a minute while nobody knows them.
pub const UNKNOWN_TEMPO: f64 = 120.0;

/// A background, by the number of its song and its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Behind {
    pub song: u16,
    pub number: u16,
}

/// What is to be behind the texts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// Nothing until somebody asks for a background.
    on: Option<Behind>,
    /// The one that was asked for last, when its song does not have it.
    lacks: Option<Behind>,
    /// All those of the song, to be ready.
    song: Arc<[Background]>,
    /// Those of its drawings.
    colours: Colours,
    /// How long it takes the place of the one before.
    fade: Duration,
    /// Its song is over or got quiet.
    calm: Option<Calm>,
    black: bool,
}

impl Asked {
    /// The fade is told in beats, so it needs the tempo of the song.
    pub fn new(on: Option<Behind>, index: &Index, bpm: f64) -> Asked {
        let song = on.and_then(|on| index.songs.get(&on.song));
        let beats = index.background_fade * 60.0 / bpm;
        Asked {
            on,
            lacks: None,
            song: song
                .map(|song| song.backgrounds.clone())
                .unwrap_or_default(),
            colours: song.map(|song| song.colours).unwrap_or_default(),
            fade: Duration::try_from_secs_f64(beats).unwrap_or_default(),
            calm: None,
            black: false,
        }
    }

    pub fn black(self, black: bool) -> Asked {
        Asked { black, ..self }
    }

    pub fn lacks(self, lacks: Option<Behind>) -> Asked {
        Asked { lacks, ..self }
    }

    /// The same background when it begins its song: the beats of the usual change are a time in
    /// which nothing of the song is seen.
    pub fn at_once(self) -> Asked {
        Asked {
            fade: self.fade.min(BEGINS),
            ..self
        }
    }

    /// The same background when it is calm.
    pub fn calm(self, calm: Calm) -> Asked {
        Asked {
            fade: Duration::try_from_secs_f64(calm.seconds).unwrap_or_default(),
            calm: Some(calm),
            ..self
        }
    }

    /// Which one is asked for, whether the song has it or not.
    pub fn on(&self) -> Option<Behind> {
        self.on
    }

    pub fn is_calm(&self) -> bool {
        self.calm.is_some()
    }

    /// How long it takes the place of the one before.
    pub fn fade(&self) -> Duration {
        self.fade
    }

    /// The colour scene of the lights that goes with it.
    pub fn scene(&self) -> Option<&str> {
        self.background()?.lights.as_deref()
    }

    /// The background that is asked for, if the song has it.
    fn background(&self) -> Option<&Background> {
        let on = self.on?;
        self.song.iter().find(|one| one.number == on.number)
    }

    /// Its lights as they are to be seen.
    fn lights(&self) -> Cow<'_, [Light]> {
        let lights = self.background().map_or(&[][..], |one| &one.loops);
        match &self.calm {
            Some(calm) => calm.lights(lights, |file| is_photo(file.as_ref())).into(),
            None => lights.into(),
        }
    }
}

/// What the drawings follow, as the engine heard it for its last picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    pub at: Instant,
    pub sound: Sound,
    pub bpm: f64,
}

/// The engine's side.
#[derive(Clone, Default)]
pub struct Asker(Arc<Mutex<(Asked, Option<Heard>)>>);

impl Asker {
    pub fn ask(&self, asked: Asked, heard: Heard) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = (asked, Some(heard));
    }

    fn asked(&self) -> (Asked, Option<Heard>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Everything that runs for the backgrounds. It ends when this is dropped.
pub struct Backdrop {
    _drawing: Running,
    _films: Running,
}

/// Starts the second stream; `None` when the configuration has no folders for it. `films` learns
/// what is in them.
pub fn start(
    root: &Path,
    config: &Config,
    board: &Arc<Board>,
    films: Films,
) -> std::io::Result<Option<(Asker, Backdrop)>> {
    let folders = &config.backgrounds.folders;
    if folders.is_empty() {
        return Ok(None);
    }
    let folders = folders.iter().map(|folder| root.join(folder)).collect();
    let looking = films::start(folders, films.clone())?;
    let asker = Asker::default();
    let (asked, config) = (asker.clone(), config.clone());
    let (desk, board) = (board.clone(), board.clone());
    let work = move |stop: &AtomicBool| {
        board.backgrounds_starting();
        run(&config, &board, &films, &asked, stop)
    };
    let drawing = Running::start("backgrounds", work, move |e| desk.backgrounds_failed(e))?;
    let backdrop = Backdrop {
        _drawing: drawing,
        _films: looking,
    };
    Ok(Some((asker, backdrop)))
}

fn run(
    config: &Config,
    board: &Arc<Board>,
    films: &Films,
    asker: &Asker,
    stop: &AtomicBool,
) -> Result<(), String> {
    let heart = board.guard.heart("the drawing of the backgrounds");
    let mixer = Mixer::new(config.width, config.height).map_err(|e| e.to_string())?;
    let (name, over_spout) = (&config.backgrounds.name, config.background_over_spout());
    let output = output::open(name, over_spout, config, &board.behind)?;
    info!(adapter = mixer.adapter(), "backgrounds ready");
    board.backgrounds(|told| {
        told.state = EngineState::Drawing;
        told.error = None;
    });
    let mut stage = Stage::default();
    let start = Instant::now();
    let mut pace = Pace::new(config.fps, start);
    let mut report = Every::new(REPORT, start);
    let mut counts = Counts::default();
    let mut before = Duration::ZERO;
    let mut told = None;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(pace.next().saturating_duration_since(Instant::now()));
        let woke = Instant::now();
        let due = pace.take(woke);
        let (asked, heard) = asker.asked();
        let known = films.known();
        let time = due.at.saturating_sub(before);
        stage.go_on(&asked, time, known.as_deref(), &mixer);
        let sound = stage.hear(heard.as_ref(), due.instant, time);
        before = due.at;
        let laid = if asked.black {
            Vec::new()
        } else {
            stage.laid()
        };
        let drawn = mixer.draw(&laid, &sound).map_err(|e| e.to_string())?;
        let job = drawn.map(|drawn| Job {
            drawn,
            due: due.instant,
        });
        let taken = match job.map(|job| output.offer(job)) {
            Some(Ok(())) => true,
            None | Some(Err(Refused::Full(_))) => false,
            Some(Err(Refused::Ended(_))) => {
                let reason = board.behind.told().error;
                return Err(reason.unwrap_or_else(|| "the output ended".into()));
            }
        };
        counts.add(&due, taken);
        if report.due(woke) || told.as_ref() != Some(&asked) {
            let notes = stage.notes(&asked, known.as_deref());
            let missed = stage.missed();
            board.backgrounds(|told| {
                log_notes(&told.notes, &notes);
                told.notes = notes;
                told.song = asked.on.map(|on| on.song);
                told.number = asked.on.map(|on| on.number);
                told.loops = stage.names();
                told.pictures = counts.pictures;
                (told.late, told.dropped) = (counts.late, counts.dropped);
                told.missed = missed;
            });
            told = Some(asked);
        }
        heart.beat();
    }
    info!("backgrounds stopped");
    Ok(())
}

fn log_notes(before: &[String], notes: &[String]) {
    if before != notes {
        for note in notes {
            warn!(note, "a background");
        }
    }
}

/// A loop that is ready or plays.
struct One {
    player: Result<Player, String>,
    /// The picture that is on, and the one before it.
    sheets: Option<[Sheet; 2]>,
    /// So many of its pictures were put on the graphics card, at most two count.
    seen: usize,
    /// How much of the time of its picture has passed.
    passed: f32,
    /// How much of it was played. It goes on from there when it comes again.
    seconds: f64,
    since: Instant,
}

impl One {
    fn open(name: &str, known: &Known) -> One {
        let path = known.find(name);
        let player = path.ok_or_else(|| "nie je v priečinkoch s pozadiami".into());
        One {
            player: player.and_then(|path| Player::open(path, CANVAS)),
            sheets: None,
            seen: 0,
            passed: 0.0,
            seconds: 0.0,
            since: Instant::now(),
        }
    }

    /// Why nothing of it can be seen.
    fn failure(&mut self) -> Option<&str> {
        match &mut self.player {
            Err(why) => Some(why),
            Ok(player) => match player.facts() {
                Some(_) => None,
                None => player.trouble(),
            },
        }
    }

    /// Whether nobody has to wait for it any more. One that was read a moment ago has no room on
    /// the graphics card yet.
    fn is_settled(&mut self) -> bool {
        let is_ready = self.player.as_mut().is_ok_and(Player::is_ready);
        self.failure().is_some() || (is_ready && self.sheets.is_some())
    }

    /// Makes room for it on the graphics card before it is needed.
    fn prepare(&mut self, mixer: &Mixer) {
        if self.sheets.is_none()
            && let Ok(player) = &mut self.player
        {
            let facts = player.facts();
            self.sheets = facts.map(|facts| [facts, facts].map(|facts| mixer.sheet(facts)));
        }
    }

    fn play(&mut self, mixer: &Mixer) {
        if let (Ok(player), Some(sheets)) = (&mut self.player, &mut self.sheets) {
            let is_new = player.go(self.seconds);
            if let Some(picture) = player.picture().filter(|_| is_new) {
                sheets.swap(0, 1);
                mixer.put(&sheets[0], picture);
                self.seen = (self.seen + 1).min(2);
            }
            self.passed = player.passed(self.seconds) as f32;
        }
    }

    /// Its picture as a light. While a loop goes `slowly` one picture goes over into the next, so
    /// that it does not go on in jerks.
    fn lit(&self, light: &Light, slowly: bool) -> Vec<Lit<'_>> {
        // A sheet is black until a picture is put on it.
        let Some([on, before]) = &self.sheets else {
            return Vec::new();
        };
        let lit = |sheet, over, part: f32| Lit {
            from: Source::Sheet(sheet),
            over,
            strength: light.strength * part,
            pulse: light.pulse,
        };
        if slowly && self.seen > 1 {
            // It lies on black, so both together are as bright as one.
            let parts = [(before, 1.0 - self.passed), (on, self.passed)];
            return parts.map(|(one, part)| lit(one, Over::Add, part)).into();
        }
        vec![lit(on, light.over, 1.0)]
    }
}

/// In the beats of [`Flow`]: after an hour or more a drawing begins anew and comes over itself, as
/// one background comes over another. Much later it would not go on evenly ([`Laid::way`]).
const FRESH: f64 = 8192.0;

/// A background that is on, or comes over those before.
struct Layer {
    /// None: it is dark there.
    lights: Vec<Light>,
    colours: Colours,
    calm: Option<Calm>,
    /// How far its drawings have come.
    flow: Flow,
    /// 0 until its loops are ready.
    there: f64,
    begun: bool,
}

impl Layer {
    fn is_drawn(&self) -> bool {
        self.lights.iter().any(|one| one.file().is_none())
    }

    /// Whether these lights in these colours look the same. A loop has colours of its own.
    fn is(&self, lights: &[Light], asked: &Asked) -> bool {
        let same = self.lights == lights && self.calm == asked.calm;
        same && (!self.is_drawn() || self.colours == asked.colours)
    }

    /// Whether one of these lights is in it as well.
    fn goes_on(&self, lights: &[Light]) -> bool {
        let its = |light: &Light| self.lights.iter().any(|one| one.what == light.what);
        lights.iter().any(its)
    }
}

/// The backgrounds that can be seen now and the loops for them, by the names of their files.
#[derive(Default)]
struct Stage {
    layers: Vec<Layer>,
    loops: BTreeMap<String, One>,
}

impl Stage {
    /// Goes on by `time`. Until somebody has looked through the folders nothing is `known`.
    fn go_on(&mut self, asked: &Asked, time: Duration, known: Option<&Known>, mixer: &Mixer) {
        self.follow(asked);
        if let Some(known) = known {
            self.keep(asked, known);
        }
        for one in self.loops.values_mut() {
            one.prepare(mixer);
        }
        let playing = self.playing();
        let time_there = time.mul_f64(self.speed());
        for one in playing {
            if let Some(one) = self.loops.get_mut(&one) {
                one.seconds += time_there.as_secs_f64();
            }
        }
        self.fade(asked.fade, time);
        for one in self.playing() {
            if let Some(one) = self.loops.get_mut(&one) {
                one.play(mixer);
            }
        }
    }

    /// Puts what is asked for on top. One that nobody has seen yet goes for it.
    fn follow(&mut self, asked: &Asked) {
        let wanted = asked.lights();
        let is_on = |layers: &[Layer]| match layers.last() {
            Some(top) => top.is(&wanted, asked) && top.flow.way() < FRESH,
            None => wanted.is_empty(),
        };
        if is_on(&self.layers) {
            return;
        }
        self.layers.pop_if(|top| !top.begun);
        if !is_on(&self.layers) {
            let last = self.layers.last();
            let turns = last.is_some_and(|top| top.calm != asked.calm);
            // In other colours a drawing goes on from where it is, and so it does when it gets calm.
            let same = last.filter(|top| *top.lights == *wanted || turns && top.goes_on(&wanted));
            let flow = same.map(|top| top.flow);
            let flow = flow.filter(|flow| flow.way() < FRESH);
            if turns {
                info!(calm = asked.calm.is_some(), "the background");
            }
            self.layers.push(Layer {
                lights: wanted.into_owned(),
                colours: asked.colours,
                calm: asked.calm,
                flow: flow.unwrap_or_default(),
                there: 0.0,
                begun: false,
            });
        }
    }

    /// Opens the loops of the song and those that can be seen, and lets the others go.
    fn keep(&mut self, asked: &Asked, known: &Known) {
        let layers = self.layers.iter().flat_map(|layer| &layer.lights);
        let song = asked.song.iter().flat_map(|one| &one.loops);
        let needed: Vec<&str> = layers.chain(song).filter_map(Light::file).collect();
        self.loops.retain(|name, one| {
            let again = one.since.elapsed() >= AGAIN && one.failure().is_some();
            needed.contains(&&**name) && !again
        });
        for name in needed {
            if !self.loops.contains_key(name) {
                self.loops.insert(name.into(), One::open(name, known));
            }
        }
    }

    /// How fast the loops and the drawings go on: with the calm that is there already.
    fn speed(&self) -> f64 {
        let begun = self.layers.iter().filter(|layer| layer.begun);
        begun.fold(1.0, |speed, layer| {
            let its = layer.calm.map_or(1.0, |calm| calm.speed);
            speed + (its - speed) * layer.there
        })
    }

    /// The names of the loops that can be seen.
    fn playing(&self) -> Vec<String> {
        let layers = self.layers.iter().filter(|layer| layer.begun);
        let files = layers.flat_map(|layer| &layer.lights);
        let files = files.filter_map(Light::file).map(String::from);
        let mut names: Vec<String> = files.collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    fn fade(&mut self, fade: Duration, time: Duration) {
        if let Some(top) = self.layers.last_mut().filter(|top| !top.begun) {
            // A loop that is not known yet is not settled either.
            top.begun = top.lights.iter().filter_map(Light::file).all(|file| {
                let one = self.loops.get_mut(file);
                one.is_some_and(One::is_settled)
            });
        }
        for layer in self.layers.iter_mut().filter(|layer| layer.begun) {
            layer.there = match fade.is_zero() {
                true => 1.0,
                false => (layer.there + time.as_secs_f64() / fade.as_secs_f64()).min(1.0),
            };
        }
        // Whatever is under one that is all there cannot be seen.
        let whole = self.layers.iter().rposition(|layer| layer.there >= 1.0);
        self.layers.drain(..whole.unwrap_or(0));
    }

    /// The sound at the picture of `instant`; it brings the drawings that can be seen forward. Each
    /// goes from its beginning, where the films on the page begin too.
    fn hear(&mut self, heard: Option<&Heard>, instant: Instant, time: Duration) -> Sound {
        let Some(heard) = heard else {
            return Sound::SILENCE;
        };
        // The engine draws at other moments than this thread.
        let after = instant.saturating_duration_since(heard.at).as_secs_f64();
        let sound = later(&heard.sound, after);
        let time = time.mul_f64(self.speed()).as_secs_f64();
        let seen = self.layers.iter_mut().filter(|layer| layer.begun);
        for layer in seen.filter(|layer| layer.is_drawn()) {
            layer.flow.go_on(time, heard.bpm, &sound);
        }
        sound
    }

    fn laid(&self) -> Vec<Laid<'_>> {
        let lit = |light: &Light, slowly| match &light.what {
            What::File(file) => {
                let on = self.loops.get(file);
                on.map_or(Vec::new(), |on| on.lit(light, slowly))
            }
            What::Live(drawing) => vec![Lit {
                from: Source::Live(*drawing),
                over: light.over,
                strength: light.strength,
                pulse: light.pulse,
            }],
        };
        let layers = self.layers.iter().filter(|layer| layer.begun);
        let laid = layers.map(|layer| Laid {
            loops: {
                let lights = layer.lights.iter();
                lights
                    .flat_map(|one| lit(one, layer.calm.is_some()))
                    .collect()
            },
            there: layer.there as f32,
            colours: layer.colours,
            way: layer.flow.way(),
            calm: layer.calm.is_some(),
        });
        laid.collect()
    }

    /// The lights of the background on top.
    fn names(&self) -> Vec<String> {
        let top = self.layers.iter().rfind(|layer| layer.begun);
        let lights = top.into_iter().flat_map(|layer| &layer.lights);
        lights.map(|one| one.name().into()).collect()
    }

    /// What the operator has to know, for all the backgrounds of the song.
    fn notes(&mut self, asked: &Asked, known: Option<&Known>) -> Vec<String> {
        let mut notes = known.map_or(Vec::new(), |known| known.errors.clone());
        let gone = asked.on.filter(|_| asked.background().is_none());
        if let Some(Behind { song, number }) = asked.lacks.or(gone) {
            notes.push(format!("skladba {song} nemá pozadie {number}"));
        }
        for (name, one) in &mut self.loops {
            let trouble = one.failure().map(String::from);
            let trouble = trouble.or_else(|| Some(one.player.as_ref().ok()?.trouble()?.into()));
            notes.extend(trouble.map(|why| format!("{name}: {why}")));
        }
        notes
    }

    /// Pictures of the loops that were not there in time.
    fn missed(&self) -> u64 {
        let players = self
            .loops
            .values()
            .filter_map(|one| one.player.as_ref().ok());
        players.map(Player::missed).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{InFile, Key};
    use crate::testing::{Folder, soon};
    use film_source::Kind;
    use film_source::write::{self, alike, plain};
    use std::fs::File;
    use ws_engine::Still;
    use ws_model::{Colour, Drawing, Hit, Over};

    /// So long is one step of the tests.
    const STEP: Duration = Duration::from_millis(100);

    /// Everything that is drawn is red.
    const COLOURS: Colours = Colours {
        light: Colour { r: 255, g: 0, b: 0 },
        second: Colour { r: 255, g: 0, b: 0 },
        letters: Colour { r: 255, g: 0, b: 0 },
    };

    /// Three loops of one colour each in a folder, and a song with them.
    struct Hall {
        folder: Folder,
        known: Known,
        mixer: Mixer,
        stage: Stage,
        song: Vec<Background>,
    }

    fn background(number: u16, files: &[&str]) -> Background {
        let one = |name: &&str| Light {
            what: match Drawing::named(name) {
                Some(drawing) => What::Live(drawing),
                None => What::File((*name).into()),
            },
            over: Over::Add,
            strength: 1.0,
            pulse: 0.0,
        };
        Background {
            number,
            loops: files.iter().map(one).collect(),
            lights: None,
        }
    }

    impl Hall {
        fn new(name: &str) -> Hall {
            let folder = Folder::new(name);
            for (file, colour) in [("red", 31 << 11), ("green", 63 << 5), ("blue", 31)] {
                let path = folder.0.join(format!("{file}.mov"));
                let picture = plain(Kind::Bc1, &alike([16, 16], colour));
                let film = write::Loop {
                    size: [16, 16],
                    rate: 30,
                    pictures: vec![picture; 4],
                };
                film.save(&path).unwrap();
            }
            Hall {
                known: Known::read(std::slice::from_ref(&folder.0)),
                folder,
                mixer: Mixer::new(16, 16).unwrap(),
                stage: Stage::default(),
                song: vec![
                    background(1, &["red.mov"]),
                    background(2, &["blue.mov"]),
                    background(3, &["red.mov", "green.mov"]),
                ],
            }
        }

        /// This background of the song, over half a second.
        fn asked(&self, number: u16) -> Asked {
            Asked {
                on: Some(Behind { song: 900, number }),
                lacks: None,
                song: self.song.as_slice().into(),
                colours: COLOURS,
                fade: 5 * STEP,
                calm: None,
                black: false,
            }
        }

        fn step(&mut self, asked: &Asked) {
            self.stage
                .go_on(asked, STEP, Some(&self.known), &self.mixer);
        }

        /// Takes what was read meanwhile; no time goes by for the loops.
        fn wait(&mut self, asked: &Asked) {
            std::thread::sleep(Duration::from_millis(2));
            self.stage
                .go_on(asked, Duration::ZERO, Some(&self.known), &self.mixer);
        }

        /// Goes on without time until the loops are there.
        fn settle(&mut self, asked: &Asked) {
            soon(|| {
                self.stage
                    .go_on(asked, Duration::ZERO, Some(&self.known), &self.mixer);
                let settled = self.stage.loops.values_mut().all(One::is_settled);
                (settled && self.stage.layers.iter().all(|layer| layer.begun)).then_some(())
            });
        }

        /// Red, green and blue in the middle, in tenths.
        fn seen(&self) -> [u8; 3] {
            let drawn = self.mixer.draw(&self.stage.laid(), &Sound::SILENCE);
            let drawn = drawn.unwrap().unwrap();
            let picture = Still::try_from(drawn).unwrap();
            let [red, green, blue, _] = picture.pixel(8, 8);
            [red, green, blue].map(|part| (f32::from(part) / 25.5).round() as u8)
        }
    }

    #[test]
    fn a_background_comes_slowly_over_the_one_before() {
        let mut hall = Hall::new("behind-over");
        let nothing = Asked::default();
        hall.step(&nothing);
        assert_eq!((hall.seen(), hall.stage.loops.len()), ([0, 0, 0], 0));
        let (red, blue) = (hall.asked(1), hall.asked(2));
        hall.settle(&red);
        assert_eq!(hall.seen(), [0, 0, 0], "it only begins");
        assert_eq!(hall.stage.loops.len(), 3, "all of the song are ready");
        hall.step(&red);
        assert_eq!(hall.seen(), [2, 0, 0]);
        for _ in 0..6 {
            hall.step(&red);
        }
        assert_eq!(hall.seen(), [10, 0, 0]);
        hall.step(&blue);
        hall.step(&blue);
        assert_eq!(hall.seen(), [6, 0, 4]);
        assert_eq!(hall.stage.names(), ["blue.mov"]);
        // Another one comes before this one is all there.
        hall.step(&red);
        assert_eq!(hall.seen(), [5, 0, 5]);
        for _ in 0..6 {
            hall.step(&red);
        }
        assert_eq!((hall.seen(), hall.stage.layers.len()), ([10, 0, 0], 1));
        // One that is asked for and not there is told, and what is on stays.
        let lacks = red.clone().lacks(Some(Behind {
            song: 900,
            number: 8,
        }));
        hall.step(&lacks);
        assert_eq!(hall.seen(), [10, 0, 0]);
        let notes = hall.stage.notes(&lacks, Some(&hall.known));
        assert_eq!(notes, ["skladba 900 nemá pozadie 8"]);
        // Somebody takes it out of the song while it is on: it gets dark.
        let none = hall.asked(9);
        for _ in 0..6 {
            hall.step(&none);
        }
        assert_eq!(hall.seen(), [0, 0, 0]);
        let notes = hall.stage.notes(&none, Some(&hall.known));
        assert_eq!(notes, ["skladba 900 nemá pozadie 9"]);
    }

    #[test]
    fn the_first_background_of_a_song_is_there_after_a_moment() {
        let mut hall = Hall::new("behind-first");
        let (red, blue) = (hall.asked(1), hall.asked(2).at_once());
        hall.settle(&red);
        for _ in 0..6 {
            hall.step(&red);
        }
        for _ in 0..4 {
            hall.step(&blue);
        }
        assert_eq!(hall.seen(), [0, 0, 10], "not after half a second");
        // Where the theme cuts from one to the next it is a cut as well.
        let cut = Asked {
            fade: Duration::ZERO,
            ..red
        };
        hall.step(&cut.at_once());
        assert_eq!(hall.seen(), [10, 0, 0]);
    }

    /// The owner on 27.12.2026: between two songs there is no dark background, only a slow and calm
    /// one.
    #[test]
    fn a_calm_background_keeps_its_light() {
        let mut hall = Hall::new("behind-light");
        let on = hall.asked(1);
        let calm = on.clone().calm(Calm::default());
        hall.settle(&on);
        for _ in 0..50 {
            hall.step(&calm);
        }
        assert_eq!((hall.seen(), hall.stage.speed()), ([10, 0, 0], 0.25));
    }

    #[test]
    fn after_its_song_a_background_is_dark_and_slow() {
        let mut hall = Hall::new("behind-calm");
        hall.song[2].loops[0].pulse = 0.1;
        let both = hall.asked(3);
        let calm = both.clone().calm(Calm {
            strength: 0.4,
            speed: 0.25,
            seconds: 1.0,
        });
        hall.settle(&both);
        for _ in 0..6 {
            hall.step(&both);
        }
        assert_eq!((hall.seen(), hall.stage.speed()), ([10, 10, 0], 1.0));
        let played = |hall: &Hall| hall.stage.loops["red.mov"].seconds;
        // The green one over it goes, and the red one gets as dark and slow as the theme says.
        for _ in 0..5 {
            hall.step(&calm);
        }
        assert_eq!(hall.seen(), [7, 5, 0]);
        assert!((hall.stage.speed() - 0.625).abs() < 1e-9);
        for _ in 0..6 {
            hall.step(&calm);
        }
        assert_eq!((hall.seen(), hall.stage.layers.len()), ([4, 0, 0], 1));
        let before = played(&hall);
        for _ in 0..4 {
            hall.step(&calm);
        }
        assert!((played(&hall) - before - 0.1).abs() < 1e-9);
        assert!(
            hall.stage.laid()[0]
                .loops
                .iter()
                .all(|lit| lit.pulse == 0.0)
        );
        assert_eq!(hall.stage.notes(&calm, Some(&hall.known)), [""; 0]);
        // The song goes on.
        for _ in 0..6 {
            hall.step(&both);
        }
        assert_eq!((hall.seen(), hall.stage.speed()), ([10, 10, 0], 1.0));
    }

    #[test]
    fn a_slow_loop_goes_over_from_picture_to_picture() {
        let mut hall = Hall::new("behind-slow");
        // By turns red and blue.
        let path = hall.folder.0.join("turns.mov");
        crate::testing::film(&path, [16, 16], &[0xf800, 0x001f]);
        hall.known = Known::read(std::slice::from_ref(&hall.folder.0));
        hall.song[0] = background(1, &["turns.mov"]);
        let on = Asked {
            fade: Duration::ZERO,
            ..hall.asked(1)
        };
        let calm = on.clone().calm(Calm {
            strength: 1.0,
            speed: 0.25,
            seconds: 0.0,
        });
        hall.settle(&calm);
        let mut go = |asked: &Asked, seconds: f64| {
            let turns = hall.stage.loops.get_mut("turns.mov");
            turns.unwrap().seconds = seconds;
            // Who reads ahead may need a moment.
            std::thread::sleep(Duration::from_millis(50));
            let (stage, known) = (&mut hall.stage, Some(&hall.known));
            stage.go_on(asked, Duration::ZERO, known, &hall.mixer);
            hall.seen()
        };
        assert_eq!(go(&calm, 0.0), [10, 0, 0], "there is only one yet");
        let rate = 1.0 / 25.0;
        assert_eq!(go(&calm, rate), [10, 0, 0], "blue only begins");
        assert_eq!(go(&calm, rate * 1.2), [8, 0, 2]);
        assert_eq!(go(&calm, rate * 1.8), [2, 0, 8]);
        assert_eq!(go(&calm, rate * 2.0), [0, 0, 10]);
        // At its own pace each picture stands by itself.
        assert_eq!(go(&on, rate * 2.5), [10, 0, 0]);
    }

    #[test]
    fn without_a_fade_it_is_there_at_once() {
        let mut hall = Hall::new("behind-cut");
        let cut = Asked {
            fade: Duration::ZERO,
            ..hall.asked(3)
        };
        hall.settle(&cut);
        assert_eq!(hall.seen(), [10, 10, 0]);
        assert_eq!(hall.stage.names(), ["red.mov", "green.mov"]);
    }

    #[test]
    fn a_loop_without_room_on_the_card_is_waited_for() {
        let hall = Hall::new("behind-room");
        let mut red = One::open("red.mov", &hall.known);
        soon(|| red.player.as_mut().unwrap().is_ready().then_some(()));
        assert!(!red.is_settled(), "nothing of it could be seen");
        red.prepare(&hall.mixer);
        assert!(red.is_settled());
        let mut gone = One::open("gone.mov", &hall.known);
        assert!(gone.is_settled(), "nobody waits for one that never comes");
    }

    /// The disk or the network may be gone for a moment in the middle of a song.
    #[test]
    fn a_loop_goes_on_when_its_file_is_back() {
        let mut hall = Hall::new("behind-away");
        let path = hall.folder.0.join("red.mov");
        let second = |colour| vec![plain(Kind::Bc1, &alike([16, 16], colour)); 30];
        let film = write::Loop {
            size: [16, 16],
            rate: 30,
            pictures: [second(31 << 11), second(31)].concat(),
        };
        film.save(&path).unwrap();
        let red = hall.asked(1);
        hall.settle(&red);
        for _ in 0..5 {
            hall.step(&red);
        }
        let whole = std::fs::read(&path).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(0)
            .unwrap();
        for _ in 0..5 {
            hall.step(&red);
            for _ in 0..10 {
                hall.wait(&red);
            }
        }
        assert_eq!(hall.seen(), [10, 0, 0], "the last one that was read");
        std::fs::write(&path, whole).unwrap();
        // Its second half has begun meanwhile.
        for _ in 0..3 {
            hall.step(&red);
        }
        soon(|| {
            hall.wait(&red);
            (hall.seen() == [0, 0, 10]).then_some(())
        });
    }

    #[test]
    fn a_loop_goes_on_when_the_next_background_has_it_too() {
        let mut hall = Hall::new("behind-shared");
        let (red, both) = (hall.asked(1), hall.asked(3));
        hall.settle(&red);
        for _ in 0..6 {
            hall.step(&red);
        }
        let played = |hall: &Hall, name: &str| hall.stage.loops[name].seconds;
        assert!((played(&hall, "red.mov") - 0.6).abs() < 1e-9);
        for _ in 0..3 {
            hall.step(&both);
        }
        assert_eq!(hall.seen(), [10, 6, 0]);
        // It plays once, whichever of the two backgrounds it is in.
        assert!((played(&hall, "red.mov") - 0.9).abs() < 1e-9);
        assert!((played(&hall, "green.mov") - 0.2).abs() < 1e-9);
        assert_eq!(played(&hall, "blue.mov"), 0.0, "it only waits");
    }

    #[test]
    fn a_background_nobody_has_seen_goes_for_the_next() {
        let mut hall = Hall::new("behind-quick");
        let (red, blue) = (hall.asked(1), hall.asked(2));
        hall.stage.follow(&red);
        hall.stage.follow(&blue);
        assert_eq!(hall.stage.layers.len(), 1);
        assert_eq!(hall.stage.layers[0].lights, hall.song[1].loops);
        hall.stage.follow(&Asked::default());
        assert!(hall.stage.layers.is_empty());
        assert!(hall.stage.names().is_empty());
        assert!(hall.stage.laid().is_empty());
    }

    #[test]
    fn the_loops_of_another_song_leave_with_its_background() {
        let mut hall = Hall::new("behind-leave");
        let red = hall.asked(1);
        hall.settle(&red);
        let mut other = hall.asked(1);
        other.song = [background(1, &["green.mov"])].into();
        let names = |hall: &Hall| hall.stage.loops.keys().cloned().collect::<Vec<_>>();
        hall.settle(&other);
        assert_eq!(names(&hall), ["green.mov", "red.mov"], "red still leaves");
        for _ in 0..7 {
            hall.step(&other);
        }
        assert_eq!(
            (hall.seen(), names(&hall)),
            ([0, 10, 0], vec!["green.mov".into()])
        );
    }

    #[test]
    fn a_loop_that_cannot_keep_up_is_told() {
        let mut hall = Hall::new("behind-late");
        let red = hall.asked(1);
        hall.settle(&red);
        assert_eq!(hall.stage.missed(), 0);
        // From now on nothing can be read, however quick this computer is.
        let file = File::options()
            .write(true)
            .open(hall.folder.0.join("red.mov"));
        file.unwrap().set_len(0).unwrap();
        for jump in 1..=2 {
            // Over more than what is read ahead.
            let (time, known) = (Duration::from_secs(9), Some(&hall.known));
            hall.stage.go_on(&red, time, known, &hall.mixer);
            assert_eq!(hall.stage.missed(), jump);
        }
    }

    #[test]
    fn the_second_stream_follows_what_is_asked_for() {
        let hall = Hall::new("behind-stream");
        let (root, board, films) = (&hall.folder.0, Arc::default(), Films::default());
        let mut config = Config::default();
        (config.width, config.height, config.fps) = (16, 16, 30);
        config.ndi.runtime = Some("no-ndi-here".into());
        let none = start(root, &config, &board, films.clone()).unwrap();
        assert!(none.is_none() && board.status().backgrounds.is_none());

        config.backgrounds.folders = vec![".".into()];
        let started = start(root, &config, &board, films).unwrap();
        let (asker, backdrop) = started.unwrap();
        let told = |when: &dyn Fn(&ws_api::Backgrounds) -> bool| {
            soon(|| board.status().backgrounds.filter(when))
        };
        let dark = told(&|told| told.state == EngineState::Drawing && told.pictures > 0);
        assert_eq!((dark.song, dark.number, dark.error), (None, None, None));
        assert_eq!(dark.output.name, config.backgrounds.name);

        // Whatever is new is told with the next picture, not only with the next second.
        let begun = Instant::now();
        for number in [1, 2, 1, 2, 1, 2, 1] {
            asker.ask(hall.asked(number), heard(Instant::now()));
            let on = told(&|told| told.number == Some(number));
            assert_eq!(on.song, Some(900));
        }
        assert!(begun.elapsed() < Duration::from_secs(4));

        let on = told(&|told| told.loops == ["red.mov"]);
        assert_eq!((on.notes, on.output.error.is_some()), (vec![], true));
        // It plays by the time: hardly any picture of the loop comes too late.
        let late = told(&|told| told.pictures > dark.pictures + 60);
        assert!(late.missed < late.pictures / 2, "{late:?}");
        asker.ask(hall.asked(9), heard(Instant::now()));
        let notes = told(&|told| told.number == Some(9)).notes;
        assert_eq!(notes, ["skladba 900 nemá pozadie 9"]);

        // It ends with the last who holds it.
        drop(backdrop);
        let end = board.status().backgrounds.unwrap().pictures;
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(board.status().backgrounds.unwrap().pictures, end);
    }

    #[test]
    fn a_loop_that_is_missing_keeps_nobody_waiting_and_comes_later() {
        let mut hall = Hall::new("behind-missing");
        hall.song[0] = background(1, &["red.mov", "new.mov"]);
        let asked = hall.asked(1);
        // Until the folders were looked through nobody knows whether it is there.
        hall.stage.go_on(&asked, STEP, None, &hall.mixer);
        assert_eq!(
            (hall.stage.loops.len(), hall.stage.notes(&asked, None).len()),
            (0, 0)
        );
        hall.settle(&asked);
        for _ in 0..6 {
            hall.step(&asked);
        }
        assert_eq!(hall.seen(), [10, 0, 0]);
        let notes = hall.stage.notes(&asked, Some(&hall.known));
        assert_eq!(notes, ["new.mov: nie je v priečinkoch s pozadiami"]);
        // Somebody puts it there.
        let folder = &hall.folder.0;
        std::fs::copy(folder.join("blue.mov"), folder.join("new.mov")).unwrap();
        hall.known = Known::read(std::slice::from_ref(folder));
        hall.step(&asked);
        let new = hall.stage.loops.get_mut("new.mov").unwrap();
        assert!(new.failure().is_some(), "it is not tried all the time");
        new.since = new.since.checked_sub(AGAIN).unwrap();
        hall.settle(&asked);
        hall.step(&asked);
        assert_eq!(hall.seen(), [10, 0, 10]);
        assert!(hall.stage.notes(&asked, Some(&hall.known)).is_empty());
    }

    /// The bass drum a quarter of a second ago, in a song of 120 beats a minute.
    fn heard(at: Instant) -> Heard {
        let mut sound = Sound {
            mood: 0.5,
            ..Sound::SILENCE
        };
        sound.kick.0[0] = Some(Hit {
            seconds: 0.25,
            strength: 1.0,
        });
        Heard {
            at,
            sound,
            bpm: 120.0,
        }
    }

    #[test]
    fn a_drawing_waits_for_nobody_and_follows_what_is_heard() {
        let mut hall = Hall::new("behind-drawn");
        hall.song.push(background(4, &["aurora"]));
        let (red, drawn) = (hall.asked(1), hall.asked(4));
        hall.settle(&red);
        let at = Instant::now();
        let hear =
            |hall: &mut Hall, later: Duration| hall.stage.hear(Some(&heard(at)), at + later, STEP);
        // How far each of the backgrounds has come, in tenths of a beat.
        let ways = |hall: &Hall| {
            let laid = hall.stage.laid();
            let ways = laid.iter().map(|laid| (laid.way * 100.0).round());
            ways.collect::<Vec<_>>()
        };
        hear(&mut hall, STEP);
        assert_eq!(ways(&hall), [0.0], "a loop does not follow the sound");
        hall.step(&drawn);
        assert_eq!(hall.stage.names(), ["Polárna žiara"]);
        let sound = hear(&mut hall, Duration::from_millis(16));
        let since = sound.kick.0[0].unwrap().seconds;
        assert!((since - 0.266).abs() < 1e-6, "{since}");
        // Two tenths of a beat, at the pace of a half full sound.
        assert_eq!(ways(&hall), [0.0, 18.0]);
        hear(&mut hall, STEP);
        assert_eq!(ways(&hall), [0.0, 36.0]);
        assert_eq!(hall.stage.hear(None, at, STEP), Sound::SILENCE);
        assert_eq!(ways(&hall), [0.0, 36.0], "nothing is heard yet");
        // When it gets calm it goes on from there.
        let calm = drawn.clone().calm(Calm::default());
        hall.step(&calm);
        assert_eq!(ways(&hall), [0.0, 36.0, 36.0]);
        let quiet = hall
            .stage
            .laid()
            .iter()
            .map(|laid| laid.calm)
            .collect::<Vec<_>>();
        assert_eq!(quiet, [false, false, true]);
        // It begins anew when it comes again.
        for asked in [&red, &drawn] {
            for _ in 0..6 {
                hall.step(asked);
            }
        }
        assert_eq!(ways(&hall), [0.0]);
    }

    #[test]
    fn a_drawing_that_is_on_for_hours_comes_over_itself_from_its_beginning() {
        let mut hall = Hall::new("behind-hours");
        hall.song.push(background(4, &["flight"]));
        let drawn = hall.asked(4);
        for _ in 0..6 {
            hall.step(&drawn);
        }
        let layers = |hall: &Hall| {
            let layers = hall.stage.layers.iter();
            layers.map(|layer| layer.flow.way()).collect::<Vec<_>>()
        };
        let mut hours = Flow::default();
        hours.go_on(FRESH * 2.0, 60.0, &Sound::SILENCE);
        let mut before = Flow::default();
        before.go_on(FRESH, 60.0, &Sound::SILENCE);
        hall.stage.layers[0].flow = before;
        hall.step(&drawn);
        assert_eq!(layers(&hall), [before.way()], "it is not time yet");
        let mut other = drawn.clone();
        other.colours.light = Colour { r: 0, g: 0, b: 255 };
        hall.step(&other);
        assert_eq!(layers(&hall), [before.way(); 2], "only the colours are new");
        for _ in 0..6 {
            hall.step(&other);
        }
        hours.go_on(FRESH, 60.0, &Sound::SILENCE);
        assert!(hours.way() >= FRESH);
        hall.stage.layers[0].flow = hours;
        hall.step(&other);
        assert_eq!(layers(&hall), [hours.way(), 0.0]);
        for _ in 0..6 {
            hall.step(&other);
        }
        assert_eq!(layers(&hall), [0.0]);
    }

    #[test]
    fn other_colours_come_over_those_before_and_leave_a_loop_alone() {
        let mut hall = Hall::new("behind-colours");
        hall.song.push(background(4, &["waves", "red.mov"]));
        let (red, drawn) = (hall.asked(1), hall.asked(4));
        let blue = |asked: &Asked| {
            let mut other = asked.clone();
            other.colours.light = Colour { r: 0, g: 0, b: 255 };
            other
        };
        hall.settle(&red);
        hall.step(&blue(&red));
        assert_eq!(hall.stage.layers.len(), 1, "a loop has colours of its own");
        hall.settle(&drawn);
        for _ in 0..6 {
            hall.step(&drawn);
        }
        hall.step(&blue(&drawn));
        let layers = &hall.stage.layers;
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].colours, COLOURS);
        assert_eq!(layers[1].colours, blue(&drawn).colours);
        assert_eq!(hall.stage.laid()[1].colours, blue(&drawn).colours);
        for _ in 0..6 {
            hall.step(&blue(&drawn));
        }
        assert_eq!(hall.stage.layers.len(), 1);
    }

    #[test]
    fn a_drawing_goes_on_when_it_gets_calm_and_another_one_begins() {
        // Over a photo as well as alone; whether the photo is there does not matter.
        for lights in [&["waves"][..], &["photo.jpg", "waves"]] {
            let mut hall = Hall::new("behind-drawing-calm");
            hall.song.push(background(4, lights));
            hall.song.push(background(5, &["stars"]));
            let (waves, stars) = (hall.asked(4), hall.asked(5));
            hall.settle(&waves);
            for _ in 0..6 {
                hall.step(&waves);
            }
            let ways = |hall: &Hall| {
                let layers = hall.stage.layers.iter();
                layers.map(|layer| layer.flow.way()).collect::<Vec<_>>()
            };
            let mut far = Flow::default();
            far.go_on(100.0, 60.0, &Sound::SILENCE);
            hall.stage.layers[0].flow = far;
            let calm = waves.calm(Calm::default());
            hall.step(&calm);
            assert_eq!(ways(&hall), [far.way(); 2], "{lights:?}");
            for _ in 0..41 {
                hall.step(&calm);
            }
            hall.step(&stars);
            assert_eq!(ways(&hall), [far.way(), 0.0], "{lights:?}");
        }
    }

    #[test]
    fn what_is_asked_for_comes_from_the_song_and_its_tempo() {
        let song: Arc<[Background]> = [background(2, &["red.mov"])].into();
        let file = InFile {
            key: Key::Sample,
            has_phrases: true,
            backgrounds: song.clone(),
            course: Arc::default(),
            colours: COLOURS,
        };
        let index = Index {
            songs: [(900, file)].into(),
            background_fade: 2.0,
            ..Index::default()
        };
        let on = |number| Some(Behind { song: 900, number });
        let asked = Asked::new(on(2), &index, 60.0).black(true);
        assert_eq!((asked.fade, asked.black), (Duration::from_secs(2), true));
        assert_eq!(asked.background(), Some(&song[0]));
        assert_eq!(asked.colours, COLOURS);
        let other = Asked::new(on(3), &index, 120.0);
        assert_eq!(
            (other.fade, other.background()),
            (Duration::from_secs(1), None)
        );
        assert_eq!(other.song, song, "it is ready all the same");
        let unknown = Behind { song: 5, number: 2 };
        assert!(Asked::new(Some(unknown), &index, 120.0).song.is_empty());
        assert_eq!(Asked::new(None, &index, 120.0).background(), None);
    }
}
