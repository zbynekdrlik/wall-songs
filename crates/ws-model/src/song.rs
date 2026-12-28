//! A song: two text tracks, each a list of phrases. This is the file a person and an AI write.

use crate::background::{self, Background};
use crate::course::Course;
use crate::lane::Lane;
use crate::motion::{Lanes, Library, Motions, Uses};
use crate::moves::{Blocks, Frame, Moves, Sung};
use crate::style::{StylePatch, Theme};
use serde::Deserialize;
use unicode_segmentation::UnicodeSegmentation;

/// How long a phrase without a length stays when the song plays by itself.
const DEFAULT_BEATS: f64 = 8.0;

/// A song has two texts that can be on the wall at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Main,
    Second,
}

impl Track {
    pub const ALL: [Track; 2] = [Track::Main, Track::Second];

    pub fn name(self) -> &'static str {
        match self {
            Track::Main => "main",
            Track::Second => "second",
        }
    }
}

/// Where the second text stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SecondPlace {
    /// Where the main text stands and as large as it: the two take turns.
    #[default]
    Centre,
    /// Small, in a strip under the main text.
    Below,
}

/// Who starts the phrases of a song when its course does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LedBy {
    /// Ableton, with a note for every phrase.
    #[default]
    Notes,
    /// Presenter: a slide with the words of a phrase moves as that phrase says.
    Presenter,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Song {
    /// The number the song has everywhere (Presenter, AbleSet, Ableton).
    pub number: u16,
    pub title: String,
    pub bpm: f64,
    #[serde(default)]
    pub led_by: LedBy,
    /// What this song changes on the theme.
    #[serde(default)]
    pub style: StylePatch,
    /// The motion of every phrase that does not name one.
    pub motion: Option<Uses>,
    /// The type of animation for the text of Presenter, by its name in the theme. Without it the
    /// text moves as `motion` says, and without that as the first type.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Motions made for this song.
    #[serde(default)]
    pub motions: Motions,
    #[serde(default)]
    pub second_place: SecondPlace,
    /// Where its phrases move in another way.
    #[serde(default)]
    pub part: Vec<Part>,
    /// What is behind its texts.
    #[serde(default)]
    pub background: Vec<Background>,
    /// When its phrases and backgrounds begin. Without it the notes of Ableton say so, and the
    /// slides of Presenter where they lead the song.
    #[serde(default)]
    pub course: Course,
    #[serde(default)]
    pub main: Vec<Phrase>,
    #[serde(default)]
    pub second: Vec<Phrase>,
}

/// A passage of the song. Ableton starts the same phrase in a loud part and in a quiet one, and
/// what fits the one is wrong for the other.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The beats of the song in AbleSet from which and up to which a phrase has to start.
    pub from: f64,
    pub to: f64,
    /// Instead of the motions of the song and of its phrases.
    pub motion: Uses,
}

/// One text shown at once, with its motion.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    /// The number it is called by from outside; numbers may have holes.
    pub number: u16,
    /// A line break in the text is a line break on the wall; without one the engine breaks it.
    pub text: String,
    /// How long it stays. Without it the phrase stays until the next one of its track.
    pub beats: Option<f64>,
    /// When each of its words is sung, in beats from its start. A motion can go by it. With
    /// another number of words than the text has it says nothing.
    #[serde(default)]
    pub sung: Vec<f64>,
    /// Style that holds for this phrase whatever the song and the theme say.
    #[serde(default)]
    pub lock: StylePatch,
    /// Named motions. Without it the motion of the song counts, then that of the event.
    pub motion: Option<Uses>,
    /// The lanes of this phrase alone, on top of the named motions: of the phrase as one piece,
    /// of each word around its middle, of each letter around its middle.
    #[serde(default)]
    pub whole: Vec<Lane>,
    #[serde(default)]
    pub words: Vec<Lane>,
    #[serde(default)]
    pub letters: Vec<Lane>,
}

#[derive(Debug, thiserror::Error)]
pub enum SongError {
    #[error("the song file cannot be read: {0}")]
    Unreadable(#[from] toml::de::Error),
    #[error("song {song}: {problem}")]
    Song { song: u16, problem: String },
    #[error("song {song}, {track} track, phrase {phrase}: {problem}")]
    Phrase {
        song: u16,
        track: &'static str,
        phrase: u16,
        problem: String,
    },
}

impl Song {
    pub fn from_toml(text: &str) -> Result<Song, SongError> {
        let song: Song = toml::from_str(text)?;
        song.check()?;
        Ok(song)
    }

    pub fn track(&self, track: Track) -> &[Phrase] {
        match track {
            Track::Main => &self.main,
            Track::Second => &self.second,
        }
    }

    /// The motions with a name that its phrases can use: its own ones, those of the event and
    /// those that come with wall-songs.
    pub fn library(&self, theme: &Theme) -> Library {
        Library::shipped().with(&theme.motions).with(&self.motions)
    }

    /// The passage that a phrase belongs to when it starts at this beat of the song, by its place
    /// in the list. Phrases start with their passage, and the beat is only known to a quarter, so
    /// half a beat before the edge counts for what begins there.
    pub fn part_at(&self, beat: f64) -> Option<usize> {
        let beat = beat + 0.5;
        let mut parts = self.part.iter();
        parts.position(|part| (part.from..part.to).contains(&beat))
    }

    /// The motions that a phrase uses: those of the passage, else its own, else those of the song,
    /// else those of the event.
    pub fn uses<'a>(
        &'a self,
        theme: &'a Theme,
        phrase: &'a Phrase,
        part: Option<usize>,
    ) -> &'a Uses {
        static NOTHING: Uses = Uses(Vec::new());
        let part = part.map(|part| &self.part[part].motion);
        let usual = self.motion.as_ref().or(theme.motion.as_ref());
        let own = phrase.motion.as_ref().or(usual);
        part.or(own).unwrap_or(&NOTHING)
    }

    /// When the motions of a phrase work, by its place in its track.
    pub fn blocks(&self, theme: &Theme, track: Track, place: usize) -> Result<Blocks, SongError> {
        let phrase = &self.track(track)[place];
        let uses = self.uses(theme, phrase, None);
        let (library, frame) = (self.library(theme), phrase.frame(self.bpm));
        let length = phrase.seconds_alone(self.bpm);
        Blocks::new(uses, &library, &phrase.lanes(), &frame, length)
            .map_err(|problem| self.problem(track, phrase, problem))
    }

    /// The motion of every phrase, by track, with the motions of the event and of the song: how
    /// it is in this passage, or in the rest of the song.
    pub fn moves(&self, theme: &Theme, part: Option<usize>) -> Result<[Vec<Moves>; 2], SongError> {
        let library = self.library(theme);
        let of = |track: Track| {
            let phrases = self.track(track).iter();
            let moves = phrases.map(|phrase| {
                let uses = self.uses(theme, phrase, part);
                Moves::new(uses, &library, &phrase.lanes(), &phrase.frame(self.bpm))
                    .map_err(|problem| match part {
                        Some(part) => format!("in part {}: {problem}", part + 1),
                        None => problem,
                    })
                    .map_err(|problem| self.problem(track, phrase, problem))
            });
            moves.collect::<Result<Vec<Moves>, SongError>>()
        };
        Ok([of(Track::Main)?, of(Track::Second)?])
    }

    fn problem(&self, track: Track, phrase: &Phrase, problem: String) -> SongError {
        SongError::Phrase {
            song: self.number,
            track: track.name(),
            phrase: phrase.number,
            problem,
        }
    }

    /// Everything that would only show on the wall as a missing or frozen text.
    fn check(&self) -> Result<(), SongError> {
        if !(self.bpm.is_finite() && self.bpm > 0.0) {
            return Err(SongError::Song {
                song: self.number,
                problem: format!("the tempo is {} beats a minute", self.bpm),
            });
        }
        if self.led_by == LedBy::Presenter && !self.second.is_empty() {
            return Err(SongError::Song {
                song: self.number,
                problem: "Presenter shows one text at a time, so it leads only [[main]]".into(),
            });
        }
        let problem = self.problem_of_parts();
        let problem = problem.or_else(|| background::problem(&self.background));
        if let Some(problem) = problem.or_else(|| self.course.problem(|on, n| self.has(on, n))) {
            return Err(SongError::Song {
                song: self.number,
                problem,
            });
        }
        for track in Track::ALL {
            let phrases = self.track(track);
            for (i, phrase) in phrases.iter().enumerate() {
                let twice = phrases[..i].iter().any(|p| p.number == phrase.number);
                let problem = if twice {
                    Some("this number is used twice".into())
                } else {
                    phrase.problem()
                };
                if let Some(problem) = problem {
                    return Err(self.problem(track, phrase, problem));
                }
            }
        }
        Ok(())
    }

    /// Whether it has this phrase of a track, or without a track this background.
    fn has(&self, track: Option<Track>, number: u16) -> bool {
        match track {
            Some(track) => self.track(track).iter().any(|p| p.number == number),
            None => self.background.iter().any(|b| b.number == number),
        }
    }

    fn problem_of_parts(&self) -> Option<String> {
        for (i, Part { from, to, .. }) in self.part.iter().enumerate() {
            let number = i + 1;
            if !(*from >= 0.0 && from < to && to.is_finite()) {
                return Some(format!("part {number} goes from beat {from} to beat {to}"));
            }
            // Nobody could say which one counts.
            let before = self.part[..i].iter();
            let mut others = before
                .zip(1..)
                .filter(|(other, _)| other.from < *to && *from < other.to);
            if let Some((_, other)) = others.next() {
                return Some(format!("parts {other} and {number} overlap"));
            }
        }
        None
    }
}

impl Phrase {
    /// A text without anything of its own: it moves and looks like the song says.
    pub fn new(number: u16, text: &str) -> Phrase {
        Phrase {
            number,
            text: text.into(),
            beats: None,
            sung: Vec::new(),
            lock: StylePatch::default(),
            motion: None,
            whole: Vec::new(),
            words: Vec::new(),
            letters: Vec::new(),
        }
    }

    /// The text by lines and words, as it is written.
    pub fn lines(&self) -> impl Iterator<Item = Vec<&str>> {
        self.text
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .filter(|words| !words.is_empty())
    }

    pub fn word_count(&self) -> usize {
        self.text.split_whitespace().count()
    }

    pub fn letter_count(&self) -> usize {
        self.text.split_whitespace().map(letter_count).sum()
    }

    fn lanes(&self) -> Lanes {
        Lanes {
            whole: self.whole.clone(),
            words: self.words.clone(),
            letters: self.letters.clone(),
        }
    }

    fn frame(&self, bpm: f64) -> Frame {
        Frame {
            words: self.word_count(),
            letters: self.letter_count(),
            bpm,
            seconds: self.beats.map(|beats| beats * 60.0 / bpm),
            sung: self.is_timed().then(|| self.sung()),
        }
    }

    /// It is known when each word is sung.
    pub fn is_timed(&self) -> bool {
        self.sung.len() == self.word_count()
    }

    /// The letters of a word are sung one after another until the next word, but nobody spells a
    /// word that is held for long.
    fn sung(&self) -> Sung {
        /// The most beats from the first letter of a word to behind its last one.
        const HELD: f64 = 1.0;
        let ends = self.sung.iter().skip(1).copied().chain([f64::INFINITY]);
        let words = self.text.split_whitespace().zip(&self.sung).zip(ends);
        let letters = words.flat_map(|((word, begins), ends)| {
            let count = letter_count(word);
            let each = (ends - begins).min(HELD) / count as f64;
            (0..count).map(move |letter| begins + letter as f64 * each)
        });
        Sung {
            words: self.sung.clone(),
            letters: letters.collect(),
        }
    }

    /// How long it is on when the song plays by itself.
    pub fn seconds_alone(&self, bpm: f64) -> f64 {
        self.beats.unwrap_or(DEFAULT_BEATS) * 60.0 / bpm
    }

    fn problem(&self) -> Option<String> {
        if self.word_count() == 0 {
            return Some("the text is empty".into());
        }
        if self.beats.is_some_and(|b| !(b.is_finite() && b > 0.0)) {
            return Some("`beats` must be more than zero".into());
        }
        let forward = self.sung.is_sorted() && self.sung.iter().all(|beat| beat.is_finite());
        if !forward || self.sung.first().is_some_and(|first| *first < 0.0) {
            return Some("the beats in `sung` go forward from zero".into());
        }
        None
    }
}

/// Letters as a reader counts them: a letter with its accent is one.
pub fn letter_count(word: &str) -> usize {
    word.graphemes(true).count()
}

/// Which letter of `word` the byte `at` belongs to.
pub fn letter_at(word: &str, at: usize) -> usize {
    word.grapheme_indices(true)
        .take_while(|(start, _)| *start <= at)
        .count()
        .saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Drawing, Over, What};

    fn song(phrases: &str) -> Result<Song, SongError> {
        Song::from_toml(&format!(
            "number = 900\ntitle = \"Ukážka\"\nbpm = 120\n{phrases}"
        ))
    }

    fn refused(phrases: &str) -> String {
        song(phrases).unwrap_err().to_string()
    }

    #[test]
    fn a_phrase_knows_when_its_words_and_letters_are_sung() {
        let phrase = |sung: &str| {
            let text = "[[main]]\nnumber = 1\ntext = \"Ra\u{301}d\\n sa mu\"\n";
            song(&format!("{text}{sung}")).map(|song| song.main[0].clone())
        };
        let known = phrase("sung = [0.25, 0.85, 4]").unwrap();
        let sung = known.frame(120.0).sung.unwrap();
        assert_eq!(sung.words, [0.25, 0.85, 4.0]);
        // Until the next word, and a held one for one beat.
        let expected = [0.25, 0.45, 0.65, 0.85, 1.35, 4.0, 4.5];
        assert_eq!(sung.letters.len(), 7);
        let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-9;
        assert!(sung.letters.iter().zip(&expected).all(near), "{sung:?}");
        // With other words it is not known any more, but the song goes on.
        for other in ["", "sung = [0.25, 0.75]", "sung = [0, 1, 2, 3]"] {
            let phrase = phrase(other).unwrap();
            assert!(!phrase.is_timed() && phrase.frame(120.0).sung.is_none());
        }
        for wrong in ["[-0.5, 1, 2]", "[1, 0.5, 2]", "[0, 1, inf]", "[nan, 1, 2]"] {
            let error = phrase(&format!("sung = {wrong}")).unwrap_err().to_string();
            assert!(error.contains("go forward from zero"), "{wrong}: {error}");
        }
    }

    #[test]
    fn a_song_file_has_two_tracks_with_styles_and_lanes() {
        let song = song(
            r##"
            [style]
            font = "Big Shoulders"

            [[main]]
            number = 1
            text = "Narodil sa Kristus Pán"
            beats = 8
            [[main.whole]]
            set = "opacity"
            keys = [{ beat = 0, to = 0 }, { beat = 1, to = 1 }]
            [[main.words]]
            set = "scale"
            each = { beat = 1 }
            keys = [{ beat = 0, to = 3 }, { beat = 1, to = 1, ease = "in" }]

            [[main]]
            number = 5
            text = "Radujme sa!"
            lock = { colour = "#ff0000" }

            [[second]]
            number = 1
            text = "Veseľme sa!"
            [[second.letters]]
            set = "glow"
            only = 9
            keys = [{ second = 0.5, to = 1 }]
            "##,
        )
        .unwrap();
        assert_eq!(song.style.font.as_deref(), Some("Big Shoulders"));
        let numbers = |t: Track| song.track(t).iter().map(|p| p.number).collect::<Vec<_>>();
        assert_eq!(numbers(Track::Main), [1, 5]);
        assert_eq!(numbers(Track::Second), [1]);
        assert_eq!(song.main[0].words.len(), 1);
        assert!(song.main[1].lock.colour.is_some());
        assert_eq!(song.main[1].beats, None);
    }

    #[test]
    fn a_problem_says_where_it_is() {
        let text = refused("[[second]]\nnumber = 7\ntext = \" \"");
        assert_eq!(text, "song 900, second track, phrase 7: the text is empty");
    }

    #[test]
    fn a_number_is_unique_only_within_its_track() {
        let twice = "[[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 1\ntext = \"b\"";
        assert!(refused(twice).contains("twice"));
        assert!(
            song("[[main]]\nnumber = 1\ntext = \"a\"\n[[second]]\nnumber = 1\ntext = \"b\"")
                .is_ok()
        );
    }

    #[test]
    fn a_tempo_that_stops_the_time_is_refused() {
        for bpm in ["0", "-120", "nan", "inf"] {
            let text = format!("number = 1\ntitle = \"x\"\nbpm = {bpm}");
            let error = Song::from_toml(&text).unwrap_err().to_string();
            assert!(error.contains("tempo"), "{bpm}: {error}");
        }
    }

    #[test]
    fn notes_lead_a_song_unless_it_says_presenter_which_has_one_track() {
        let text = |track| format!("[[{track}]]\nnumber = 1\ntext = \"a\"");
        assert_eq!(song(&text("second")).unwrap().led_by, LedBy::Notes);
        let slides = |track| format!("led_by = \"presenter\"\n{}", text(track));
        assert_eq!(song(&slides("main")).unwrap().led_by, LedBy::Presenter);
        let second = refused(&slides("second"));
        assert!(second.contains("leads only [[main]]"), "{second}");
    }

    #[test]
    fn a_length_must_be_positive() {
        for beats in ["0", "-1", "nan", "inf"] {
            let text = format!("[[main]]\nnumber = 1\ntext = \"a\"\nbeats = {beats}");
            assert!(refused(&text).contains("beats"), "{beats}");
        }
    }

    fn theme(rest: &str) -> Theme {
        let style = "[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\ncapitals = true\n\
                     colour = \"#ffffff\"\nglow = \"#ffffff\"";
        Theme::from_toml(&format!("name = \"t\"\n{rest}\n{style}")).unwrap()
    }

    #[test]
    fn a_problem_of_a_lane_says_in_which_phrase_it_is() {
        let refused = |lane: &str| {
            let text = "[[main]]\nnumber = 4\ntext = \"Radujme sa!\"";
            let song = song(&format!("{text}\n{lane}")).unwrap();
            song.moves(&theme(""), None).unwrap_err().to_string()
        };
        let keys = "keys = [{ beat = 0, to = 1 }]";
        assert_eq!(
            refused(&format!("[[main.words]]\nset = \"glow\"\nonly = 3\n{keys}")),
            "song 900, main track, phrase 4: `words` lane 1: `only = 3`, but there are 2"
        );
        let letter = refused(&format!(
            "[[main.letters]]\nset = \"glow\"\nonly = 11\n{keys}"
        ));
        assert!(letter.contains("there are 10"), "{letter}");
        assert!(refused("motion = \"slm\"").contains("phrase 4: there is no motion \"slm\""));
    }

    #[test]
    fn the_motion_comes_from_the_phrase_the_song_or_the_event() {
        // Every motion is a glow of its own strength.
        let motion = |name: &str, glow: u8| {
            format!(
                "[[motions.{name}.whole]]\nset = \"glow\"\nkeys = [{{ beat = 0, to = {glow} }}]\n"
            )
        };
        let event = |usual: &str| theme(&format!("{usual}\n{}{}", motion("a", 1), motion("b", 2)));
        let glows = |usual: &str, theme: &Theme| {
            let text = format!(
                "{usual}\n{}[[main]]\nnumber = 1\ntext = \"x\"\n\
                 [[main]]\nnumber = 2\ntext = \"x\"\nmotion = \"b\"\n\
                 [[second]]\nnumber = 1\ntext = \"x\"\nmotion = []",
                motion("b", 4)
            );
            let [main, second] = song(&text).unwrap().moves(theme, None).unwrap();
            let moment = crate::Moment {
                seconds: 0.0,
                sound: crate::Sound::SILENCE,
                leaving: None,
            };
            let glow = |moves: &Moves| moves.whole(&moment).paint.glow;
            [glow(&main[0]), glow(&main[1]), glow(&second[0])]
        };
        assert_eq!(glows("", &event("")), [0.0, 4.0, 0.0]);
        assert_eq!(glows("", &event("motion = \"a\"")), [1.0, 4.0, 0.0]);
        assert_eq!(
            glows("motion = [\"a\", \"b\"]", &event("motion = \"a\"")),
            [5.0, 4.0, 0.0],
            "the song's own b counts, not that of the event"
        );
    }

    #[test]
    fn a_background_is_made_of_loops_with_a_number() {
        let read = |text: &str| song(text).map(|song| song.background);
        let two = "[[background]]\nnumber = 1\nloops = [{ file = \"Neon.mov\" }]\n\
                   [[background]]\nnumber = 4\nloops = [\n\
                   { file = \"Neon.mov\", strength = 0.5 },\n\
                   { file = \"Rain.mov\", over = \"screen\" }]\n\
                   lights = \"scene-06\"\n\
                   [[background]]\nnumber = 5\nloops = [{ live = \"rays\", strength = 0.75 }]\n";
        let of = |file: &str, over, strength| crate::Light {
            what: What::File(file.into()),
            over,
            strength,
            pulse: 0.0,
        };
        let expected = [
            (1, vec![of("Neon.mov", Over::Add, 1.0)]),
            (
                4,
                vec![
                    of("Neon.mov", Over::Add, 0.5),
                    of("Rain.mov", Over::Screen, 1.0),
                ],
            ),
            (
                5,
                vec![crate::Light {
                    what: What::Live(Drawing::Rays),
                    over: Over::Add,
                    strength: 0.75,
                    pulse: 0.0,
                }],
            ),
        ];
        let expected = expected.map(|(number, loops)| Background {
            number,
            loops,
            lights: (number == 4).then(|| "scene-06".into()),
        });
        assert_eq!(read(two).unwrap(), expected);
        assert_eq!(read("").unwrap(), []);
        let one = |number: u32, loops: &str| {
            format!("[[background]]\nnumber = {number}\nloops = [{loops}]\n")
        };
        let file = "{ file = \"a.mov\" }";
        let five = [file; 5].join(", ");
        for (text, problem) in [
            (
                one(1, file) + &one(1, file),
                "background 1: this number is used twice",
            ),
            (one(0, file), "background 0: the numbers begin with 1"),
            (one(2, ""), "background 2: it needs one to 4 loops"),
            (
                one(2, file) + "lights = \"scene 6\"\n",
                "background 2: \"scene 6\" is not the ID of a colour scene",
            ),
            (
                one(2, file) + "lights = \"\"\n",
                "background 2: \"\" is not the ID of a colour scene",
            ),
            (one(2, &five), "background 2: it needs one to 4 loops"),
            (
                one(3, "{ file = \"../a.mov\" }"),
                "\"../a.mov\" is not the name of a file",
            ),
            (one(3, "{ file = 'C:a' }"), "is not the name of a file"),
            (
                one(3, "{ over = \"add\" }"),
                "it needs either `file` or `live`",
            ),
            (
                one(3, "{ file = \"a.mov\", live = \"rays\" }"),
                "it needs either `file` or `live`",
            ),
            (one(3, "{ live = \"ray\" }"), "unknown variant `ray`"),
            (
                one(3, "{ live = \"rays\", speed = 2 }"),
                "unknown field `speed`",
            ),
            (
                one(3, "{ live = \"rays\", strength = 2 }"),
                "the strength 2 of \"Lúče\"",
            ),
            (one(3, "{ file = 'b\\a' }"), "is not the name of a file"),
            (one(3, "{ file = \" \" }"), "is not the name of a file"),
            (
                one(3, "{ file = \"a\", pulse = 0.6 }"),
                "the pulse 0.6 of \"a\" is not from 0 to 0.5",
            ),
            (
                one(3, "{ file = \"a\", pulse = -0.1 }"),
                "is not from 0 to 0.5",
            ),
            (
                one(3, "{ file = \"a\", pulse = nan }"),
                "is not from 0 to 0.5",
            ),
            (
                one(3, "{ live = \"rays\", pulse = 0.1 }"),
                "answers the drums by itself",
            ),
            (
                one(3, "{ file = \"a\", strength = 1.1 }"),
                "the strength 1.1 of \"a\"",
            ),
            (
                one(3, "{ file = \"a\", strength = -0.1 }"),
                "is not from 0 to 1",
            ),
            (
                one(3, "{ file = \"a\", strength = nan }"),
                "is not from 0 to 1",
            ),
        ] {
            let told = read(&text).unwrap_err().to_string();
            assert!(told.contains(problem), "{told}");
        }
        assert!(read(&one(1, &[file; 4].join(", "))).is_ok());
        for strength in ["0", "1"] {
            let one = one(1, &format!("{{ file = \"a\", strength = {strength} }}"));
            assert!(read(&one).is_ok());
        }
    }

    #[test]
    fn a_passage_has_motions_of_its_own_for_every_phrase_that_starts_in_it() {
        let glow = |name: &str, glow: u8| {
            format!(
                "[[motions.{name}.whole]]\nset = \"glow\"\nkeys = [{{ beat = 0, to = {glow} }}]\n"
            )
        };
        let part = |from: &str, to: &str, motion: &str| {
            format!("[[part]]\nfrom = {from}\nto = {to}\nmotion = {motion}\n")
        };
        let phrases = "[[main]]\nnumber = 1\ntext = \"x\"\n\
                       [[main]]\nnumber = 2\ntext = \"x\"\nmotion = \"a\"\n\
                       [[main.whole]]\nset = \"glow\"\nkeys = [{ beat = 0, to = 8 }]\n";
        let written = |parts: &str| {
            let motions = [glow("a", 1), glow("b", 2)].concat();
            song(&format!("motion = \"b\"\n{motions}{parts}{phrases}"))
        };
        let two = part("16", "32", "\"a\"") + &part("32", "40.5", "[]");
        let song = written(&two).unwrap();
        // A phrase on the edge belongs to what begins there, also when the place in the song is
        // told a little too early or too late.
        let parts = [15.4, 15.6, 16.4, 31.4, 31.6, 39.9, 40.1].map(|beat| song.part_at(beat));
        let expected = [None, Some(0), Some(0), Some(0), Some(1), Some(1), None];
        assert_eq!(parts, expected);
        let glows = |part| {
            let [main, _] = song.moves(&theme(""), part).unwrap();
            let moment = crate::Moment {
                seconds: 0.0,
                sound: crate::Sound::SILENCE,
                leaving: None,
            };
            [0, 1].map(|phrase: usize| main[phrase].whole(&moment).paint.glow)
        };
        assert_eq!(glows(None), [2.0, 9.0]);
        assert_eq!(
            glows(Some(0)),
            [1.0, 9.0],
            "what is said of its words stays"
        );
        assert_eq!(glows(Some(1)), [0.0, 8.0]);

        let unknown = written(&part("0", "4", "\"slm\"")).unwrap();
        let error = unknown.moves(&theme(""), Some(0)).unwrap_err().to_string();
        let told = "song 900, main track, phrase 1: in part 1: there is no motion \"slm\"";
        assert!(error.starts_with(told), "{error}");
        for (from, to) in [
            ("4", "4"),
            ("5", "4"),
            ("-1", "4"),
            ("nan", "4"),
            ("0", "inf"),
        ] {
            let error = written(&part(from, to, "[]")).unwrap_err().to_string();
            assert!(error.contains("part 1 goes from beat"), "{error}");
        }
        for (from, to) in [("0", "17"), ("31", "33"), ("20", "21"), ("0", "99")] {
            let error = written(&(two.clone() + &part(from, to, "[]"))).unwrap_err();
            let told = error.to_string();
            assert!(told.ends_with("and 3 overlap"), "{told}");
        }
        assert!(written(&(two + &part("0", "16", "[]"))).is_ok());
    }

    #[test]
    fn the_blocks_of_a_phrase_know_its_motions_and_its_length() {
        let text = "[[motions.a.whole]]\nset = \"glow\"\nkeys = [{ beat = 0, to = 1 }, { beat = 3, to = 0 }]\n\
                    [[main]]\nnumber = 1\ntext = \"x\"\n\
                    [[second]]\nnumber = 7\ntext = \"x\"\nbeats = 6\nmotion = [\"a\", \"leave\"]\n\
                    [[second.whole]]\nset = \"y\"\nkeys = [{ beat = 1, to = 1 }, { beat = 2, to = 0 }]";
        let song = song(text).unwrap();
        let theme = theme("motion = \"breathe\"");
        // 120 beats a minute.
        let blocks = song.blocks(&theme, Track::Second, 0).unwrap();
        let times = |block: &crate::Block| [block.from, block.to];
        assert_eq!(blocks.length, 3.0);
        let named: Vec<_> = blocks.named.iter().flatten().map(times).collect();
        assert_eq!(named, [[0.0, 1.5], [2.75, 3.0]]);
        assert_eq!(blocks.own.as_ref().map(times), Some([0.5, 1.0]));
        // The motion of the event, and the length that a phrase without one has.
        let blocks = song.blocks(&theme, Track::Main, 0).unwrap();
        assert_eq!((blocks.length, blocks.own), (4.0, None));
        let named: Vec<_> = blocks.named.iter().flatten().map(times).collect();
        assert_eq!(named, [[0.0, 4.0]]);

        let broken = super::Song::from_toml(
            "number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 4\ntext = \"x\"\nmotion = \"slm\"",
        );
        let error = broken.unwrap().blocks(&theme, Track::Main, 0).unwrap_err();
        let told = "song 1, main track, phrase 4: there is no motion \"slm\"";
        assert!(error.to_string().starts_with(told), "{error}");
    }

    #[test]
    fn a_phrase_ends_after_its_beats() {
        let text = "[[main]]\nnumber = 1\ntext = \"x\"\nbeats = 4\n[[main.whole]]\n\
                    set = \"glow\"\nleave = [{ beat = -1, to = 0 }, { beat = 0, to = 1 }]";
        let [main, _] = song(text).unwrap().moves(&theme(""), None).unwrap();
        let glow = |seconds| {
            let moment = crate::Moment {
                seconds,
                sound: crate::Sound::SILENCE,
                leaving: None,
            };
            main[0].whole(&moment).paint.glow
        };
        // 120 beats a minute.
        assert_eq!([glow(1.5), glow(1.75), glow(2.0)], [0.0, 0.5, 1.0]);
    }

    #[test]
    fn a_misspelt_field_is_refused() {
        assert!(refused("[[main]]\nnumber = 1\ntxt = \"a\"").contains("txt"));
    }

    #[test]
    fn lines_and_words_come_from_the_text() {
        let song = song("[[main]]\nnumber = 1\ntext = \" Narodil  sa\\n\\nKristus Pán \"").unwrap();
        let lines: Vec<_> = song.main[0].lines().collect();
        assert_eq!(lines, [vec!["Narodil", "sa"], vec!["Kristus", "Pán"]]);
        assert_eq!(song.main[0].word_count(), 4);
        assert_eq!(song.main[0].letter_count(), 19);
    }

    #[test]
    fn a_letter_with_a_separate_accent_is_one_letter() {
        let word = "Pa\u{301}n"; // P, a + accent, n
        assert_eq!(letter_count(word), 3);
        assert_eq!(letter_at(word, 0), 0);
        assert_eq!(letter_at(word, 1), 1);
        assert_eq!(letter_at(word, 2), 1, "the accent belongs to the a");
        assert_eq!(letter_at(word, 4), 2);
        assert_eq!(letter_at("ľúbi", 2), 1, "ľ takes two bytes");
    }
}
