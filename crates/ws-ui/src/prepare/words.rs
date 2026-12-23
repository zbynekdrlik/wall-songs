//! What the page for a song says in words.

use super::work::Work;
use crate::LOST;
use ws_api::prepare::{Kind, Phrase};

/// Why something did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Somebody else has written the song since it was opened.
    Stale,
    Lost,
    /// The service says why.
    Refused(String),
}

impl Trouble {
    pub fn text(&self) -> String {
        match self {
            Trouble::Stale => {
                "Skladbu medzitým zmenil niekto iný. Tvoje zmeny sa do nej už nedajú \
                               uložiť. Načítaj ju znova a urob ich ešte raz."
                    .into()
            }
            Trouble::Lost => format!("{LOST}. Skúša sa znova."),
            Trouble::Refused(why) => format!("Takto to nejde: {why}"),
        }
    }
}

/// What the page says about what is saved.
pub fn saved(work: &Work, busy: bool) -> String {
    match (work.mistake(), work.unsaved(), work.is_before()) {
        _ if busy => "Pracuje sa…".into(),
        (Some(mistake), ..) => format!("Nedá sa uložiť: {mistake}"),
        (None, false, _) => "Všetko je uložené.".into(),
        (None, true, false) => "Máš neuložené zmeny.".into(),
        (None, true, true) => "Toto je predošlá verzia. Platiť bude, až keď ju uložíš.".into(),
    }
}

/// A number with a decimal comma and no more digits than it needs.
fn number(value: f64) -> String {
    let short = format!("{value:.2}");
    let short = short.trim_end_matches('0').trim_end_matches('.');
    short.replace('.', ",")
}

/// A length in beats: 1 doba, 2 doby, 5 dôb, 4,5 doby.
pub fn beats(value: f64) -> String {
    let text = number(value);
    let name = match text.as_str() {
        "1" => "doba",
        "2" | "3" | "4" => "doby",
        part if part.contains(',') => "doby",
        _ => "dôb",
    };
    format!("{text} {name}")
}

/// A time of the film.
pub fn seconds(value: f64) -> String {
    format!("{value:.1} s").replace('.', ",")
}

pub fn length(phrase: &Phrase) -> String {
    let beats = beats(phrase.shape.length);
    match phrase.beats {
        Some(_) => beats,
        None => "do ďalšej frázy".into(),
    }
}

/// What a block without anything to hold is about.
pub fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Comes => "príde a skončí",
        Kind::Lasts => "trvá do konca frázy",
        Kind::Leaves => "počíta sa od konca frázy",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::{Shape, Song};

    #[test]
    fn a_length_is_said_as_a_person_says_it() {
        let said = [1.0, 2.0, 4.0, 5.0, 16.0, 4.5, 0.25, 1.999_9, 21.0, 0.0].map(beats);
        let expected = [
            "1 doba",
            "2 doby",
            "4 doby",
            "5 dôb",
            "16 dôb",
            "4,5 doby",
            "0,25 doby",
            "2 doby",
            "21 dôb",
            "0 dôb",
        ];
        assert_eq!(said, expected);
        assert_eq!([0.0, 1.26, 10.0].map(seconds), ["0,0 s", "1,3 s", "10,0 s"]);
        let mut phrase = Phrase {
            shape: Shape {
                length: 8.0,
                ..Shape::default()
            },
            ..Phrase::default()
        };
        assert_eq!(length(&phrase), "do ďalšej frázy");
        phrase.beats = Some(8.0);
        assert_eq!(length(&phrase), "8 dôb");
    }

    #[test]
    fn the_page_says_what_is_not_saved() {
        let song = Song {
            phrases: vec![Phrase {
                number: 3,
                text: "Radujme sa!".into(),
                ..Phrase::default()
            }],
            ..Song::default()
        };
        let mut work = Work::new(song.clone());
        assert_eq!(saved(&work, false), "Všetko je uložené.");
        assert_eq!(saved(&work, true), "Pracuje sa…");
        work.stretch(0, 4.0);
        assert_eq!(saved(&work, false), "Máš neuložené zmeny.");
        work.write(0, String::new());
        assert_eq!(saved(&work, false), "Nedá sa uložiť: Fráza 3 nemá text.");
        let before = saved(&Work::before(song), false);
        assert_eq!(
            before,
            "Toto je predošlá verzia. Platiť bude, až keď ju uložíš."
        );
    }

    #[test]
    fn a_trouble_says_what_to_do() {
        assert!(Trouble::Stale.text().contains("Načítaj ju znova"));
        assert_eq!(Trouble::Lost.text(), "Služba neodpovedá. Skúša sa znova.");
        let refused = Trouble::Refused("the text is empty".into());
        assert_eq!(refused.text(), "Takto to nejde: the text is empty");
    }

    #[test]
    fn every_kind_of_block_is_explained() {
        let all = [Kind::Comes, Kind::Lasts, Kind::Leaves].map(kind);
        let expected = [
            "príde a skončí",
            "trvá do konca frázy",
            "počíta sa od konca frázy",
        ];
        assert_eq!(all, expected);
    }
}
