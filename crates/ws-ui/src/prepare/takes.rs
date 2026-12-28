//! The places of a recording at which a phrase was played: which one the film shows, and what the
//! page says about it.

use ws_api::prepare::Question;
use ws_api::prepare::takes::{Lack, Take, Taken, Takes};

/// A film with the real sound of a place.
#[derive(Debug, Clone, PartialEq)]
pub struct Real {
    pub take: Take,
    /// What the film was asked with. The same question gives its sound.
    pub question: Question,
    /// How many pictures the film has.
    pub pictures: u32,
}

/// What makes a sound another one: the place, and how long the film is.
pub type Key = (u64, u32);

impl Real {
    pub fn key(&self) -> Key {
        (self.take.at, self.pictures)
    }
}

/// What is known of the phrase that a question is about.
pub fn taken<'a>(takes: &'a Takes, question: &Question) -> Option<&'a Taken> {
    let mut phrases = takes.phrases.iter();
    phrases.find(|taken| (taken.track, taken.number) == (question.track, question.number))
}

/// The number of the place that is shown: the one that was chosen when the phrase has it, else
/// the first one. `None` when there is none at all.
pub fn shown(taken: &Taken, chosen: Option<u64>) -> Option<usize> {
    let its = taken.places.iter().position(|take| Some(take.at) == chosen);
    its.or((!taken.places.is_empty()).then_some(0))
}

/// The place beside the one with this number.
pub fn beside(taken: &Taken, shown: usize, later: bool) -> Option<u64> {
    let number = match later {
        true => shown.checked_add(1),
        false => shown.checked_sub(1),
    };
    Some(taken.places.get(number?)?.at)
}

/// A time in a song, as on a clock.
fn time(second: f64) -> String {
    let seconds = second.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Where in the song the film is, and which of the places of the phrase that is.
pub fn place(taken: &Taken, shown: usize) -> Option<String> {
    let at = time(taken.places.get(shown)?.second);
    Some(match taken.places.len() {
        1 => format!("V piesni {at}"),
        count => format!("V piesni {at} ({}. z {count})", shown + 1),
    })
}

/// Why the film has a made-up drum and no sound.
pub fn lack(lack: Lack) -> &'static str {
    match lack {
        Lack::Song => "Zvuk k ukážke zatiaľ nie je: táto pieseň nie je v žiadnej nahrávke.",
        Lack::Foreign => {
            "Zvuk k ukážke nie je: keď sa pieseň nahrávala, v sále hrala iná hudba, nie naša kapela."
        }
        Lack::Phrase => "Zvuk k ukážke nie je: v poslednej nahrávke piesne táto fráza nezaznela.",
        Lack::Words => "Zvuk k ukážke nie je: keď sa pieseň nahrávala, mala táto fráza iný text.",
        Lack::Silence => "Zvuk k ukážke nie je: na tomto mieste je v nahrávke ticho.",
        Lack::End => {
            "Zvuk k ukážke nie je: nahrávka tu končí. Ak sa práve nahráva, skús to o chvíľu."
        }
        Lack::Files => "Zvuk k ukážke nie je: nahrávka tohto miesta sa nedá prečítať.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::Track;

    fn phrase(number: u16, seconds: &[f64]) -> Taken {
        let take = |second: &f64| Take {
            at: 1_000 + *second as u64,
            second: *second,
            faster: 1.0,
            passage: false,
        };
        Taken {
            track: Track::Second,
            number,
            places: seconds.iter().map(take).collect(),
            lack: None,
        }
    }

    #[test]
    fn a_phrase_begins_with_its_first_place_and_goes_to_those_beside_it() {
        let taken = phrase(1, &[5.0, 65.9, 257.0]);
        assert_eq!(shown(&taken, None), Some(0));
        assert_eq!(shown(&taken, Some(1_257)), Some(2));
        assert_eq!(shown(&taken, Some(7)), Some(0), "of another phrase");
        assert_eq!(shown(&phrase(1, &[]), Some(7)), None);
        let beside = |shown, later| beside(&taken, shown, later);
        assert_eq!([beside(0, false), beside(0, true)], [None, Some(1_065)]);
        assert_eq!([beside(2, false), beside(2, true)], [Some(1_065), None]);
    }

    #[test]
    fn a_place_is_told_as_a_person_would_say_it() {
        let taken = phrase(1, &[5.0, 65.9, 257.0]);
        let told = [0, 1, 2, 3].map(|shown| place(&taken, shown));
        let expected = [
            Some("V piesni 0:05 (1. z 3)".to_string()),
            Some("V piesni 1:05 (2. z 3)".to_string()),
            Some("V piesni 4:17 (3. z 3)".to_string()),
            None,
        ];
        assert_eq!(told, expected);
        let only = place(&phrase(1, &[60.0]), 0);
        assert_eq!(only.unwrap(), "V piesni 1:00");
    }

    #[test]
    fn a_question_is_about_one_phrase_of_one_track() {
        let main = Taken {
            track: Track::Main,
            ..phrase(2, &[])
        };
        let takes = Takes {
            phrases: vec![main, phrase(1, &[]), phrase(2, &[3.0])],
        };
        let question = |number| Question {
            track: Track::Second,
            number,
            ..Question::default()
        };
        assert_eq!(taken(&takes, &question(2)), Some(&takes.phrases[2]));
        assert_eq!(taken(&takes, &question(3)), None);
        let real = Real {
            take: takes.phrases[2].places[0],
            question: question(2),
            pictures: 50,
        };
        assert_eq!(real.key(), (1_003, 50));
    }

    #[test]
    fn every_lack_is_said_in_words_of_its_own() {
        let all = [
            (Lack::Song, "v žiadnej nahrávke"),
            (Lack::Foreign, "iná hudba"),
            (Lack::Phrase, "nezaznela"),
            (Lack::Words, "iný text"),
            (Lack::Silence, "ticho"),
            (Lack::End, "skús to o chvíľu"),
            (Lack::Files, "nedá prečítať"),
        ];
        for (one, words) in all {
            let said = lack(one);
            assert!(
                said.starts_with("Zvuk k ukážke") && said.contains(words),
                "{said}"
            );
        }
    }
}
