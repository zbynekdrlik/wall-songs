//! The pages `/prepare` and `/prepare/<number>`: the songs, one song with its phrases, and the
//! changes that a person makes by hand. A change is looked at first ([`Question`]) and saved later
//! ([`Draft`]). All times are in beats of the song.

pub mod course;
pub mod ideas;
mod look;
mod loops;
pub mod sung;
pub mod takes;

pub use loops::short;

use crate::{Event, Readiness};
use course::Course;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The most letters of one phrase. The time to place them grows much faster than their number,
/// so a mistake in a text could keep the PC of the wall busy for minutes. A song has 100.
pub const LETTERS: usize = 500;

/// The header of a refusal when a change is possible only in the song file itself. It carries
/// the [`Spot`].
pub const ELSEWHERE: &str = "x-only-in-the-file";

/// What cannot be changed on the page: `{"phrase":["main",3]}`, `"backgrounds"`, `"course"`,
/// `"parts"` or `"look"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spot {
    Phrase(Track, u16),
    Backgrounds,
    Course,
    Parts,
    Look,
}

/// `GET /api/prepare/songs`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Songs {
    /// wall-songs is off: nobody asks AbleSet and Presenter, and how ready the songs are is not
    /// known.
    #[serde(default)]
    pub off: bool,
    pub event: Event,
    /// Every song file, those of the event as well, by the number of the song.
    pub files: Vec<File>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub number: u16,
    /// `None` when the file cannot be read.
    pub title: Option<String>,
    pub readiness: Readiness,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    #[default]
    Main,
    Second,
}

/// `POST /api/prepare/songs/<number>`: from what the first version of a song is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "lowercase")]
pub enum Begin {
    /// The slides that Presenter has for a song of the event.
    Slides,
}

/// `GET /api/prepare/songs/<number>`, and the answer to a saved change.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Song {
    pub number: u16,
    pub title: String,
    /// Beats a minute, as its file says.
    pub bpm: f64,
    /// Another text of the file is another version.
    pub version: String,
    /// An older version is kept.
    pub has_before: bool,
    /// In the order of the file, the main track first.
    pub phrases: Vec<Phrase>,
    /// What a phrase can use, by the alphabet.
    pub motions: Vec<Motion>,
    /// In the order of the file.
    pub backgrounds: Vec<Background>,
    #[serde(default)]
    pub course: Course,
    /// The band's set in Ableton says when the texts of the course are sung. These are the ones
    /// that it does not have, by their beats. `None` when it has nothing of the song.
    #[serde(default)]
    pub by_set: Option<Vec<(Track, f64)>>,
    /// Where its texts move otherwise.
    #[serde(default)]
    pub parts: Vec<Part>,
    /// The slides of Presenter start its phrases where its course does not, instead of notes.
    #[serde(default)]
    pub by_slides: bool,
    /// The second texts stand under the main ones. Else both take turns in one place.
    #[serde(default)]
    pub second_below: bool,
    pub look: OwnLook,
    /// The style of the event, which the song takes the rest from.
    pub event: Style,
    pub fonts: Vec<Font>,
    /// There is an AI to ask for [`ideas`].
    #[serde(default)]
    pub ideas: bool,
}

/// What is behind the texts from the note of Ableton with its number on.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Background {
    pub number: u16,
    /// From the lowest one up.
    pub loops: Vec<Lit>,
    /// The colour scene of the lights of the hall that begins with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lights: Option<String>,
}

/// One of the lights of a background.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Lit {
    #[serde(flatten)]
    pub what: What,
    pub over: Over,
    /// From 0 to 1.
    pub strength: f32,
    /// How much larger a loop is at a hit of the bass drum, 0 is not at all.
    #[serde(default)]
    pub pulse: f32,
}

/// Where a light comes from: `"file": "Neon.mov"` or `"live": "rays"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// The name of a loop or a photo.
    File(String),
    /// The name of a drawing that moves with the band. Its small picture is at
    /// `GET /api/prepare/drawings/<name>` in the colours of [`Colours`].
    Live(String),
}

impl Default for What {
    fn default() -> What {
        What::File(String::new())
    }
}

/// The colours of the drawings. Each is written as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Colours {
    /// The light around the letters.
    pub light: String,
    /// The second colour.
    pub second: String,
    pub letters: String,
}

/// `POST /api/prepare/film`: the film of a background alone, which need not be in any song.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Alone {
    pub loops: Vec<Lit>,
    pub bpm: f64,
    pub colours: Colours,
    /// The whole picture, not only what the wall shows of it.
    #[serde(default)]
    pub whole: bool,
}

/// How a light comes to what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Over {
    #[default]
    Add,
    /// It fills only what is dark.
    Screen,
}

/// `GET /api/prepare/loops`: the files that a background can be made of.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Loops {
    /// By the alphabet.
    pub files: Vec<LoopFile>,
    /// So many of them nobody has looked at yet; more is known of them in a moment.
    pub unseen: usize,
    /// The folders that cannot be read, or why there are none.
    pub errors: Vec<String>,
}

/// A loop or a photo. Its small picture is at `GET /api/prepare/loops/<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LoopFile {
    pub name: String,
    /// Another file with the name has another one. `None` until somebody has looked at it, and
    /// so long it has no picture.
    pub version: Option<String>,
    /// What its name says about it.
    pub pace: Option<Pace>,
    pub shade: Option<Shade>,
    /// Why it cannot be used.
    pub trouble: Option<String>,
}

/// How much moves in a loop, as those who make them say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Subtle,
    Slow,
    Medium,
    Fast,
    Hyper,
}

/// The colour that most of the light has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shade {
    Red,
    Gold,
    Green,
    Blue,
    Violet,
    Pink,
    /// Several of them.
    Many,
    /// White or grey.
    None,
}

/// A motion with a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motion {
    pub name: String,
    /// What a person calls it.
    pub label: String,
    /// What it looks like.
    pub about: String,
    /// `None` when its file does not say it.
    pub feel: Option<Feel>,
    /// `None` when it does nothing.
    pub kind: Option<Kind>,
    /// Its words go in the moment they are sung.
    #[serde(default)]
    pub sung: bool,
}

/// The feeling that a motion gives to the words, from the softest to the hardest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feel {
    Calm,
    Joyful,
    Strong,
    Hard,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Phrase {
    pub track: Track,
    pub number: u16,
    pub text: String,
    /// How long it stays; without it the next phrase of its track ends it.
    pub beats: Option<f64>,
    /// When each word is sung, in beats from the start of the phrase. With another number of
    /// words than the text has it is not known.
    #[serde(default)]
    pub sung: Vec<f64>,
    /// Its motions are those of the song or of the event. A change here is for this phrase alone.
    pub usual: bool,
    pub motion: Vec<Used>,
    pub shape: Shape,
    /// What of its look it says itself, whatever the song has.
    #[serde(default)]
    pub own: BTreeSet<Property>,
}

/// A named motion in the list of a phrase.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Used {
    /// Its place in the list as the file has it; `None` for a new one. What the page does not
    /// know about the use of a motion stays as it is there.
    pub was: Option<usize>,
    pub name: String,
    pub strength: f32,
    pub speed: f64,
    pub delay: f64,
}

/// A passage of the song in which the texts move like this, whatever they or the song say. A text
/// belongs to it when it begins there; the beats are those of AbleSet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Part {
    pub from: f64,
    pub to: f64,
    pub motion: Vec<Used>,
}

/// A phrase on the timeline.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Shape {
    /// How long the phrase is on, also when nothing says it.
    pub length: f64,
    /// One for each motion, in their order. `None` when the motion does nothing in this phrase,
    /// as one that leaves when the phrase has no `beats`.
    pub blocks: Vec<Option<Block>>,
    /// Which of them do nothing only because the phrase jumps with the band: their light would
    /// blink meanwhile.
    #[serde(default)]
    pub dark: Vec<bool>,
    /// The lanes that only this phrase has, all together.
    pub own: Option<Block>,
}

/// When a motion works, from the start of the phrase.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Block {
    pub from: f64,
    pub to: f64,
    pub kind: Kind,
    /// Its `delay` changes something.
    pub shifts: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// It does its work once and is done.
    Comes,
    /// It goes on to the end of the phrase.
    Lasts,
    /// It is counted from the end of the phrase.
    Leaves,
}

/// What is different in one phrase. What is not named stays as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    pub track: Track,
    pub number: u16,
    pub text: Option<String>,
    pub beats: Option<f64>,
    pub sung: Option<Vec<f64>>,
    /// The whole list: those that were there in their order, then the new ones.
    pub motion: Option<Vec<Used>>,
}

/// Changes of a song. `PUT /api/prepare/songs/<number>` saves them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Draft {
    /// The version of the file that is on the page.
    pub version: String,
    /// The changes are for the version before that one.
    #[serde(default)]
    pub before: bool,
    #[serde(default)]
    pub changes: Vec<Change>,
    /// All backgrounds of the song when one of them is different.
    #[serde(default)]
    pub backgrounds: Option<Vec<Background>>,
    /// All passages with motions of their own when one of them is different.
    #[serde(default)]
    pub parts: Option<Vec<Part>>,
    /// The whole course when it is different.
    #[serde(default)]
    pub course: Option<Course>,
    /// The look of the whole song when it is different.
    #[serde(default)]
    pub look: Option<OwnLook>,
    /// The look that the page began with. What is the same in it nobody has changed: when the
    /// event has another value by now, that one counts.
    #[serde(default)]
    pub seen: Option<Look>,
}

/// So many pictures of songs can be asked for at a time.
pub const POSTERS: usize = 64;

/// So many pictures a stretch of a song can have, four seconds of it.
pub const STRETCH: u32 = 100;

/// The pictures of a film in a second.
pub const RATE: u32 = 25;

/// `POST …/stretch`: a song as the wall would show it from a beat on, with changes that are not
/// saved. The answer is a film. Its course leads it; a song without one goes as it was played.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Stretch {
    #[serde(flatten)]
    pub draft: Draft,
    pub beat: f64,
    pub count: u32,
    /// So many pictures are for a second. Fewer than usual are for a slow computer or line.
    #[serde(default = "usual")]
    pub rate: u32,
    /// The time that it was played, by [`course::Heard::zero`]: the pictures go in its tempo and
    /// with its sound. Without it the tempo is that of the file, and a drum is made up.
    #[serde(default)]
    pub zero: Option<u64>,
}

fn usual() -> u32 {
    RATE
}

/// How a phrase would be with changes that are not saved: `POST …/look`, `POST …/film` and
/// `POST …/sound`, which is what the film of the same question sounds like.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Question {
    #[serde(flatten)]
    pub draft: Draft,
    pub track: Track,
    pub number: u16,
    /// What is behind it in the film; nothing is black.
    #[serde(default)]
    pub behind: Vec<Lit>,
    /// Where it was played, by [`takes::Take::at`]: the film is drawn with the real sound of that
    /// place. Without it a drum is made up.
    #[serde(default)]
    pub take: Option<u64>,
    /// The film shows the whole picture, not only what the wall shows of it.
    #[serde(default)]
    pub whole: bool,
}

/// The answer to `POST …/look`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Looked {
    pub shape: Shape,
    /// What is done differently than the song asks.
    pub notes: Vec<String>,
}

/// What a person calls one property of the look of the letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Property {
    /// With its weight.
    Font,
    Size,
    Capitals,
    Colour,
    /// The light around the letters.
    Glow,
    /// The second colour, which some motions go to.
    Accent,
    /// The line along the edge, which some motions turn on.
    Outline,
    /// How dark it is, and its colour.
    Shadow,
}

/// How letters look. A colour is written as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Look {
    pub font: String,
    pub weight: f32,
    /// 1 is the usual one.
    pub size: f32,
    pub capitals: bool,
    pub colour: String,
    pub glow: String,
    pub accent: String,
    pub outline: String,
    /// From 0 to 1.
    pub shadow: f32,
    pub shadow_colour: String,
}

/// The look of one song.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OwnLook {
    /// How its letters look, with what it takes from the event.
    pub look: Look,
    /// The song says these itself; the others are those of the event.
    pub own: BTreeSet<Property>,
}

/// The look that the event gives to its songs.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Style {
    pub look: Look,
    /// These are the same in every phrase, whatever the songs say.
    pub everywhere: BTreeSet<Property>,
    /// The LED wall that every text has to fit into.
    pub wall: Wall,
}

/// The size of the LED wall, in points of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Wall {
    pub width: u32,
    pub height: u32,
}

/// `GET /api/prepare/style`, and the answer to a saved one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EventStyle {
    /// Another text of the file is another version.
    pub version: String,
    /// An older version is kept.
    pub has_before: bool,
    pub style: Style,
    pub fonts: Vec<Font>,
    /// The songs of the event in its order; without an event those that have a file.
    pub songs: Vec<Styled>,
}

/// A font that can be chosen. Its file is at `GET /api/prepare/fonts/<file>`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Font {
    pub family: String,
    pub weight: f32,
    /// Another file has another name.
    pub file: String,
    /// The characters of the songs that it cannot write.
    pub missing: String,
}

/// What of its look a song says itself.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Styled {
    pub number: u16,
    pub title: String,
    /// What the song or one of its phrases sets.
    pub own: BTreeSet<Property>,
    /// The phrases that show how the song looks: one that has the look of the song, and one that
    /// has a look of its own, if there is one.
    pub shown: Vec<(Track, u16)>,
}

/// `PUT /api/prepare/style` saves the style of the event.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StyleDraft {
    /// The version of the file that is on the page.
    pub version: String,
    /// It is the version before that one, changed or not.
    #[serde(default)]
    pub before: bool,
    pub style: Style,
}

/// `POST /api/prepare/style/look`: how these phrases would look with a style that is not saved.
/// The answer is a JPEG as for a film, one picture for each of them in their order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Posters {
    pub style: Style,
    pub phrases: Vec<Poster>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Poster {
    pub song: u16,
    pub track: Track,
    pub phrase: u16,
}

/// The answer to `POST …/film` is one JPEG with all the pictures of the film in reading order.
/// These are the names of its headers.
pub mod film {
    /// How many pictures there are.
    pub const COUNT: &str = "x-film-count";
    /// How many stand next to each other.
    pub const COLUMNS: &str = "x-film-columns";
    pub const WIDTH: &str = "x-film-width";
    pub const HEIGHT: &str = "x-film-height";
    /// How many are shown in a second.
    pub const RATE: &str = "x-film-rate";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_has_the_usual_pictures_unless_it_says_so() {
        let stretch = |more: &str| {
            let text = format!(r#"{{"version":"a1","beat":4.5,"count":3{more}}}"#);
            serde_json::from_str::<Stretch>(&text).unwrap()
        };
        assert_eq!(stretch("").rate, 25);
        assert_eq!(stretch(r#","rate":6"#).rate, 6);
    }

    #[test]
    fn what_a_person_changes_is_short_on_the_wire() {
        let change = r#"{"version":"a1","changes":[{"track":"second","number":3,"beats":6}],
                         "track":"second","number":3}"#;
        let question: Question = serde_json::from_str(change).unwrap();
        let expected = Question {
            draft: Draft {
                version: "a1".into(),
                before: false,
                changes: vec![Change {
                    track: Track::Second,
                    number: 3,
                    beats: Some(6.0),
                    ..Change::default()
                }],
                backgrounds: None,
                parts: None,
                course: None,
                look: None,
                seen: None,
            },
            track: Track::Second,
            number: 3,
            behind: Vec::new(),
            take: None,
            whole: false,
        };
        assert_eq!(question, expected);
        let json = serde_json::to_string(&expected).unwrap();
        assert_eq!(serde_json::from_str::<Question>(&json).unwrap(), expected);
        let spots = [Spot::Phrase(Track::Main, 3), Spot::Backgrounds, Spot::Look];
        let json = serde_json::to_string(&spots).unwrap();
        assert_eq!(json, r#"[{"phrase":["main",3]},"backgrounds","look"]"#);
        assert_eq!(serde_json::from_str::<[Spot; 3]>(&json).unwrap(), spots);
        // Without the version nobody knows what is changed.
        assert!(serde_json::from_str::<Draft>("{\"changes\":[]}").is_err());
    }
}
