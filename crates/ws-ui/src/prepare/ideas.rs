//! Drafts by an AI on the page: a person says how a phrase or the whole song should feel, and
//! chooses by looking. A draft that is taken is a change like any other and is not saved yet.

use super::words::Trouble;
use super::work::Work;
use ws_api::prepare::ideas::{Idea, Ideas, Silent, Wish};
use ws_api::prepare::{Change, Track};

/// The wishes that need no words, with what is asked for: one tap is enough.
pub const TAPS: [(&str, &str); 4] = [
    ("Pokojnejšie", "pokojnejšie, jemne a tichšie"),
    ("Radostnejšie", "radostnejšie, hravo a s ľahkosťou"),
    ("Silnejšie", "silnejšie, s celou kapelou"),
    ("Tvrdšie", "tvrdšie, nech to udrie"),
];

/// The drafts that are on the page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Offer {
    pub ideas: Vec<Idea>,
    /// The phrase they are for; `None` for the whole song.
    pub about: Option<(Track, u16)>,
    /// The motions that these phrases had when the drafts came.
    before: Vec<Change>,
    /// The draft that is taken.
    pub taken: Option<usize>,
}

impl Offer {
    /// `None` when the song is another version than the one that was asked about.
    pub fn new(work: &Work, wish: &Wish, ideas: Ideas) -> Option<Offer> {
        if work.draft().version != wish.draft.version {
            return None;
        }
        let ideas = ideas.ideas;
        let is_changed = |change: &Change| {
            let mut all = ideas.iter().flat_map(|idea| &idea.changes);
            all.any(|one| (one.track, one.number) == (change.track, change.number))
        };
        let mut before = work.motions();
        before.retain(is_changed);
        Some(Offer {
            about: wish.phrases.first().copied(),
            ideas,
            before,
            taken: None,
        })
    }

    /// Takes a draft, or `None` for what was there before all of them. Returns the phrase that
    /// shows it: the one that is `seen` when the draft changes it.
    pub fn take(&mut self, work: &mut Work, idea: Option<usize>, seen: usize) -> usize {
        let changes = idea.and_then(|idea| self.ideas.get(idea));
        let changes = changes.map_or(&[][..], |idea| &idea.changes);
        let motions = self.before.iter().map(|before| {
            let mut changes = changes.iter();
            let this = |one: &&Change| (one.track, one.number) == (before.track, before.number);
            changes.find(this).unwrap_or(before)
        });
        work.moves(motions);
        self.taken = idea;
        let places = changes.iter();
        let mut places = places.filter_map(|one| work.place_of(one.track, one.number));
        let first = places.clone().next().unwrap_or(seen);
        if places.any(|place| place == seen) {
            seen
        } else {
            first
        }
    }
}

/// What is asked.
pub fn wish(work: &Work, place: usize, whole: bool, words: &str) -> Option<Wish> {
    let phrase = work.phrases().get(place)?;
    let words = words.trim();
    let this = (!whole).then_some((phrase.track, phrase.number));
    (!words.is_empty()).then(|| Wish {
        draft: work.draft(),
        phrases: this.into_iter().collect(),
        words: words.into(),
    })
}

/// How much of the song a draft changes: 1 fráza, 2 frázy, 5 fráz.
pub fn reach(idea: &Idea) -> String {
    let count = idea.changes.len();
    let name = match count {
        1 => "frázu",
        2..=4 => "frázy",
        _ => "fráz",
    };
    format!("Mení {count} {name}.")
}

/// Why there are no drafts.
pub fn silent(trouble: &Trouble) -> String {
    let why = match trouble {
        Trouble::Silent(Silent::Key) => {
            "AI neprijala kľúč, alebo tu žiadny nie je. Treba ho zadať znova."
        }
        Trouble::Silent(Silent::Credit) => "Na účte u poskytovateľa AI sa minul kredit.",
        Trouble::Silent(Silent::Busy) => "AI má práve veľa otázok. Skús to o chvíľu.",
        Trouble::Silent(Silent::Away) => "AI teraz neodpovedá. Skús to o chvíľu.",
        Trouble::Silent(Silent::Nothing) => {
            "AI neprišla s ničím, čo by sa tu dalo použiť. Skús to povedať inak."
        }
        Trouble::Stale => "Skladba sa medzitým zmenila. Popros o návrhy ešte raz.",
        Trouble::Lost => "Služba neodpovedá. Skús to o chvíľu.",
        other => return other.text(),
    };
    why.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::{Phrase, Song, Used};

    fn used(was: Option<usize>, name: &str) -> Used {
        Used {
            was,
            name: name.into(),
            strength: 1.0,
            speed: 1.0,
            delay: 0.0,
        }
    }

    fn work() -> Work {
        let phrase = |number| Phrase {
            number,
            text: "Radujme sa!".into(),
            motion: vec![used(Some(0), "rise")],
            ..Phrase::default()
        };
        Work::new(Song {
            version: "a".into(),
            phrases: vec![phrase(1), phrase(2), phrase(3)],
            ..Song::default()
        })
    }

    fn idea(numbers: &[u16], name: &str) -> Idea {
        let change = |number: &u16| Change {
            number: *number,
            motion: Some(vec![used(None, name)]),
            ..Change::default()
        };
        Idea {
            changes: numbers.iter().map(change).collect(),
            ..Idea::default()
        }
    }

    fn names(work: &Work) -> Vec<&str> {
        let phrases = work.phrases().iter();
        phrases.map(|phrase| &*phrase.motion[0].name).collect()
    }

    #[test]
    fn drafts_are_tried_one_after_the_other_and_nothing_is_left_of_the_one_before() {
        let mut work = work();
        // Changed by hand before the question.
        work.replace(2, 0, "land");
        let asked = wish(&work, 0, true, " tvrdšie ").unwrap();
        assert_eq!((&*asked.words, asked.phrases.len()), ("tvrdšie", 0));
        let ideas = vec![idea(&[2, 3], "slam"), idea(&[1], "drop")];
        let mut offer = Offer::new(&work, &asked, Ideas { ideas }).unwrap();
        // The first phrase that it changes shows it.
        assert_eq!(offer.take(&mut work, Some(0), 0), 1);
        assert_eq!(names(&work), ["rise", "slam", "slam"]);
        assert_eq!(offer.take(&mut work, Some(0), 2), 2);
        assert_eq!(offer.take(&mut work, Some(1), 2), 0);
        assert_eq!(names(&work), ["drop", "rise", "land"]);
        assert_eq!(offer.taken, Some(1));
        assert_eq!(offer.take(&mut work, None, 2), 2);
        assert_eq!(names(&work), ["rise", "rise", "land"]);
        assert_eq!((offer.taken, offer.about), (None, None));
        assert!(work.unsaved(), "the change by hand is still there");
    }

    #[test]
    fn a_wish_is_about_what_is_chosen_and_drafts_for_another_version_do_not_count() {
        let work = work();
        assert_eq!(wish(&work, 1, false, "  "), None);
        assert_eq!(wish(&work, 9, false, "tichšie"), None);
        let asked = wish(&work, 1, false, "tichšie").unwrap();
        assert_eq!(asked.phrases, [(Track::Main, 2)]);
        let ideas = || Ideas {
            ideas: vec![idea(&[2], "slam")],
        };
        let offer = Offer::new(&work, &asked, ideas()).unwrap();
        assert_eq!(offer.about, Some((Track::Main, 2)));
        let mut old = asked;
        old.draft.version = "b".into();
        assert_eq!(Offer::new(&work, &old, ideas()), None);
    }

    #[test]
    fn a_draft_and_a_silence_are_told_in_words() {
        let told = [1, 3, 5].map(|count| {
            let numbers: Vec<u16> = (1..=count).collect();
            reach(&idea(&numbers, "slam"))
        });
        assert_eq!(told, ["Mení 1 frázu.", "Mení 3 frázy.", "Mení 5 fráz."]);
        let all = [
            Trouble::Silent(Silent::Key),
            Trouble::Silent(Silent::Credit),
            Trouble::Silent(Silent::Busy),
            Trouble::Silent(Silent::Away),
            Trouble::Silent(Silent::Nothing),
            Trouble::Stale,
            Trouble::Lost,
            Trouble::Refused("x".into()),
        ];
        let told: std::collections::BTreeSet<String> = all.iter().map(silent).collect();
        assert_eq!(told.len(), all.len(), "each has words of its own");
        assert!(told.contains("Takto to nejde: x"));
    }
}
