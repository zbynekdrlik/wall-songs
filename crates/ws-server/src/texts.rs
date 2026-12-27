//! Texts of Presenter as songs: a slide is shown as a whole, in the style of its song and with
//! one motion. The tuned phrases of a song file are something else and are not touched by this.

use crate::choices::Choices;
use crate::input::{Input, Tap};
use crate::recording::Recording;
use crate::words;
use std::sync::Arc;
use ws_model::lane::Lane;
use ws_model::motion::Uses;
use ws_model::song::letter_count;
use ws_model::{LedBy, Part, Phrase, SecondPlace, Song, StylePatch};
use ws_rig::presenter::Presentation;

/// The tempo of a song that has no file: Presenter does not know any.
pub const BPM: f64 = 120.0;

/// The presentations to keep ready and how they move. Their `number` is that of a song of the
/// band, or `None`: other libraries use the same numbers for other songs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Texts {
    /// The one that is chosen in Presenter.
    pub live: Option<Arc<Presentation>>,
    /// Those of the songs to come.
    pub ahead: Vec<Arc<Presentation>>,
    pub choices: Choices,
}

/// The name of a song in the choices of the operator: its number, or the id of a presentation
/// that is not a song of the band.
pub fn key_of(presentation: &Presentation) -> String {
    let number = presentation.number.map(|number| number.to_string());
    number.unwrap_or_else(|| presentation.id.clone())
}

impl Texts {
    /// The texts of a file, there before it is played.
    pub fn recorded(recording: &Recording, choices: Choices) -> Texts {
        Texts {
            live: None,
            ahead: recording.texts.clone(),
            choices,
        }
    }

    /// `true` when this was for the texts and something has to be prepared for it.
    pub fn take(&mut self, input: &Input) -> bool {
        match input {
            Input::Live(live) => self.live = Some(live.clone()),
            Input::Ahead(ahead) => self.ahead.clone_from(ahead),
            Input::Tap(Tap::Type(choose)) => self.choices.set(choose),
            Input::Note(_) | Input::Slide(_) | Input::Place(_) | Input::Away | Input::Tap(_) => {
                return false;
            }
        }
        true
    }

    /// Each presentation once. The chosen one is the newest version.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<Presentation>> {
        let live = self.live.as_ref().map(|live| &live.id);
        let ahead = self
            .ahead
            .iter()
            .filter(move |ahead| Some(&ahead.id) != live);
        self.live.iter().chain(ahead)
    }
}

/// A song with every different text of the presentation as one phrase, in the order in which they
/// come first. `motion` is the type of animation. `file` is the song file with the same number:
/// its style and its tempo count here too. A slide with the words of one of the `tuned` phrases
/// moves and looks as that phrase does, but its text stays the one of Presenter. `parts` are the
/// passages of the song.
///
/// Both tracks have the same phrases in the same place, so that a slide can leave on one while
/// the next one comes on the other.
pub fn song_of(
    presentation: &Presentation,
    file: Option<&Song>,
    motion: &Uses,
    tuned: &[Phrase],
    parts: &[Part],
) -> Song {
    let tuned: Vec<_> = tuned.iter().map(|p| (words::of(&p.text), p)).collect();
    let mut phrases: Vec<Phrase> = Vec::new();
    for page in &presentation.pages {
        if !page.text.is_empty() && phrases.iter().all(|phrase| phrase.text != page.text) {
            let heard = words::of(&page.text);
            let mut own = tuned.iter().filter(|(words, _)| *words == heard);
            let slide = Phrase::new(phrases.len() as u16 + 1, &page.text);
            phrases.push(match own.next() {
                Some((_, own)) => Phrase {
                    number: slide.number,
                    text: slide.text,
                    // It stays until the next slide.
                    beats: None,
                    ..for_places_of(&page.text, own)
                },
                None => slide,
            });
        }
    }
    let name = presentation.name.trim();
    // The number is told beside the title everywhere.
    let title = name.split_once(char::is_whitespace).map(|(_, title)| title);
    let title = title.filter(|_| presentation.number.is_some());
    Song {
        number: presentation.number.unwrap_or(0),
        title: title.unwrap_or(name).trim().into(),
        bpm: file.map_or(BPM, |file| file.bpm),
        led_by: LedBy::Presenter,
        style: file.map_or_else(StylePatch::default, |file| file.style.clone()),
        motion: Some(motion.clone()),
        kind: None,
        motions: file.map(|file| file.motions.clone()).unwrap_or_default(),
        second_place: SecondPlace::Centre,
        background: Vec::new(),
        course: ws_model::Course::default(),
        part: parts.to_vec(),
        // Both are the same text, of which one leaves.
        main: phrases.clone(),
        second: phrases,
    }
}

/// The phrase without what it says of single words and letters when they stand in other places on
/// the slide: another word would do what is meant for this one, or there is no such word. The
/// rest of the phrase is right for every text with its words.
fn for_places_of(slide: &str, phrase: &Phrase) -> Phrase {
    let words = |text: &str| -> Vec<_> { text.split_whitespace().map(words::of).collect() };
    let letters = |text: &str| -> Vec<_> { text.split_whitespace().map(letter_count).collect() };
    let same_words = words(slide) == words(&phrase.text);
    let same_letters = same_words && letters(slide) == letters(&phrase.text);
    let mut phrase = phrase.clone();
    let for_all = |lane: &Lane| lane.parts.only.is_none();
    phrase.words.retain(|lane| same_words || for_all(lane));
    phrase.letters.retain(|lane| same_letters || for_all(lane));
    phrase
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::SAMPLE_THEME;
    use ws_model::motion::Use;
    use ws_model::{Theme, Track};
    use ws_rig::presenter::Page;

    fn presentation(id: &str, number: Option<u16>, texts: &[&str]) -> Presentation {
        let page = |(i, text): (usize, &&str)| Page {
            id: format!("s{i}"),
            text: text.to_string(),
        };
        Presentation {
            id: id.into(),
            name: "020 Koleda".into(),
            library: None,
            number,
            pages: texts.iter().enumerate().map(page).collect(),
        }
    }

    #[test]
    fn every_different_text_is_one_phrase_of_both_tracks() {
        let texts = [
            "",
            "Nám, nám\nnarodil sa",
            "Radujme sa!",
            "",
            "Radujme sa!",
            "Haj",
        ];
        let song = song_of(
            &presentation("p", Some(20), &texts),
            None,
            &Uses::default(),
            &[],
            &[],
        );
        for track in Track::ALL {
            let phrases = song.track(track).iter();
            let phrases: Vec<_> = phrases.map(|p| (p.number, &*p.text, p.beats)).collect();
            let expected = [
                (1, "Nám, nám\nnarodil sa", None),
                (2, "Radujme sa!", None),
                (3, "Haj", None),
            ];
            assert_eq!(phrases, expected);
        }
        assert_eq!((song.number, &*song.title, song.bpm), (20, "Koleda", BPM));
        assert_eq!(song.second_place, SecondPlace::Centre);
    }

    #[test]
    fn it_takes_the_style_of_its_file_but_not_the_phrases() {
        let file = Song::from_toml(
            "number = 20\ntitle = \"Iný názov\"\nbpm = 90\nmotion = \"knock\"\n\
             second_place = \"below\"\n[style]\nsize = 0.5\n\
             [[motions.knock.whole]]\nset = \"z\"\nkeys = [{ beat = 0, to = 1 }]\n\
             [[main]]\nnumber = 1\ntext = \"Haj\"",
        )
        .unwrap();
        let motion = Uses(vec![Use::of("slam")]);
        let presentation = presentation("p", Some(20), &["Radujme sa!"]);
        let song = song_of(&presentation, Some(&file), &motion, &[], &[]);
        assert_eq!((song.bpm, song.style.size), (90.0, Some(0.5)));
        assert_eq!((song.motion, song.motions), (Some(motion), file.motions));
        assert_eq!(song.main.len(), 1);
        assert_eq!(song.main[0].text, "Radujme sa!");
        assert_eq!(song.second_place, SecondPlace::Centre, "they take turns");
        assert_eq!(song.title, "Koleda", "as the operator sees it in Presenter");
    }

    #[test]
    fn a_slide_moves_as_the_phrase_with_its_words() {
        let file = Song::from_toml(
            "number = 20\ntitle = \"x\"\nbpm = 90\nled_by = \"presenter\"\n\
             [[main]]\nnumber = 4\ntext = \"RADUJME SA\"\nbeats = 2\nmotion = \"slam\"\n\
             lock = { size = 0.7 }\n\
             [[main]]\nnumber = 5\ntext = \"Radujme sa.\"\nmotion = \"wipe\"",
        )
        .unwrap();
        let presentation = presentation("p", Some(20), &["Haj", "Radujme\nsa!"]);
        let usual = Uses(vec![Use::of("rise")]);
        let song = song_of(&presentation, Some(&file), &usual, &file.main, &[]);
        assert_eq!(song.motion, Some(usual));
        assert_eq!(song.main, song.second);
        let [other, own] = &song.main[..] else {
            panic!("{:?}", song.main);
        };
        assert_eq!(other, &Phrase::new(1, "Haj"));
        // The text is the one of the slide, and it stays as long as the slide. Of two phrases
        // with the same words the first one counts.
        assert_eq!(
            (own.number, &*own.text, own.beats),
            (2, "Radujme\nsa!", None)
        );
        assert_eq!(own.motion, Some(Uses(vec![Use::of("slam")])));
        assert_eq!(own.lock.size, Some(0.7));
    }

    #[test]
    fn a_lane_for_one_word_never_moves_another_one() {
        let lane = |parts: &str, only: u16| {
            format!(
                "[[main.{parts}]]\nset = \"glow\"\nonly = {only}\nkeys = [{{ beat = 0, to = 1 }}]\n"
            )
        };
        let file = Song::from_toml(&format!(
            "number = 20\ntitle = \"x\"\nbpm = 90\nled_by = \"presenter\"\n\
             [[main]]\nnumber = 1\ntext = \"Haj - haj haj\"\nmotion = \"slam\"\n{}{}\
             [[main.words]]\nset = \"y\"\nkeys = [{{ beat = 0, to = 1 }}]\n\
             [[main.whole]]\nset = \"glow\"\nkeys = [{{ beat = 0, to = 1 }}]",
            lane("words", 4),
            lane("letters", 10)
        ))
        .unwrap();
        // How many lanes of the words, of the letters and of the whole are left.
        let lanes = |slide: &str| {
            let presentation = presentation("p", Some(20), &[slide]);
            let song = song_of(
                &presentation,
                Some(&file),
                &Uses::default(),
                &file.main,
                &[],
            );
            assert_eq!(song.main[0].motion, file.main[0].motion, "{slide}");
            assert!(
                song.moves(&Theme::from_toml(SAMPLE_THEME).unwrap(), None)
                    .is_ok(),
                "{slide}"
            );
            let own = &song.main[0];
            // One lane is for all words, whichever they are.
            assert!(
                own.words.iter().any(|lane| lane.parts.only.is_none()),
                "{slide}"
            );
            [own.words.len() - 1, own.letters.len(), own.whole.len()]
        };
        assert_eq!(lanes("HAJ -\nhaj haj"), [1, 1, 1]);
        // The dash is gone: the fourth word is not there any more.
        assert_eq!(lanes("Haj, haj haj"), [0, 0, 1]);
        // As many as before, but the fourth is another one.
        assert_eq!(lanes("Haj haj haj -"), [0, 0, 1]);
        // The words are the same, their letters are not.
        assert_eq!(lanes("Haj! - haj haj"), [1, 0, 1]);
    }

    #[test]
    fn without_a_number_the_whole_name_is_the_title() {
        let song = song_of(
            &presentation("p", None, &[]),
            None,
            &Uses::default(),
            &[],
            &[],
        );
        assert_eq!((song.number, &*song.title), (0, "020 Koleda"));
        assert!(song.main.is_empty());
    }

    #[test]
    fn the_chosen_presentation_goes_before_an_older_version_of_it() {
        let [old, other, new] = [("a", "x"), ("b", "y"), ("a", "z")]
            .map(|(id, text)| Arc::new(presentation(id, None, &[text])));
        let texts = Texts {
            live: Some(new.clone()),
            ahead: vec![old, other.clone()],
            ..Texts::default()
        };
        assert_eq!(texts.iter().collect::<Vec<_>>(), [&new, &other]);
        assert_eq!(Texts::default().iter().count(), 0);
    }
}
