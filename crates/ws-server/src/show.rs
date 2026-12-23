//! What the pictures show: the song that is asked for with its phrases or slides, a song that
//! plays by itself until then, or nothing. Changing the song never waits for it.

use crate::cues::{Cues, Want};
use crate::hearing::Sounds;
use crate::library::{Index, Key, Prepared};
use crate::stand::{First, Loaded, News, Request, Stand};
use crate::texts::Texts;
use crate::times::milliseconds;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;
use tracing::{info, warn};
use ws_api::Lead;
use ws_engine::{Drawn, GpuError, Renderer, SHUTTER, Scene};
use ws_model::{Hit, Hits, Playing, Song, Sound, Track};

/// The picture of a song that plays by itself, `seconds` after the start. Without a sound it
/// follows a made-up drum.
pub fn alone(song: &Prepared, seconds: f64, sounds: Option<Sounds>) -> Scene {
    let [sound, before] = sounds.unwrap_or_else(|| made_up(seconds, song.song().bpm));
    let stage = song.score.stage_at(seconds);
    song.content.scene_after(&stage, &sound, &before)
}

/// The picture of one phrase alone, by its place in its track, `seconds` after its start. Without a
/// sound it follows a made-up drum.
pub fn phrase(
    song: &Prepared,
    (track, place): (Track, usize),
    seconds: f64,
    sounds: Option<Sounds>,
) -> Scene {
    let [sound, before] = sounds.unwrap_or_else(|| made_up(seconds, song.song().bpm));
    let stage = Track::ALL.map(|other| (other == track).then(|| Playing::new(place, seconds)));
    song.content.scene_after(&stage, &sound, &before)
}

/// The place of a phrase in its track.
pub fn place(song: &Song, track: Track, number: u16) -> Result<usize, String> {
    let mut phrases = song.track(track).iter();
    let place = phrases.position(|phrase| phrase.number == number);
    let name = track.name();
    place.ok_or_else(|| format!("song {} has no {name} phrase {number}", song.number))
}

/// The picture of a song at `now` when notes or Presenter lead. It is there because of `want`.
/// Without a sound the made-up drum plays on the beats of the phrase.
pub fn led(
    song: &Prepared,
    cues: &Cues,
    want: &Want,
    now: Instant,
    sounds: Option<Sounds>,
) -> Scene {
    let [sound, before] = sounds.unwrap_or_else(|| {
        let phrase = cues.since_phrase(want, song.song(), now);
        phrase.map_or([Sound::SILENCE; 2], |s| made_up(s, song.song().bpm))
    });
    let stage = cues.stage(want, song.song(), now);
    song.content.scene_after(&stage, &sound, &before)
}

/// The texts of a stage, by track.
fn texts(song: &Song, on: [Option<usize>; 2]) -> Vec<String> {
    let phrases = Track::ALL.iter().zip(on);
    phrases
        .filter_map(|(track, phrase)| song.track(*track).get(phrase?))
        .map(|phrase| phrase.text.clone())
        .collect()
}

/// What a picture hears of the made-up drummer. Only his hits are blurred.
pub(crate) fn made_up(seconds: f64, bpm: f64) -> Sounds {
    let sound = pulse(seconds, bpm);
    [sound, sound.earlier(SHUTTER)]
}

/// A made-up drummer, for a song without a band: the bass drum on every beat, the snare on the
/// second and the fourth of four.
pub(crate) fn pulse(seconds: f64, bpm: f64) -> Sound {
    let beats = seconds * bpm / 60.0;
    let strength = (-4.0 * beats.rem_euclid(1.0) as f32).exp();
    // On the beat `first`, and again after every so many beats.
    let hits = |first: f64, every: f64| {
        let since = beats - first;
        let newest = (since / every).floor();
        Hits([0.0, 1.0, 2.0, 3.0].map(|back| {
            let number = newest - back;
            (number >= 0.0).then(|| Hit {
                seconds: (since - number * every) * 60.0 / bpm,
                strength: 1.0,
            })
        }))
    };
    Sound {
        low: strength,
        mid: strength * 0.5,
        high: strength * 0.25,
        level: strength * 0.6,
        mood: 0.5,
        kick: hits(0.0, 1.0),
        snare: hits(1.0, 2.0),
    }
}

/// The drawing thread's side of the songs.
pub struct Show {
    stand: Stand,
    renderer: Renderer,
    /// The song whose letters the renderer draws, and its file; without one it is an empty song.
    song: Arc<Prepared>,
    file: Option<Key>,
    /// The others that are loaded.
    shelf: BTreeMap<Key, Loaded>,
    index: Index,
    want: Want,
    /// `song` is the wanted one.
    there: bool,
    /// Why it is not, when something is wrong.
    why: Option<String>,
    asked: Instant,
    /// Pictures since the wanted song was asked for.
    waited: u64,
}

impl Show {
    pub fn new(stand: Stand, first: First, want: Want) -> Show {
        let First {
            renderer,
            song,
            file,
            index,
        } = first;
        Show {
            there: file.is_some(),
            stand,
            renderer,
            song,
            file,
            shelf: BTreeMap::new(),
            index,
            want,
            why: None,
            asked: Instant::now(),
            waited: 0,
        }
    }

    /// What there is, as far as it is known here.
    pub fn index(&self) -> &Index {
        &self.index
    }

    /// Other presentations are to be kept ready.
    pub fn keep(&self, texts: Texts) {
        self.stand.request(Request::Keep(texts));
    }

    /// Goes on to another song when it is asked for, and takes over what was loaded. `true` when
    /// something changed.
    pub fn follow(&mut self, want: Want) -> bool {
        let mut changed = false;
        while let Some(news) = self.stand.news() {
            changed = true;
            self.hear(news);
        }
        if changed {
            let files = &self.index.keys;
            for (_, gone) in self.shelf.extract_if(.., |file, _| !files.contains(file)) {
                self.stand.request(Request::Drop(gone));
            }
        }
        if want != self.want {
            self.stand.request(Request::Want(want.clone()));
            (self.want, self.there, self.why) = (want, false, None);
            (self.asked, self.waited) = (Instant::now(), 0);
            changed = true;
        }
        if changed {
            self.turn();
        }
        changed
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Index(index) => self.index = index,
            News::Song(file, loaded) => self.take(file, loaded),
            News::Why(want, why) if want == self.want => {
                if let Some(why) = &why {
                    warn!(why, "nothing to show");
                }
                self.why = why;
            }
            // For a wish that is over.
            News::Why(..) => {}
        }
    }

    /// Puts a loaded song on the shelf, or on the wall if an older version of it is there.
    fn take(&mut self, file: Key, loaded: Loaded) {
        let old = if self.file.as_ref() == Some(&file) {
            Some(self.swap(loaded))
        } else {
            self.shelf.insert(file, loaded)
        };
        if let Some(old) = old {
            self.stand.request(Request::Drop(old));
        }
    }

    /// The song and its letters always change together.
    fn swap(&mut self, loaded: Loaded) -> Loaded {
        Loaded {
            letters: self.renderer.change(loaded.letters),
            song: std::mem::replace(&mut self.song, loaded.song),
        }
    }

    /// Takes the wanted song from the shelf if it is not the one that is drawn.
    fn turn(&mut self) {
        let Some(file) = self.index.key(&self.want).cloned() else {
            // A song that is on stays on when its file goes away. Only the sample leaves, when
            // the first real song comes.
            self.there &= self.want != Want::Alone;
            return;
        };
        if self.file.as_ref() != Some(&file) {
            // What is on for this wish stays until its other version is loaded: a slide known
            // from before a restart until Presenter has told all of them.
            let Some(loaded) = self.shelf.remove(&file) else {
                return;
            };
            let before = self.swap(loaded);
            match self.file.replace(file) {
                Some(file) if self.index.keys.contains(&file) => {
                    self.shelf.insert(file, before);
                }
                _ => self.stand.request(Request::Drop(before)),
            }
        } else if self.there {
            return;
        }
        self.there = true;
        info!(
            song = self.song.title(),
            after_ms = milliseconds(self.asked.elapsed()),
            empty_pictures = self.waited,
            "the song is on"
        );
    }

    /// Starts drawing the picture of `now`; `seconds` is the time since the engine started, for a
    /// song that plays by itself.
    pub fn draw(
        &mut self,
        cues: &Cues,
        now: Instant,
        seconds: f64,
        sounds: Option<Sounds>,
    ) -> Result<Option<Drawn>, GpuError> {
        self.waited += u64::from(!self.there);
        let scene = match self.want {
            _ if cues.black() => Scene::black(),
            _ if !self.there => Scene::default(),
            Want::Alone => alone(&self.song, seconds, sounds),
            _ => led(&self.song, cues, &self.want, now, sounds),
        };
        self.renderer.draw(&scene)
    }

    /// The wanted song, once it is there.
    pub fn song(&self) -> Option<&Prepared> {
        self.there.then_some(&*self.song)
    }

    /// The tempo of the song that is there.
    pub fn tempo(&self, cues: &Cues) -> Option<ws_api::Tempo> {
        let song = self.song()?.song();
        let has_file = match self.want {
            Want::Text { number, .. } => number.is_some_and(|n| self.index.songs.contains_key(&n)),
            _ => true,
        };
        Some(ws_api::Tempo {
            file: has_file.then_some(song.bpm),
            tapped: cues.tempo().map(|tempo| tempo.bpm),
        })
    }

    pub fn adapter(&self) -> &str {
        self.renderer.adapter()
    }

    pub fn lead(&self) -> Lead {
        match self.want {
            Want::Alone if self.there => Lead::Alone,
            Want::Alone => Lead::Waiting,
            Want::Text { .. } => Lead::Presenter,
            _ => Lead::Notes,
        }
    }

    /// What the operator has to know: what is wrong, or what is done differently than written.
    pub fn notes(&self) -> Vec<String> {
        let written = self.song().map(|song| song.notes.iter());
        let written = written.into_iter().flatten();
        let why = self.why().map(String::from);
        why.into_iter().chain(written.cloned()).collect()
    }

    /// Why the wanted song is not there, when something is wrong.
    pub fn why(&self) -> Option<&str> {
        self.why.as_deref().filter(|_| !self.there)
    }

    /// The phrases that are on the picture, by track; not those that are just leaving.
    pub fn on(&self, cues: &Cues, now: Instant, seconds: f64) -> [Option<usize>; 2] {
        let stage = match self.song() {
            _ if cues.black() => [None, None],
            None => [None, None],
            Some(song) if self.want == Want::Alone => song.score.stage_at(seconds),
            Some(song) => cues.stage(&self.want, song.song(), now),
        };
        stage.map(|on| on.filter(|on| on.strength >= 1.0).map(|on| on.phrase))
    }

    /// Their texts.
    pub fn showing(&self, on: [Option<usize>; 2]) -> Vec<String> {
        self.song()
            .map_or(Vec::new(), |song| texts(song.song(), on))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::cues::Cue;
    use crate::input::{Arrived, Input, Tap};
    use crate::library::tests::Root;
    use crate::library::{Library, SAMPLE_THEME, prepare};
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;
    use ws_engine::Fonts;
    use ws_midi::Note;
    use ws_model::Theme;

    fn sample() -> Arc<Prepared> {
        let mut library = Library::open(Path::new("/nowhere"), &Config::default()).unwrap();
        library.song(&Want::Alone).unwrap().unwrap()
    }

    const NOTES: Want = Want::Phrases(900);

    /// The sample song with these phrases, in milliseconds from the start.
    fn notes(start: Instant, phrases: &[(u64, Track, u16)]) -> Cues {
        let mut cues = Cues::default();
        let mut push = |ms, cue: Cue| {
            let at = start + Duration::from_millis(ms);
            let note = cue.note().unwrap();
            let input = Input::Note(note);
            cues.push(Arrived { at, input });
        };
        push(0, Cue::Deck(6));
        for (ms, track, number) in phrases {
            push(*ms, Cue::Phrase(*track, *number));
        }
        cues.advance(start + Duration::from_secs(3600), &Index::default());
        cues
    }

    const LOUD: Sound = Sound {
        low: 1.0,
        mid: 1.0,
        high: 1.0,
        level: 1.0,
        ..Sound::SILENCE
    };

    /// A show with the drawing and the loading as in the service, but small.
    fn show(library: Library, want: Want) -> Show {
        let board = Arc::new(crate::Board::default());
        let (stand, first) = Stand::start(library, want.clone(), [64, 36], board).unwrap();
        Show::new(stand, first, want)
    }

    /// Follows the wish until it is as expected.
    fn until(show: &mut Show, want: &Want, expected: impl Fn(&Show) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !expected(show) {
            assert!(Instant::now() < end, "it does not come");
            std::thread::sleep(Duration::from_millis(5));
            show.follow(want.clone());
        }
    }

    #[test]
    fn songs_that_are_loaded_change_at_once_and_one_that_is_gone_is_let_go() {
        let root = Root::with_songs("show");
        let (first, second) = (NOTES, Want::Phrases(901));
        let mut show = show(root.open(&Config::default()), first.clone());
        until(&mut show, &first, |show| {
            show.there && show.shelf.len() == 1 && show.index.keys.len() == 2
        });
        assert_eq!(show.adapter(), show.renderer.adapter());
        let title = |show: &Show| show.song().map(|song| song.title());
        for (want, name) in [(&second, "901 t"), (&first, "900 t"), (&Want::Deck(8), "")] {
            assert!(show.follow(want.clone()));
            assert_eq!(title(&show).unwrap_or_default(), name);
            assert_eq!(show.shelf.len(), 1, "the other one stays loaded");
        }
        show.hear(News::Why(first.clone(), Some("too late".into())));
        assert_eq!(show.why, None, "the wish it is about is over");
        // Nothing is there now, and the song that was on last comes back at once.
        let (cues, now) = (Cues::default(), Instant::now());
        for waited in 1..=3 {
            drop(
                show.draw(&cues, now, 0.0, None)
                    .unwrap()
                    .unwrap()
                    .wait()
                    .unwrap(),
            );
            assert_eq!(show.waited, waited);
        }
        show.follow(first.clone());
        assert_eq!(title(&show).as_deref(), Some("900 t"));
        assert_eq!(show.waited, 0);

        root.remove("songs/900.toml");
        until(&mut show, &first, |show| show.index.keys.len() == 1);
        assert_eq!(title(&show).as_deref(), Some("900 t"), "what is on stays");
        assert!(show.follow(second));
        assert_eq!(title(&show).as_deref(), Some("901 t"));
        assert!(show.shelf.is_empty(), "its file is gone");
    }

    #[test]
    fn the_stream_shows_the_song_that_leads() {
        let library = Library::open(Path::new("/nowhere"), &Config::default()).unwrap();
        let mut show = show(library, Want::Alone);
        let song = sample();
        let start = Instant::now();
        let cues = notes(start, &[(0, Track::Main, 1)]);
        let now = start + Duration::from_secs(2);
        let picture = |show: &mut Show, scene: Option<Scene>| {
            let drawn = show
                .draw(&cues, now, 1.0, Some([LOUD; 2]))
                .unwrap()
                .unwrap();
            let drawn = drawn.wait().unwrap().rgba().to_vec();
            let expected = show.renderer.draw(&scene.unwrap_or_default()).unwrap();
            assert!(drawn == expected.unwrap().wait().unwrap().rgba());
            drawn.iter().any(|value| *value > 0)
        };
        assert!(
            picture(&mut show, Some(alone(&song, 1.0, Some([LOUD; 2])))),
            "by itself"
        );
        show.want = NOTES;
        let by_notes = led(&song, &cues, &NOTES, now, Some([LOUD; 2]));
        assert!(by_notes != alone(&song, 1.0, Some([LOUD; 2])));
        assert!(picture(&mut show, Some(by_notes)), "by the notes");
        show.there = false;
        assert!(!picture(&mut show, None), "nothing is there");

        let mut cues = cues;
        cues.push(Arrived {
            at: now,
            input: Input::Tap(Tap::Black(true)),
        });
        cues.advance(now, &Index::default());
        let mut black = |cues: &Cues| {
            let drawn = show.draw(cues, now, 1.0, None).unwrap().unwrap();
            let drawn = drawn.wait().unwrap().rgba().to_vec();
            drawn.chunks(4).all(|pixel| pixel == [0, 0, 0, 255])
        };
        assert!(black(&cues), "whatever is on");
        assert!(!black(&Cues::default()));
    }

    #[test]
    fn the_tempo_is_that_of_the_song_that_is_there() {
        let library = Library::open(Path::new("/nowhere"), &Config::default()).unwrap();
        let mut show = show(library, Want::Alone);
        let file = Some(show.song().unwrap().song().bpm);
        let tempo = |tapped| Some(ws_api::Tempo { file, tapped });
        assert_eq!(show.tempo(&Cues::default()), tempo(None));
        let start = Instant::now();
        let mut cues = Cues::default();
        for tap in 0..8 {
            let at = start + Duration::from_millis(500 * tap);
            let (channel, number, velocity) = (1, 69, 100);
            let note = Note {
                channel,
                number,
                velocity,
            };
            let input = Input::Note(note);
            cues.push(Arrived { at, input });
        }
        cues.advance(start + Duration::from_secs(4), &Index::default());
        assert_eq!(show.tempo(&cues), tempo(Some(120.0)));
        show.there = false;
        assert_eq!(show.tempo(&cues), None);
    }

    #[test]
    fn a_song_that_plays_by_itself_goes_through_its_phrases() {
        let song = sample();
        let showing = |seconds| {
            let on = song.score.stage_at(seconds).map(|p| Some(p?.phrase));
            texts(song.song(), on)
        };
        assert_eq!(
            showing(1.0),
            ["Narodil sa Kristus Pán", "Nám, nám narodil sa"]
        );
        assert_eq!(showing(9.0), ["Veseľme sa!"], "the second track is over");
        let picture = |seconds| alone(&song, seconds, None);
        assert!(picture(2.0).glyphs.len() > 5);
        assert_eq!(picture(1.3), picture(1.3));
    }

    #[test]
    fn a_phrase_started_by_its_note_is_the_same_picture_as_when_it_plays_by_itself() {
        let song = sample();
        let start = Instant::now();
        // The third phrase begins at 8 s when the song plays by itself. Its note comes at 20 s.
        let cues = notes(start, &[(20_000, Track::Main, 3)]);
        for ms in [0, 500, 1_250, 3_750] {
            let now = start + Duration::from_millis(20_000 + ms);
            let seconds = 8.0 + ms as f64 / 1000.0;
            for sound in [None, Some([LOUD; 2])] {
                let by_note = led(&song, &cues, &NOTES, now, sound);
                assert_eq!(by_note, alone(&song, seconds, sound), "{ms} ms");
            }
        }
        let nothing = notes(start, &[]);
        assert_eq!(led(&song, &nothing, &NOTES, start, None), Scene::default());
    }

    #[test]
    fn the_made_up_drum_plays_only_where_there_is_no_sound() {
        let song = sample();
        // The first phrase breathes with the low tones; its note comes at the start.
        let start = Instant::now();
        let cues = notes(start, &[(0, Track::Main, 1)]);
        let now = start + Duration::from_millis(2_100);
        let by_itself = |sound: Option<Sounds>| alone(&song, 2.1, sound);
        let by_notes = |sound: Option<Sounds>| led(&song, &cues, &NOTES, now, sound);
        let pictures: [&dyn Fn(Option<Sounds>) -> Scene; 2] = [&by_itself, &by_notes];
        for picture in pictures {
            assert_eq!(picture(None), picture(Some(made_up(2.1, 120.0))));
            assert_ne!(picture(None), picture(Some([Sound::SILENCE; 2])));
            assert_ne!(picture(Some([LOUD; 2])), picture(Some([Sound::SILENCE; 2])));
            // It has just become loud: that is seen in the blur.
            let louder = picture(Some([LOUD, Sound::SILENCE]));
            assert_ne!(louder, picture(Some([LOUD; 2])));
        }
    }

    #[test]
    fn no_motion_takes_a_phrase_away_when_its_end_is_not_known() {
        let motions: toml::Table =
            toml::from_str(include_str!("../../../assets/motions.toml")).unwrap();
        let lanes = |motion: &toml::Value| -> Vec<toml::Value> {
            let parts = ["whole", "words", "letters"];
            let lanes = parts.iter().filter_map(|part| motion.get(part)?.as_array());
            lanes.flatten().cloned().collect()
        };
        // Those that only leave: without their end they are nothing at all.
        let leaving = motions.iter().filter(|(_, motion)| {
            let lanes = lanes(motion);
            !lanes.is_empty() && lanes.iter().all(|lane| lane.get("leave").is_some())
        });
        let leaving: Vec<&String> = leaving.map(|(name, _)| name).collect();
        assert!(leaving.len() >= 5, "{leaving:?}");

        let start = Instant::now();
        let cues = notes(start, &[(0, Track::Main, 1)]);
        let theme = Theme::from_toml(SAMPLE_THEME).unwrap();
        let fonts = Fonts::built_in();
        let picture = |motion: &str, beats: &str, seconds: u64| {
            let song = format!(
                "number = 900\ntitle = \"x\"\nbpm = 120\n[[main]]\nnumber = 1\n\
                 text = \"Radujme sa!\"\nmotion = [{motion}]\n{beats}"
            );
            let song = Song::from_toml(&song).unwrap();
            let song = prepare(song, &theme, &fonts).unwrap();
            let now = start + Duration::from_secs(seconds);
            led(&song, &cues, &NOTES, now, None)
        };
        let still = picture("", "", 3);
        assert!(!still.glyphs.is_empty());
        for name in leaving {
            let name = format!("\"{name}\"");
            for seconds in [3, 600] {
                assert!(picture(&name, "", seconds) == still, "{name}, {seconds} s");
            }
            // The same motion does leave when the song says how long the phrase is.
            assert!(
                picture(&name, "beats = 6.1", 3) != still,
                "{name} at its end"
            );
        }
    }

    #[test]
    fn a_text_that_breathes_lives_on_while_the_band_is_silent() {
        let song = "number = 900\ntitle = \"x\"\nbpm = 120\nmotion = \"breathe\"\n\
                    [[main]]\nnumber = 1\ntext = \"Radujme sa!\"\nbeats = 40";
        let theme = Theme::from_toml(SAMPLE_THEME).unwrap();
        let song = prepare(Song::from_toml(song).unwrap(), &theme, &Fonts::built_in()).unwrap();
        let picture = |tenth: u32| {
            let seconds = f64::from(tenth) / 10.0;
            alone(&song, seconds, Some([Sound::SILENCE; 2]))
        };
        for tenth in 0..150 {
            assert!(picture(tenth) != picture(tenth + 1), "{tenth} tenths");
        }
    }

    #[test]
    fn the_made_up_sound_strikes_on_the_beat_and_fades_before_the_next() {
        let strengths = |seconds| {
            let sound = pulse(seconds, 120.0);
            [sound.low, sound.mid, sound.high, sound.level, sound.mood]
        };
        assert_eq!(strengths(0.0), [1.0, 0.5, 0.25, 0.6, 0.5]);
        assert_eq!(strengths(1.5), strengths(0.0));
        assert!(pulse(0.49, 120.0).low < 0.05);
        assert!(pulse(0.1, 120.0).low > pulse(0.2, 120.0).low);
        // The bass drum on every beat, the snare on the second and the fourth.
        let since = |hits: Hits| hits.0.map(|hit| hit.map(|hit| hit.seconds));
        let sound = pulse(1.75, 120.0);
        assert_eq!(
            since(sound.kick),
            [Some(0.25), Some(0.75), Some(1.25), Some(1.75)]
        );
        assert_eq!(since(sound.snare), [Some(0.25), Some(1.25), None, None]);
        assert_eq!(
            since(pulse(0.25, 120.0).kick),
            [Some(0.25), None, None, None]
        );
        assert_eq!(pulse(0.25, 120.0).snare, Hits::default());
        assert_eq!(sound.kick.0[3].unwrap().strength, 1.0);
    }
}
