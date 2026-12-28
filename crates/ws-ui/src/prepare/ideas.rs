//! Drafts by an AI on the page: a person says how a phrase, the letters or a background should feel,
//! and chooses by looking. A draft that is taken is a change like any other and is not saved yet.

use super::words::Trouble;
use super::work::{Side, Work};
use ws_api::prepare::Change;
use ws_api::prepare::ideas::{About, Dynamics, Idea, Ideas, Made, Silent, Wish};

/// The wishes that need no words, with what is asked for: one tap is enough.
pub const TAPS: [(&str, &str); 4] = [
    ("Pokojnejšie", "pokojnejšie, jemne a tichšie"),
    ("Radostnejšie", "radostnejšie, hravo a s ľahkosťou"),
    ("Silnejšie", "silnejšie, s celou kapelou"),
    ("Tvrdšie", "tvrdšie, nech to udrie"),
];

/// The first of these for the whole song: what was heard of the band says enough.
pub const HEARD: (&str, &str) = (
    "Podľa nahrávky",
    "podľa nahrávky a slov, s jasným oblúkom od začiatku po koniec",
);

/// What is chosen on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub side: Side,
    /// The place of the phrase.
    pub place: usize,
    /// The number of the background.
    pub number: u16,
}

/// What a wish is about: what is chosen, or with `wide` the whole song and a new background.
pub fn about(work: &Work, seen: Seen, wide: bool) -> Option<About> {
    let phrase = work.phrases().get(seen.place);
    Some(match seen.side {
        Side::Texts if wide => About::Phrases(Vec::new()),
        Side::Texts => About::Phrases(phrase.map(|one| vec![(one.track, one.number)])?),
        Side::Look => About::Look,
        Side::Backgrounds => {
            let number = work.background(seen.number).map(|one| one.number);
            About::Background(number.filter(|_| !wide))
        }
        // When something is sung an AI does not hear, but it can say how strong each passage is.
        Side::Course => About::Dynamics,
    })
}

/// The drafts that are on the page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Offer {
    pub ideas: Vec<Idea>,
    about: About,
    /// The draft that is taken.
    pub taken: Option<usize>,
    /// What it has replaced, and nothing that it leaves alone. In the place of a new background
    /// there was no light at all.
    before: Made,
    /// The number of the background that it makes.
    number: u16,
}

impl Offer {
    /// `None` when the song is another version than the one that was asked about.
    pub fn new(work: &Work, wish: &Wish, ideas: Ideas) -> Option<Offer> {
        let (now, asked) = (work.draft(), &wish.draft);
        let is_same = now.version == asked.version && now.before == asked.before;
        is_same.then(|| Offer {
            ideas: ideas.ideas,
            about: wish.about.clone(),
            ..Offer::default()
        })
    }

    /// These drafts were made of what `old` has put on the page, for the same wish in other words.
    /// So the one that is taken stays the first of them, and the way back leads before all.
    pub fn after(mut self, old: Option<Offer>, work: &Work) -> Offer {
        let goes_on = |old: &Offer| {
            // Whoever wants a new background once more wants another one beside it.
            old.about == self.about && self.about != About::Background(None)
        };
        let Some(mut old) = old.filter(goes_on) else {
            return self;
        };
        old.keep(work);
        let taken = old.taken.and_then(|taken| old.ideas.get(taken));
        let Some(taken) = taken.cloned() else {
            return self;
        };
        for idea in &mut self.ideas {
            // The AI does not name a phrase that it leaves as it is on the page.
            let rest = changes(&taken).iter();
            let rest = rest.filter(|one| !has(changes(idea), one));
            let rest: Vec<Change> = rest.cloned().collect();
            if let Made::Motions(changes) = &mut idea.made {
                changes.extend(rest);
            }
        }
        self.ideas.insert(0, taken);
        Offer {
            ideas: self.ideas,
            taken: Some(0),
            ..old
        }
    }

    /// Drafts for one phrase or background are nothing to another one.
    pub fn is_for(&self, work: &Work, seen: Seen) -> bool {
        match &self.about {
            About::Phrases(phrases) if phrases.is_empty() => seen.side == Side::Texts,
            About::Background(None) => seen.side == Side::Backgrounds,
            one => about(work, seen, false).as_ref() == Some(one),
        }
    }

    /// The drafts change more than what is chosen, so each says how much.
    pub fn is_wide(&self) -> bool {
        self.about == About::Phrases(Vec::new())
    }

    /// Takes a draft, or `None` for what was there before all of them. Returns what shows it: the
    /// phrase that is `seen` when the draft changes it, and the background that it makes.
    pub fn take(&mut self, work: &mut Work, idea: Option<usize>, seen: Seen) -> Seen {
        // A second tap changes nothing: the draft may have been tuned since the first one.
        if idea != self.taken {
            self.keep(work);
            if self.taken.is_some() {
                put(work, &self.before, self.number);
            }
            self.number = match self.about {
                About::Background(Some(number)) => number,
                _ => work.free(),
            };
            if let Some(idea) = idea.and_then(|idea| self.ideas.get(idea)) {
                self.before = there(work, &idea.made, self.number);
                put(work, &idea.made, self.number);
            }
            self.taken = idea;
        }
        match idea.and_then(|idea| Some(&self.ideas.get(idea)?.made)) {
            Some(Made::Motions(changes)) => {
                let places = changes.iter();
                let mut places = places.filter_map(|one| work.place_of(one.track, one.number));
                let first = places.clone().next().unwrap_or(seen.place);
                let is_seen = places.any(|place| place == seen.place);
                let place = if is_seen { seen.place } else { first };
                Seen { place, ..seen }
            }
            Some(Made::Background(_)) => Seen {
                number: self.number,
                ..seen
            },
            Some(Made::Look(_) | Made::Dynamics(_)) | None => seen,
        }
    }

    /// The draft that is taken is from now on as it was tuned on the page.
    fn keep(&mut self, work: &Work) {
        let taken = self.taken.and_then(|taken| self.ideas.get_mut(taken));
        if let Some(idea) = taken {
            let now = there(work, &idea.made, self.number);
            // Whoever has thrown the background away can still take the draft again.
            if now != Made::Background(Vec::new()) {
                idea.made = now;
            }
        }
    }
}

/// What is on the page where a draft puts something.
fn there(work: &Work, made: &Made, number: u16) -> Made {
    match made {
        Made::Motions(changes) => {
            let mut motions = work.motions();
            motions.retain(|one| has(changes, one));
            Made::Motions(motions)
        }
        Made::Look(_) => Made::Look(work.own_look().clone()),
        Made::Background(_) => {
            let there = work.background(number).map(|one| one.loops.clone());
            Made::Background(there.unwrap_or_default())
        }
        Made::Dynamics(_) => Made::Dynamics(work.dynamics()),
    }
}

fn put(work: &mut Work, made: &Made, number: u16) {
    match made {
        Made::Motions(changes) => work.moves(changes.iter()),
        Made::Look(look) => work.wear(look.clone()),
        Made::Background(lights) => work.light(number, lights.clone()),
        Made::Dynamics(dynamics) => work.go(dynamics.clone()),
    }
}

/// Whether the phrase of a change is among those of others.
fn has(changes: &[Change], change: &Change) -> bool {
    let mut all = changes.iter();
    all.any(|one| (one.track, one.number) == (change.track, change.number))
}

/// The motions that a draft changes.
fn changes(idea: &Idea) -> &[Change] {
    match &idea.made {
        Made::Motions(changes) => changes,
        Made::Look(_) | Made::Background(_) | Made::Dynamics(_) => &[],
    }
}

/// What is asked.
pub fn wish(work: &Work, seen: Seen, wide: bool, words: &str) -> Option<Wish> {
    let words = words.trim();
    let about = about(work, seen, wide)?;
    (!words.is_empty()).then(|| Wish {
        draft: work.draft(),
        about,
        words: words.into(),
    })
}

/// How much of the song a draft changes: 1 fráza, 2 frázy, 5 fráz.
pub fn reach(idea: &Idea) -> String {
    let count = changes(idea).len();
    let name = match count {
        1 => "frázu",
        2..=4 => "frázy",
        _ => "fráz",
    };
    format!("Mení {count} {name}.")
}

/// How much a draft of the whole song changes on the wall.
pub fn turns(dynamics: &Dynamics) -> String {
    let count = dynamics.steps.len().saturating_sub(1);
    let behind = format!("Pozadie sa v skladbe zmení {count}-krát.");
    match dynamics.parts.len() {
        0 => behind,
        1 => format!("{behind} V jednej časti prídu texty inak."),
        count => format!("{behind} V {count} častiach prídu texty inak."),
    }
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
    use ws_api::prepare::{
        Background, Lit, Look, OwnLook, Part, Phrase, Property, Song, Track, Used, What,
    };

    fn used(was: Option<usize>, name: &str) -> Used {
        Used {
            was,
            name: name.into(),
            strength: 1.0,
            speed: 1.0,
            delay: 0.0,
        }
    }

    fn lit(name: &str) -> Lit {
        Lit {
            what: What::Live(name.into()),
            strength: 1.0,
            ..Lit::default()
        }
    }

    /// Three phrases and the background 2.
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
            backgrounds: vec![Background {
                number: 2,
                loops: vec![lit("rays")],
                lights: None,
            }],
            ..Song::default()
        })
    }

    fn at(place: usize) -> Seen {
        Seen {
            side: Side::Texts,
            place,
            number: 2,
        }
    }

    fn on(side: Side) -> Seen {
        Seen { side, ..at(0) }
    }

    fn idea(numbers: &[u16], name: &str) -> Idea {
        let change = |number: &u16| Change {
            number: *number,
            motion: Some(vec![used(None, name)]),
            ..Change::default()
        };
        made(Made::Motions(numbers.iter().map(change).collect()))
    }

    fn made(made: Made) -> Idea {
        Idea {
            made,
            ..Idea::default()
        }
    }

    fn offer(work: &Work, seen: Seen, wide: bool, ideas: Vec<Idea>) -> Offer {
        let asked = wish(work, seen, wide, "tichšie").unwrap();
        Offer::new(work, &asked, Ideas { ideas }).unwrap()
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
        let ideas = vec![idea(&[2, 3], "slam"), idea(&[1], "drop")];
        let mut offer = offer(&work, at(0), true, ideas);
        // The first phrase that it changes shows it.
        assert_eq!(offer.take(&mut work, Some(0), at(0)), at(1));
        assert_eq!(names(&work), ["rise", "slam", "slam"]);
        assert_eq!(offer.take(&mut work, Some(0), at(2)), at(2));
        assert_eq!(offer.take(&mut work, Some(1), at(2)), at(0));
        assert_eq!(names(&work), ["drop", "rise", "land"]);
        assert_eq!(offer.taken, Some(1));
        assert_eq!(offer.take(&mut work, None, at(2)), at(2));
        assert_eq!(names(&work), ["rise", "rise", "land"]);
        assert_eq!(offer.taken, None);
        assert!(work.unsaved(), "the change by hand is still there");
    }

    /// Whoever tunes a draft, or another phrase meanwhile, finds that work again.
    #[test]
    fn no_draft_takes_away_what_was_tuned_by_hand() {
        let mut work = work();
        let ideas = vec![idea(&[1], "slam"), idea(&[1, 3], "drop")];
        let mut offer = offer(&work, at(0), true, ideas);
        offer.take(&mut work, Some(0), at(0));
        // The draft on the page has nothing to do with this phrase.
        work.replace(2, 0, "land");
        offer.take(&mut work, Some(1), at(0));
        assert_eq!(names(&work), ["drop", "rise", "drop"]);
        offer.take(&mut work, Some(0), at(0));
        assert_eq!(names(&work), ["slam", "rise", "land"]);
        // The draft itself, and a second tap on it.
        work.replace(0, 0, "pop");
        offer.take(&mut work, Some(0), at(0));
        assert_eq!(names(&work), ["pop", "rise", "land"]);
        offer.take(&mut work, Some(1), at(0));
        offer.take(&mut work, Some(0), at(0));
        assert_eq!(names(&work), ["pop", "rise", "land"]);
        offer.take(&mut work, None, at(0));
        assert_eq!(names(&work), ["rise", "rise", "land"]);
    }

    #[test]
    fn a_wish_after_a_draft_goes_on_from_it_and_the_way_back_leads_before_all() {
        let mut work = work();
        work.replace(0, 0, "land");
        let ideas = vec![idea(&[3], "pop"), idea(&[1, 2], "slam")];
        let mut first = offer(&work, at(0), true, ideas);
        let ask = |work: &Work| offer(work, at(0), true, vec![idea(&[2, 3], "drop")]);
        let new = ask(&work);
        assert_eq!(new.clone().after(None, &work), new);
        assert_eq!(
            new.clone().after(Some(first.clone()), &work),
            new,
            "not taken"
        );

        first.take(&mut work, Some(1), at(0));
        work.replace(0, 0, "pop");
        let mut second = ask(&work).after(Some(first), &work);
        assert_eq!((second.ideas.len(), second.taken), (2, Some(0)));
        // The first phrase is not named, so it stays as the page had it.
        second.take(&mut work, Some(1), at(0));
        assert_eq!(names(&work), ["pop", "drop", "drop"]);
        second.take(&mut work, Some(0), at(0));
        assert_eq!(names(&work), ["pop", "slam", "rise"]);
        second.take(&mut work, None, at(0));
        assert_eq!(names(&work), ["land", "rise", "rise"]);

        // Drafts of one phrase, or of one background more, have a beginning of their own.
        second.take(&mut work, Some(0), at(0));
        let narrow = offer(&work, at(0), false, vec![idea(&[1], "drop")]);
        assert_eq!(narrow.clone().after(Some(second), &work), narrow);
        let seen = on(Side::Backgrounds);
        let stars = || vec![made(Made::Background(vec![lit("stars")]))];
        let mut one = offer(&work, seen, true, stars());
        one.take(&mut work, Some(0), seen);
        let more = offer(&work, seen, true, stars());
        assert_eq!(more.clone().after(Some(one), &work), more);
    }

    #[test]
    fn a_draft_that_was_thrown_away_by_hand_can_be_taken_again() {
        let mut work = work();
        let seen = on(Side::Backgrounds);
        let ideas = ["stars", "waves"].map(|name| made(Made::Background(vec![lit(name)])));
        let mut offer = offer(&work, seen, true, ideas.into());
        offer.take(&mut work, Some(0), seen);
        work.drop_background(1);
        offer.take(&mut work, Some(1), seen);
        offer.take(&mut work, Some(0), seen);
        let there = work.background(1).map(|one| one.loops.clone());
        assert_eq!(there, Some(vec![lit("stars")]));
    }

    #[test]
    fn a_background_that_somebody_adds_meanwhile_stays() {
        let mut work = work();
        let seen = on(Side::Backgrounds);
        let ideas = vec![made(Made::Background(vec![lit("stars")]))];
        let mut offer = offer(&work, seen, true, ideas);
        let own = work.begin(What::Live("waves".into()));
        let numbers = |work: &Work| -> Vec<u16> {
            let all = work.backgrounds().iter();
            all.map(|one| one.number).collect()
        };
        assert_eq!((own, numbers(&work)), (1, vec![1, 2]));
        assert_eq!(offer.take(&mut work, Some(0), seen).number, 3);
        assert_eq!(numbers(&work), [1, 2, 3]);
        offer.take(&mut work, None, seen);
        assert_eq!(numbers(&work), [1, 2]);
    }

    #[test]
    fn a_look_is_put_on_and_taken_off() {
        let mut work = work();
        let look = |font: &str| OwnLook {
            look: Look {
                font: font.into(),
                ..Look::default()
            },
            own: [Property::Font].into(),
        };
        // Tried by hand before the question.
        work.wear(look("Bevan"));
        let ideas = ["Anton", "Parisienne"].map(|font| made(Made::Look(look(font))));
        let seen = on(Side::Look);
        let mut offer = offer(&work, seen, false, ideas.into());
        for (idea, font) in [(Some(0), "Anton"), (Some(1), "Parisienne"), (None, "Bevan")] {
            assert_eq!(offer.take(&mut work, idea, seen), seen);
            assert_eq!(work.own_look(), &look(font));
        }
    }

    #[test]
    fn a_background_is_made_anew_or_instead_of_the_chosen_one() {
        let lights = |work: &Work, number| {
            let one = work.background(number)?;
            Some(one.loops.clone())
        };
        let ideas = || ["stars", "waves"].map(|name| made(Made::Background(vec![lit(name)])));
        let seen = on(Side::Backgrounds);
        let mut work = work();
        let mut instead = offer(&work, seen, false, ideas().into());
        assert_eq!(instead.take(&mut work, Some(1), seen), seen);
        assert_eq!(lights(&work, 2), Some(vec![lit("waves")]));
        assert_eq!(work.backgrounds().len(), 1);
        assert_eq!(instead.take(&mut work, None, seen), seen);
        assert!(!work.unsaved());

        let mut new = offer(&work, seen, true, ideas().into());
        let first = Seen { number: 1, ..seen };
        assert_eq!(new.take(&mut work, Some(0), seen), first);
        assert_eq!(new.take(&mut work, Some(1), first), first);
        assert_eq!(lights(&work, 1), Some(vec![lit("waves")]));
        assert_eq!(lights(&work, 2), Some(vec![lit("rays")]));
        new.take(&mut work, None, first);
        assert!(!work.unsaved(), "nothing is left of the new one");
    }

    #[test]
    fn the_draft_of_the_whole_song_is_put_on_and_taken_off() {
        let mut work = work();
        let part = |from| Part {
            from,
            to: from + 8.0,
            motion: vec![used(Some(0), "slam")],
        };
        let behind = |number, name: &str| Background {
            number,
            loops: vec![lit(name)],
            lights: None,
        };
        let before = Dynamics {
            backgrounds: vec![behind(2, "rays")],
            ..Dynamics::default()
        };
        assert_eq!(work.dynamics(), before);
        let arc = Dynamics {
            backgrounds: vec![behind(1, "rays"), behind(2, "waves")],
            steps: vec![(0.0, 1), (16.0, 2), (40.0, 0)],
            parts: vec![part(14.0), part(30.0)],
        };
        let told = |count: usize| {
            turns(&Dynamics {
                parts: vec![part(1.0); count],
                ..arc.clone()
            })
        };
        let behind = "Pozadie sa v skladbe zmení 2-krát.";
        assert_eq!(told(0), behind);
        assert_eq!(
            told(1),
            format!("{behind} V jednej časti prídu texty inak.")
        );
        assert_eq!(told(2), format!("{behind} V 2 častiach prídu texty inak."));
        let seen = on(Side::Course);
        let mut offer = offer(&work, seen, false, vec![made(Made::Dynamics(arc.clone()))]);
        assert_eq!(offer.about, About::Dynamics);
        assert!(offer.is_for(&work, seen) && !offer.is_for(&work, at(0)));
        assert!(!offer.is_wide());
        assert_eq!(offer.take(&mut work, Some(0), seen), seen);
        assert_eq!(work.dynamics(), arc);
        assert!(work.unsaved());
        offer.take(&mut work, None, seen);
        assert_eq!(work.dynamics(), before);
        assert!(!work.unsaved());
        // What was changed by hand after the draft is still there when it is taken again.
        offer.take(&mut work, Some(0), seen);
        let tuned = Dynamics {
            steps: vec![(0.0, 1), (18.0, 2), (40.0, 0)],
            ..arc
        };
        work.go(tuned.clone());
        offer.take(&mut work, None, seen);
        offer.take(&mut work, Some(0), seen);
        assert_eq!(work.dynamics(), tuned);
        // In one passage the texts move as before all.
        work.drop_part(2);
        assert_eq!(work.parts(), tuned.parts);
        work.drop_part(0);
        assert_eq!(work.parts(), &tuned.parts[1..]);
        assert_eq!(work.draft().parts.unwrap(), &tuned.parts[1..]);
        work.restore_parts();
        assert_eq!((work.parts(), work.draft().parts), (&[][..], None));
    }

    #[test]
    fn a_wish_is_about_what_is_chosen() {
        let work = work();
        assert_eq!(wish(&work, at(1), false, "  "), None);
        assert_eq!(wish(&work, at(9), false, "tichšie"), None);
        assert_eq!(
            wish(&work, at(1), false, " tichšie ").unwrap().words,
            "tichšie"
        );
        let second = About::Phrases(vec![(Track::Main, 2)]);
        let whole = About::Phrases(vec![]);
        let elsewhere = Seen {
            number: 7,
            ..on(Side::Backgrounds)
        };
        for (seen, wide, expected) in [
            (at(1), false, second),
            (at(1), true, whole),
            (on(Side::Look), false, About::Look),
            (on(Side::Backgrounds), false, About::Background(Some(2))),
            (on(Side::Backgrounds), true, About::Background(None)),
            // The song has no background yet, or not that one.
            (elsewhere, false, About::Background(None)),
            (on(Side::Course), false, About::Dynamics),
        ] {
            assert_eq!(about(&work, seen, wide), Some(expected), "{seen:?} {wide}");
        }
    }

    #[test]
    fn drafts_are_seen_where_they_belong() {
        let work = work();
        let all = [
            at(0),
            at(1),
            on(Side::Look),
            on(Side::Backgrounds),
            Seen {
                number: 1,
                ..on(Side::Backgrounds)
            },
        ];
        for (seen, wide, expected) in [
            (at(1), false, [false, true, false, false, false]),
            (at(1), true, [true, true, false, false, false]),
            (on(Side::Look), false, [false, false, true, false, false]),
            (
                on(Side::Backgrounds),
                false,
                [false, false, false, true, false],
            ),
            (
                on(Side::Backgrounds),
                true,
                [false, false, false, true, true],
            ),
        ] {
            let offer = offer(&work, seen, wide, vec![]);
            let shown = all.map(|seen| offer.is_for(&work, seen));
            assert_eq!(shown, expected, "{seen:?} {wide}");
            assert_eq!(offer.is_wide(), wide && seen.side == Side::Texts);
        }
        let mut old = wish(&work, at(1), false, "tichšie").unwrap();
        old.draft.version = "b".into();
        assert_eq!(Offer::new(&work, &old, Ideas::default()), None);
        // The version before the saved one has the version of the saved one, to be saved over it.
        let asked = wish(&work, at(1), false, "tichšie").unwrap();
        let before = Work::before(work.song().clone());
        assert_eq!(Offer::new(&before, &asked, Ideas::default()), None);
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
