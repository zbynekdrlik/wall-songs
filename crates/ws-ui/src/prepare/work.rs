//! A song while somebody works on it: what the service told, what is different by now, and what
//! has to be sent to look at it or to save it.

pub mod course;

use std::collections::BTreeSet;
use ws_api::prepare::course::Course;
use ws_api::prepare::ideas::Dynamics;
use ws_api::prepare::sung::Words;
use ws_api::prepare::{
    Alone, Background, Block, Change, Colours, Draft, Feel, Kind, Lit, Look, Motion, Over, OwnLook,
    Part, Phrase, Property, Question, Shape, Song, Track, Used, What,
};

/// More loops than this over each other are one grey light.
pub const LOOPS: usize = 4;

/// What of a song is worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Texts,
    Look,
    Backgrounds,
    /// When its texts and backgrounds begin.
    Course,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Work {
    /// The song as the service told it.
    base: Song,
    /// `base` is the version before the one that is saved.
    before: bool,
    /// The phrases as they are on the page.
    phrases: Vec<Phrase>,
    /// The same for what is behind them, by the number.
    backgrounds: Vec<Background>,
    look: OwnLook,
    course: Course,
    /// Where the texts move otherwise.
    parts: Vec<Part>,
}

impl Work {
    /// The song as it is saved.
    pub fn new(base: Song) -> Work {
        let mut base = base;
        base.backgrounds.sort_by_key(|one| one.number);
        Work {
            before: false,
            phrases: base.phrases.clone(),
            backgrounds: base.backgrounds.clone(),
            look: base.look.clone(),
            course: base.course.clone(),
            parts: base.parts.clone(),
            base,
        }
    }

    /// The version before the one that is saved. It counts only when it is saved again.
    pub fn before(base: Song) -> Work {
        Work {
            before: true,
            ..Work::new(base)
        }
    }

    pub fn song(&self) -> &Song {
        &self.base
    }

    pub fn is_before(&self) -> bool {
        self.before
    }

    pub fn phrases(&self) -> &[Phrase] {
        &self.phrases
    }

    fn motion(&self, name: &str) -> Option<&Motion> {
        self.base.motions.iter().find(|motion| motion.name == name)
    }

    /// What the page calls a motion.
    pub fn label(&self, name: &str) -> String {
        let motion = self.motion(name);
        motion.map_or(name, |motion| &motion.label).into()
    }

    /// The motions to choose from, by the feeling they give, the softest first. The one `instead`
    /// is replaced by one that works at the same time: a text that comes needs something else that
    /// brings it.
    pub fn choice(&self, instead: Option<&str>) -> Vec<(Option<Feel>, Vec<Motion>)> {
        let kind = instead.and_then(|name| self.motion(name)?.kind);
        let fits = |motion: &&Motion| {
            kind.is_none() || (motion.kind == kind && Some(&*motion.name) != instead)
        };
        let feels = [Feel::Calm, Feel::Joyful, Feel::Strong, Feel::Hard];
        let feels = feels.map(Some).into_iter().chain([None]);
        let groups = feels.map(|feel| {
            let motions = self.base.motions.iter().filter(fits);
            let mut motions: Vec<_> = motions.filter(|one| one.feel == feel).cloned().collect();
            // What brings a text, what goes on while it is there, what takes it away.
            motions.sort_by_key(|one| one.kind.map(|kind| kind as u8));
            (feel, motions)
        });
        groups.filter(|(_, motions)| !motions.is_empty()).collect()
    }

    /// Somebody would lose something.
    pub fn unsaved(&self) -> bool {
        self.before
            || !self.changes().is_empty()
            || self.backgrounds != self.base.backgrounds
            || self.look != self.base.look
            || self.course != self.base.course
            || self.parts != self.base.parts
    }

    /// The phrases that are different, and what of them is.
    fn changes(&self) -> Vec<Change> {
        let pairs = self.base.phrases.iter().zip(&self.phrases);
        let changes = pairs.filter_map(|(was, now)| {
            let change = Change {
                track: now.track,
                number: now.number,
                text: (now.text != was.text).then(|| now.text.clone()),
                beats: now.beats.filter(|_| now.beats != was.beats),
                sung: (now.sung != was.sung).then(|| now.sung.clone()),
                motion: (now.motion != was.motion).then(|| now.motion.clone()),
            };
            let nothing = Change {
                track: now.track,
                number: now.number,
                ..Change::default()
            };
            (change != nothing).then_some(change)
        });
        changes.collect()
    }

    /// What is saved.
    pub fn draft(&self) -> Draft {
        Draft {
            version: self.base.version.clone(),
            before: self.before,
            changes: self.changes(),
            backgrounds: (self.backgrounds != self.base.backgrounds)
                .then(|| self.backgrounds.clone()),
            parts: (self.parts != self.base.parts).then(|| self.parts.clone()),
            course: (self.course != self.base.course).then(|| self.course.clone()),
            look: (self.look != self.base.look).then(|| self.look.clone()),
            seen: (self.look != self.base.look).then(|| self.base.look.look.clone()),
        }
    }

    /// How a phrase would be. The changes of the others do not matter for it, so its film is not
    /// drawn again because of them, and of the backgrounds only the one that is seen `behind` it.
    /// The passages do: it can move otherwise in them.
    /// There is nothing to ask about a phrase without a text.
    pub fn question(&self, place: usize, behind: Option<u16>) -> Option<Question> {
        let phrase = self.phrases.get(place).filter(|phrase| has_text(phrase))?;
        let mut draft = self.draft();
        let this = |change: &Change| (change.track, change.number) == (phrase.track, phrase.number);
        draft.changes.retain(this);
        draft.backgrounds = None;
        draft.course = None;
        let behind = self
            .backgrounds
            .iter()
            .find(|one| Some(one.number) == behind);
        Some(Question {
            draft,
            track: phrase.track,
            number: phrase.number,
            behind: behind.map(|one| one.loops.clone()).unwrap_or_default(),
            take: None,
            whole: false,
        })
    }

    /// Why it cannot be saved like this.
    pub fn mistake(&self) -> Option<String> {
        let mut phrases = self.phrases.iter();
        let empty = phrases.find(|phrase| !has_text(phrase))?;
        Some(format!("Fráza {} nemá text.", empty.number))
    }

    /// Puts the motions of one phrase back as they were, or all of it when they are. Its other
    /// changes and those of the other phrases stay.
    pub fn restore(&mut self, track: Track, number: u16) {
        let pairs = self.phrases.iter_mut().zip(&self.base.phrases);
        for (now, was) in pairs.filter(|(_, was)| (was.track, was.number) == (track, number)) {
            if now.motion == was.motion {
                now.clone_from(was);
            } else {
                now.motion.clone_from(&was.motion);
                now.shape.blocks.clone_from(&was.shape.blocks);
                now.shape.dark.clone_from(&was.shape.dark);
            }
        }
    }

    /// The motions of every phrase as they are on the page.
    pub fn motions(&self) -> Vec<Change> {
        let phrases = self.phrases.iter().map(|phrase| Change {
            track: phrase.track,
            number: phrase.number,
            motion: Some(phrase.motion.clone()),
            ..Change::default()
        });
        phrases.collect()
    }

    pub fn place_of(&self, track: Track, number: u16) -> Option<usize> {
        let mut phrases = self.phrases.iter();
        phrases.position(|phrase| (phrase.track, phrase.number) == (track, number))
    }

    /// Gives phrases other motions, and nothing else. Where their blocks are the service has to
    /// say.
    pub fn moves<'a>(&mut self, changes: impl Iterator<Item = &'a Change>) {
        for change in changes {
            let place = self.place_of(change.track, change.number);
            let phrase = place.and_then(|place| self.phrases.get_mut(place));
            if let (Some(phrase), Some(motion)) = (phrase, &change.motion)
                && phrase.motion != *motion
            {
                phrase.motion.clone_from(motion);
                phrase.shape.blocks = vec![None; motion.len()];
                phrase.shape.dark.clear();
            }
        }
    }

    /// Tells a phrase when its words are sung. With another text on the page than was listened to
    /// nobody knows it.
    fn time(&mut self, words: &Words) {
        let place = self.place_of(words.track, words.number);
        if let Some(phrase) = place.and_then(|place| self.phrases.get_mut(place))
            && words_of(phrase) == words.sung.len()
        {
            phrase.sung.clone_from(&words.sung);
        }
    }

    pub fn write(&mut self, place: usize, text: String) {
        if let Some(phrase) = self.phrases.get_mut(place) {
            phrase.text = text;
        }
    }

    /// Makes a phrase longer or shorter. What goes on to its end or counts from it moves along.
    pub fn stretch(&mut self, place: usize, beats: f64) {
        let Some(phrase) = self.phrases.get_mut(place) else {
            return;
        };
        let by = beats - phrase.shape.length;
        phrase.beats = Some(beats);
        phrase.shape.length = beats;
        let blocks = phrase.shape.blocks.iter_mut();
        for block in blocks.chain([&mut phrase.shape.own]).flatten() {
            match block.kind {
                Kind::Comes => {}
                Kind::Lasts => block.to += by,
                Kind::Leaves => (block.from, block.to) = (block.from + by, block.to + by),
            }
        }
    }

    /// Changes a motion of a phrase. The block is where the page believes it to be until the
    /// service has told it.
    pub fn change(&mut self, place: usize, motion: usize, used: Used, block: Option<Block>) {
        let Some(phrase) = self.phrases.get_mut(place) else {
            return;
        };
        if let Some(now) = phrase.motion.get_mut(motion) {
            *now = used;
        }
        if let Some(now) = phrase.shape.blocks.get_mut(motion) {
            *now = block;
        }
        if let Some(now) = phrase.shape.dark.get_mut(motion) {
            *now = false;
        }
    }

    /// Another motion at the same place. It begins when the one before did, and has nothing else
    /// of it.
    pub fn replace(&mut self, place: usize, motion: usize, name: &str) {
        let used = |phrase: &Phrase| phrase.motion.get(motion).cloned();
        let Some(before) = self.phrases.get(place).and_then(used) else {
            return;
        };
        if before.name != name {
            let used = Used {
                was: before.was,
                delay: before.delay,
                ..fresh(name)
            };
            self.change(place, motion, used, None);
        }
    }

    /// Adds a motion at the end and returns its place.
    pub fn add(&mut self, place: usize, name: &str) -> Option<usize> {
        let phrase = self.phrases.get_mut(place)?;
        phrase.motion.push(fresh(name));
        phrase.shape.blocks.resize(phrase.motion.len(), None);
        Some(phrase.motion.len() - 1)
    }

    pub fn remove(&mut self, place: usize, motion: usize) {
        let Some(phrase) = self.phrases.get_mut(place) else {
            return;
        };
        if motion < phrase.motion.len() {
            phrase.motion.remove(motion);
        }
        if motion < phrase.shape.blocks.len() {
            phrase.shape.blocks.remove(motion);
        }
        if motion < phrase.shape.dark.len() {
            phrase.shape.dark.remove(motion);
        }
    }

    /// The service has looked at a phrase. An answer about something that is not on the page any
    /// more does not count.
    pub fn looked(&mut self, question: &Question, shape: Shape) {
        let place = self.place(question);
        let now = place.and_then(|place| self.question(place, None));
        // What is behind a phrase does not change it.
        let same = |now: Question| (now.track, now.number, &now.draft) == of(question);
        if !now.is_some_and(same) {
            return;
        }
        if let Some(phrase) = place.and_then(|place| self.phrases.get_mut(place)) {
            phrase.shape = shape;
        }
    }

    pub fn backgrounds(&self) -> &[Background] {
        &self.backgrounds
    }

    pub fn background(&self, number: u16) -> Option<&Background> {
        self.backgrounds.iter().find(|one| one.number == number)
    }

    /// The colours of the drawings behind the song.
    pub fn colours(&self) -> Colours {
        let Look {
            glow,
            accent,
            colour,
            ..
        } = self.look();
        Colours {
            light: glow,
            second: accent,
            letters: colour,
        }
    }

    /// The question for the film of a background without a text.
    pub fn alone(&self, number: u16) -> Option<Alone> {
        Some(Alone {
            loops: self.background(number)?.loops.clone(),
            bpm: self.song().bpm,
            colours: self.colours(),
            whole: false,
        })
    }

    fn loops(&mut self, number: u16) -> Option<&mut Vec<Lit>> {
        let one = self.backgrounds.iter_mut().find(|one| one.number == number);
        one.map(|one| &mut one.loops)
    }

    /// Something else at a place of a background, as strong as the one before; without a place it
    /// comes over the others. A new one fills only what is dark, and the first one is whole.
    pub fn hang(&mut self, number: u16, place: Option<usize>, what: What) {
        let Some(loops) = self.loops(number) else {
            return;
        };
        match place {
            Some(place) => {
                if let Some(lit) = loops.get_mut(place) {
                    // A drawing answers the drums by itself.
                    if let What::Live(_) = what {
                        lit.pulse = 0.0;
                    }
                    lit.what = what;
                }
            }
            None if loops.len() < LOOPS => {
                let is_first = loops.is_empty();
                loops.push(Lit {
                    what,
                    over: if is_first { Over::Add } else { Over::Screen },
                    strength: if is_first { 1.0 } else { 0.5 },
                    pulse: 0.0,
                });
            }
            None => {}
        }
    }

    /// How strong a light is, from 0 to 1.
    pub fn dim(&mut self, number: u16, place: usize, strength: f32) {
        if let Some(lit) = self.loops(number).and_then(|loops| loops.get_mut(place)) {
            lit.strength = strength;
        }
    }

    /// How much larger a loop is at a hit of the bass drum. A drawing answers the drums by itself.
    pub fn jolt(&mut self, number: u16, place: usize, pulse: f32) {
        if let Some(lit) = self.loops(number).and_then(|loops| loops.get_mut(place))
            && matches!(lit.what, What::File(_))
        {
            lit.pulse = pulse;
        }
    }

    /// The colour scene of the lights in the hall that begins with a background; without one they
    /// stay as they are.
    pub fn colour_the_hall(&mut self, number: u16, scene: Option<String>) {
        let one = self.backgrounds.iter_mut().find(|one| one.number == number);
        if let Some(one) = one {
            one.lights = scene;
        }
    }

    /// The scene of the song, for a background that is new in it: one song has one design.
    fn lights(&self) -> Option<String> {
        self.backgrounds.first()?.lights.clone()
    }

    /// Takes a light away; a background without one goes as a whole.
    pub fn take_down(&mut self, number: u16, place: usize) {
        if let Some(loops) = self.loops(number)
            && place < loops.len()
        {
            loops.remove(place);
        }
        self.backgrounds.retain(|one| !one.loops.is_empty());
        self.tidy();
    }

    /// The first number that no background has.
    pub fn free(&self) -> u16 {
        let is_free = |number: &u16| self.background(*number).is_none();
        (1..).find(is_free).unwrap_or(u16::MAX)
    }

    /// Makes a background of these lights, whether it was there or not; without any it goes.
    pub fn light(&mut self, number: u16, loops: Vec<Lit>) {
        let lights = match self.background(number) {
            Some(background) => background.lights.clone(),
            None => self.lights(),
        };
        self.backgrounds.retain(|one| one.number != number);
        if !loops.is_empty() {
            self.backgrounds.push(Background {
                number,
                loops,
                lights,
            });
            self.backgrounds.sort_by_key(|one| one.number);
        }
        self.tidy();
    }

    /// The backgrounds of the whole song and when they begin, and how its texts move where.
    pub fn dynamics(&self) -> Dynamics {
        Dynamics {
            backgrounds: self.backgrounds.clone(),
            steps: self.course.background.clone(),
            parts: self.parts.clone(),
        }
    }

    /// Lets the backgrounds of the whole song go like this. Without steps the notes lead them.
    pub fn go(&mut self, dynamics: Dynamics) {
        self.backgrounds = dynamics.backgrounds;
        self.course.background = dynamics.steps;
        self.parts = dynamics.parts;
        self.tidy();
    }

    /// The passages in which the texts move otherwise than they say themselves.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The texts of a passage move again as they say themselves.
    pub fn drop_part(&mut self, place: usize) {
        if place < self.parts.len() {
            self.parts.remove(place);
        }
    }

    pub fn restore_parts(&mut self) {
        self.parts.clone_from(&self.base.parts);
    }

    /// A new background of one light, with the first number that is free. Returns the number.
    pub fn begin(&mut self, what: What) -> u16 {
        let number = self.free();
        let lights = self.lights();
        self.backgrounds.push(Background {
            number,
            loops: Vec::new(),
            lights,
        });
        self.backgrounds.sort_by_key(|one| one.number);
        self.hang(number, None, what);
        number
    }

    pub fn drop_background(&mut self, number: u16) {
        self.backgrounds.retain(|one| one.number != number);
        self.tidy();
    }

    /// Puts all backgrounds back as they were, and where they begin.
    pub fn restore_backgrounds(&mut self) {
        self.backgrounds.clone_from(&self.base.backgrounds);
        self.course
            .background
            .clone_from(&self.base.course.background);
    }

    /// The look of the song on the wall: what the event holds in all songs is the one of the event.
    pub fn look(&self) -> Look {
        let mut look = self.look.look.clone();
        for held in &self.base.event.everywhere {
            look.take(&self.base.event.look, *held);
        }
        look
    }

    /// The look with what the song says itself, whatever the event holds.
    pub fn own_look(&self) -> &OwnLook {
        &self.look
    }

    /// Puts on another look as it is.
    pub fn wear(&mut self, look: OwnLook) {
        self.look = look;
    }

    /// Gives the song another look. What is different in it is its own from now on.
    pub fn dress(&mut self, look: Look) {
        for changed in self.look().differs(&look) {
            self.look.own.insert(changed);
            self.look.look.take(&look, changed);
        }
    }

    /// The song has no say in a property: it is that of the event.
    pub fn is_of_event(&self, property: Property) -> bool {
        !self.look.own.contains(&property)
    }

    /// Gives a property back to the event, or keeps it as it is for this song.
    pub fn leave_to_event(&mut self, property: Property, leave: bool) {
        if leave {
            self.look.own.remove(&property);
            self.look.look.take(&self.base.event.look, property);
        } else {
            self.look.own.insert(property);
        }
    }

    /// The event leaves something of the look to its songs.
    pub fn has_a_say(&self) -> bool {
        Property::ALL.into_iter().any(|one| !self.is_held(one))
    }

    /// The event does not let the song have a say in it.
    pub fn is_held(&self, property: Property) -> bool {
        self.base.event.everywhere.contains(&property)
    }

    /// Where a change of a property is seen.
    pub fn reach(&self, property: Property) -> String {
        if self.is_held(property) {
            return "Štýl akcie to drží rovnaké vo všetkých skladbách.".into();
        }
        let own = self
            .phrases
            .iter()
            .filter(|phrase| phrase.own.contains(&property));
        // The same number can be on both tracks.
        let own: BTreeSet<u16> = own.map(|phrase| phrase.number).collect();
        let own: Vec<String> = own.iter().map(u16::to_string).collect();
        match own.as_slice() {
            [] => "Platí v celej skladbe.".into(),
            [one] => format!("Platí v celej skladbe, len fráza {one} má vlastné."),
            all => format!(
                "Platí v celej skladbe, len frázy {} majú vlastné.",
                all.join(", ")
            ),
        }
    }

    /// Puts the look of the song back as it was.
    pub fn restore_look(&mut self) {
        self.look.clone_from(&self.base.look);
    }

    fn place(&self, question: &Question) -> Option<usize> {
        let this =
            |phrase: &Phrase| (phrase.track, phrase.number) == (question.track, question.number);
        self.phrases.iter().position(this)
    }
}

fn of(question: &Question) -> (Track, u16, &Draft) {
    (question.track, question.number, &question.draft)
}

fn has_text(phrase: &Phrase) -> bool {
    !phrase.text.trim().is_empty()
}

fn words_of(phrase: &Phrase) -> usize {
    phrase.text.split_whitespace().count()
}

/// It is known when each word of the phrase is sung.
pub fn is_timed(phrase: &Phrase) -> bool {
    phrase.sung.len() == words_of(phrase)
}

/// A motion as it is without any change.
fn fresh(name: &str) -> Used {
    Used {
        was: None,
        name: name.into(),
        strength: 1.0,
        speed: 1.0,
        delay: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::Style;

    fn block(to: f64) -> Option<Block> {
        Some(Block {
            from: 0.0,
            to,
            kind: Kind::Comes,
            shifts: true,
        })
    }

    fn used(was: Option<usize>, name: &str) -> Used {
        Used { was, ..fresh(name) }
    }

    fn song() -> Song {
        let phrase = |track, number, names: &[&str]| {
            let motion = names.iter().enumerate();
            let motion: Vec<Used> = motion.map(|(i, name)| used(Some(i), name)).collect();
            Phrase {
                track,
                number,
                text: "Radujme sa!".into(),
                beats: None,
                sung: Vec::new(),
                usual: true,
                shape: Shape {
                    length: 4.0,
                    blocks: vec![block(2.0); motion.len()],
                    ..Shape::default()
                },
                motion,
                own: BTreeSet::new(),
            }
        };
        Song {
            number: 900,
            version: "a1".into(),
            phrases: vec![
                phrase(Track::Main, 1, &["land", "neon", "leave"]),
                phrase(Track::Main, 3, &["rise"]),
                phrase(Track::Second, 1, &[]),
            ],
            ..Song::default()
        }
    }

    fn only(work: &Work) -> Change {
        let changes = work.changes();
        assert_eq!(changes.len(), 1, "{changes:?}");
        changes.into_iter().next().unwrap()
    }

    fn names(work: &Work, place: usize) -> Vec<(Option<usize>, &str)> {
        let motion = work.phrases()[place].motion.iter();
        motion.map(|used| (used.was, &*used.name)).collect()
    }

    #[test]
    fn a_song_that_was_opened_has_nothing_to_save() {
        let work = Work::new(song());
        assert!(!work.unsaved() && !work.is_before());
        assert_eq!(work.song(), &song());
        let nothing = Draft {
            version: "a1".into(),
            before: false,
            changes: vec![],
            backgrounds: None,
            parts: None,
            course: None,
            look: None,
            seen: None,
        };
        assert_eq!(work.draft(), nothing);
        // The version before has to be saved, though nothing is changed in it.
        let work = Work::before(song());
        assert!(work.unsaved() && work.is_before() && work.draft().before);
        assert_eq!(work.phrases(), song().phrases);
    }

    /// Where a passage has motions of its own, a phrase looks otherwise.
    #[test]
    fn a_film_of_a_phrase_has_the_motions_of_the_passages_as_they_are_now() {
        let mut work = Work::new(song());
        assert_eq!(work.question(0, None).unwrap().draft.parts, None);
        let part = Part {
            from: 0.0,
            to: 8.0,
            motion: Vec::new(),
        };
        let dynamics = Dynamics {
            parts: vec![part.clone()],
            ..work.dynamics()
        };
        work.go(dynamics);
        let question = work.question(0, None).unwrap();
        assert_eq!(question.draft.parts, Some(vec![part]));
    }

    #[test]
    fn only_what_is_different_is_sent() {
        let mut work = Work::new(song());
        work.write(1, "Veseľme sa!".into());
        let text = Change {
            number: 3,
            text: Some("Veseľme sa!".into()),
            ..Change::default()
        };
        assert_eq!(only(&work), text);
        assert!(work.unsaved());
        work.write(1, "Radujme sa!".into());
        assert!(!work.unsaved(), "it is as it was");

        work.stretch(2, 6.5);
        let beats = Change {
            track: Track::Second,
            number: 1,
            beats: Some(6.5),
            ..Change::default()
        };
        assert_eq!(only(&work), beats);
        assert_eq!(work.phrases()[2].shape.length, 6.5);
        // Nobody asks for a phrase that is not there.
        let before = work.clone();
        work.write(3, "x".into());
        work.stretch(3, 1.0);
        work.change(3, 0, fresh("x"), None);
        work.change(1, 1, fresh("x"), block(1.0));
        work.replace(3, 0, "x");
        work.replace(1, 1, "x");
        work.remove(3, 0);
        work.remove(1, 1);
        assert_eq!(work.add(3, "x"), None);
        assert_eq!(work, before);
    }

    #[test]
    fn what_counts_from_the_end_moves_with_it() {
        let mut song = song();
        let of = |from, to, kind| {
            let shifts = true;
            Some(Block {
                from,
                to,
                kind,
                shifts,
            })
        };
        let comes = of(0.0, 2.0, Kind::Comes);
        song.phrases[0].shape.blocks = vec![comes, None, of(1.0, 4.0, Kind::Lasts)];
        song.phrases[0].shape.own = of(3.0, 4.0, Kind::Leaves);
        let mut work = Work::new(song);
        work.stretch(0, 6.0);
        let shape = Shape {
            length: 6.0,
            blocks: vec![comes, None, of(1.0, 6.0, Kind::Lasts)],
            own: of(5.0, 6.0, Kind::Leaves),
            ..Shape::default()
        };
        assert_eq!(work.phrases()[0].shape, shape);
    }

    #[test]
    fn the_motions_of_a_phrase_are_changed_one_by_one() {
        let mut work = Work::new(song());
        let slow = Used {
            speed: 0.5,
            ..used(Some(0), "land")
        };
        work.change(0, 0, slow.clone(), block(4.0));
        let motion = vec![slow, used(Some(1), "neon"), used(Some(2), "leave")];
        assert_eq!(only(&work).motion, Some(motion));
        let blocks = |work: &Work| work.phrases()[0].shape.blocks.clone();
        assert_eq!(blocks(&work), [block(4.0), block(2.0), block(2.0)]);

        work.remove(0, 1);
        assert_eq!(names(&work, 0), [(Some(0), "land"), (Some(2), "leave")]);
        assert_eq!(blocks(&work), [block(4.0), block(2.0)]);
        assert_eq!(work.add(0, "pulse"), Some(2));
        let expected = [(Some(0), "land"), (Some(2), "leave"), (None, "pulse")];
        assert_eq!(names(&work, 0), expected);
        assert_eq!(blocks(&work), [block(4.0), block(2.0), None]);
        // Which light is silent goes with its motion, and is not known of a new one.
        let dark = |work: &Work| work.phrases()[0].shape.dark.clone();
        let mut silent = work.clone();
        silent.phrases[0].shape.dark = vec![false, true, true];
        silent.remove(0, 0);
        assert_eq!(dark(&silent), [true, true]);
        silent.replace(0, 0, "land");
        assert_eq!(dark(&silent), [false, true]);
        assert_eq!(work.add(2, "rise"), Some(0));
        let new = Used {
            was: None,
            name: "rise".into(),
            strength: 1.0,
            speed: 1.0,
            delay: 0.0,
        };
        assert_eq!(work.phrases()[2].motion, [new]);
    }

    #[test]
    fn another_motion_begins_when_the_one_before_did() {
        let mut work = Work::new(song());
        let own = Used {
            strength: 0.5,
            speed: 2.0,
            delay: 1.5,
            ..used(Some(1), "neon")
        };
        work.change(0, 1, own.clone(), block(3.0));
        work.replace(0, 1, "neon");
        assert_eq!(work.phrases()[0].motion[1], own, "it is that one already");
        work.replace(0, 1, "pulse");
        let other = Used {
            delay: 1.5,
            ..used(Some(1), "pulse")
        };
        assert_eq!(work.phrases()[0].motion[1], other);
        assert_eq!(work.phrases()[0].shape.blocks[1], None);
        assert_eq!(names(&work, 0).len(), 3);
    }

    #[test]
    fn one_phrase_is_put_back_and_the_others_keep_their_changes() {
        let mut work = Work::new(song());
        for place in 0..3 {
            work.stretch(place, 6.0);
        }
        work.restore(Track::Second, 1);
        let lengths = |work: &Work| {
            let phrases = work.phrases().iter();
            phrases.map(|phrase| phrase.beats).collect::<Vec<_>>()
        };
        assert_eq!(lengths(&work), [Some(6.0), Some(6.0), None]);
        // Its motions go back first: they are what mostly cannot be changed.
        work.remove(1, 0);
        work.restore(Track::Main, 3);
        assert_eq!(names(&work, 1), [(Some(0), "rise")]);
        assert_eq!(work.phrases()[1].shape.blocks, [block(2.0)]);
        assert_eq!(lengths(&work), [Some(6.0), Some(6.0), None]);
        work.restore(Track::Main, 3);
        assert_eq!(lengths(&work), [Some(6.0), None, None]);
        assert_eq!(work.phrases()[1..], song().phrases[1..]);
    }

    #[test]
    fn motions_are_offered_by_their_feeling_and_for_the_same_time() {
        let motion = |name: &str, feel, kind| Motion {
            name: name.into(),
            label: name.to_uppercase(),
            about: String::new(),
            feel,
            kind,
            sung: false,
        };
        let (comes, lasts) = (Some(Kind::Comes), Some(Kind::Lasts));
        let work = Work::new(Song {
            motions: vec![
                motion("crack", Some(Feel::Hard), lasts),
                motion("float", Some(Feel::Calm), lasts),
                motion("mine", None, comes),
                motion("nothing", None, None),
                motion("rise", Some(Feel::Calm), comes),
                motion("slam", Some(Feel::Strong), comes),
            ],
            ..Song::default()
        });
        let names = |instead| {
            let choice = work.choice(instead).into_iter();
            let names = |motions: Vec<Motion>| {
                let names = motions.into_iter().map(|motion| motion.name);
                names.collect::<Vec<_>>().join(" ")
            };
            choice
                .map(|(feel, motions)| (feel, names(motions)))
                .collect::<Vec<_>>()
        };
        let group = |feel, names: &str| (feel, names.to_string());
        let (calm, strong, hard) = (Some(Feel::Calm), Some(Feel::Strong), Some(Feel::Hard));
        let all = [
            group(calm, "rise float"),
            group(strong, "slam"),
            group(hard, "crack"),
            group(None, "nothing mine"),
        ];
        assert_eq!(names(None), all);
        assert_eq!(names(Some("nothing")), all, "nobody knows what it does");
        let instead = [group(calm, "rise"), group(None, "mine")];
        assert_eq!(names(Some("slam")), instead);
        assert_eq!(names(Some("crack")), [group(calm, "float")]);
        assert_eq!([work.label("slam"), work.label("x")], ["SLAM", "x"]);
    }

    #[test]
    fn a_question_is_about_one_phrase() {
        let mut work = Work::new(song());
        let question = |work: &Work, place| work.question(place, None).unwrap();
        let first = question(&work, 0);
        assert_eq!((first.track, first.number), (Track::Main, 1));
        assert_eq!(first.draft, work.draft());
        work.stretch(2, 6.0);
        assert_eq!(question(&work, 0), first, "it is still the same film");
        let last = question(&work, 2);
        assert_eq!((last.track, last.number), (Track::Second, 1));
        assert_eq!(last.draft.changes, work.changes());
        assert_eq!(work.question(3, None), None);
    }

    #[test]
    fn only_the_answer_to_what_is_on_the_page_counts() {
        let mut work = Work::new(song());
        let shape = |length| Shape {
            length,
            ..Shape::default()
        };
        let old = work.question(2, None).unwrap();
        work.stretch(2, 6.0);
        work.looked(&old, shape(5.0));
        assert_eq!(work.phrases()[2].shape.length, 6.0);
        let new = work.question(2, None).unwrap();
        work.looked(&new, shape(7.0));
        assert_eq!(work.phrases()[2].shape, shape(7.0));
        assert_eq!(work.phrases()[0], song().phrases[0]);
        let nobody = Question { number: 9, ..new };
        let before = work.clone();
        work.looked(&nobody, shape(1.0));
        assert_eq!(work, before);
    }

    fn file(name: &str) -> What {
        What::File(name.into())
    }

    fn lit(name: &str, over: Over, strength: f32) -> Lit {
        Lit {
            what: file(name),
            over,
            strength,
            pulse: 0.0,
        }
    }

    /// The song with two backgrounds, the later one first in the file.
    fn behind() -> Song {
        let one = |number, file| Background {
            number,
            loops: vec![lit(file, Over::Add, 1.0)],
            lights: None,
        };
        Song {
            backgrounds: vec![one(3, "Neon.mov"), one(1, "Snow.mov")],
            ..song()
        }
    }

    #[test]
    fn a_new_background_has_the_scene_of_the_song_until_somebody_chooses_another() {
        let mut work = Work::new(behind());
        let scene = |work: &Work, number| work.background(number).unwrap().lights.clone();
        let gold = Some("gold".to_string());
        work.colour_the_hall(1, gold.clone());
        assert!(work.unsaved());
        assert_eq!(scene(&work, 3), None, "the others stay");
        assert_eq!(work.begin(file("Sea.mov")), 2);
        assert_eq!(scene(&work, 2), gold);
        // Other lights in a background are no other scene.
        work.light(3, vec![lit("Fire.mov", Over::Add, 1.0)]);
        work.light(4, vec![lit("Fire.mov", Over::Add, 1.0)]);
        assert_eq!((scene(&work, 3), scene(&work, 4)), (None, gold));
        work.colour_the_hall(1, None);
        assert_eq!(scene(&work, 1), None);
        work.colour_the_hall(9, Some("gold".into()));
        assert!(work.background(9).is_none());
    }

    #[test]
    fn a_background_is_put_together_from_loops() {
        let mut work = Work::new(behind());
        assert!(!work.unsaved(), "another order is no change");
        assert_eq!(work.draft().backgrounds, None);
        work.hang(3, None, file("Dots.mov"));
        work.dim(3, 1, 0.25);
        work.hang(3, Some(0), file("Fire.mov"));
        let fire = vec![
            lit("Fire.mov", Over::Add, 1.0),
            lit("Dots.mov", Over::Screen, 0.25),
        ];
        assert_eq!(work.background(3).unwrap().loops, fire);
        assert!(work.unsaved());
        assert_eq!(work.draft().backgrounds.unwrap(), work.backgrounds());
        assert!(work.draft().changes.is_empty());

        // The first number that is free.
        assert_eq!(work.begin(file("Sea.mov")), 2);
        assert_eq!(work.begin(What::Live("rays".into())), 4);
        let numbers = |work: &Work| {
            let all = work.backgrounds().iter();
            all.map(|one| one.number).collect::<Vec<_>>()
        };
        assert_eq!(numbers(&work), [1, 2, 3, 4]);
        let rays = &work.background(4).unwrap().loops;
        assert_eq!(rays[0].what, What::Live("rays".into()));
        let sea = &work.background(2).unwrap().loops;
        assert_eq!(*sea, [lit("Sea.mov", Over::Add, 1.0)]);
        for _ in 0..LOOPS {
            work.hang(2, None, file("Dots.mov"));
        }
        assert_eq!(work.background(2).unwrap().loops.len(), LOOPS);

        // Without its last loop it goes, and so it does when somebody takes it away.
        work.take_down(4, 0);
        work.drop_background(2);
        work.take_down(3, 0);
        assert_eq!(numbers(&work), [1, 3]);
        assert_eq!(work.background(3).unwrap().loops, fire[1..]);
        // Nobody changes what is not there.
        let before = work.clone();
        work.hang(9, None, file("x"));
        work.hang(1, Some(5), file("x"));
        work.dim(1, 5, 0.0);
        work.take_down(1, 5);
        let behind_the_last = work.background(1).unwrap().loops.len();
        work.take_down(1, behind_the_last);
        work.drop_background(9);
        assert_eq!(work, before);
        work.write(0, "Nám".into());
        work.restore_backgrounds();
        assert_eq!(work.draft().backgrounds, None);
        assert!(work.unsaved(), "the text is still another one");
    }

    #[test]
    fn a_drawing_in_the_place_of_a_loop_does_not_jump() {
        let mut song = behind();
        song.backgrounds[0].loops[0].pulse = 0.1;
        let mut work = Work::new(song);
        let jump = |work: &Work| work.background(3).unwrap().loops[0].pulse;
        work.hang(3, Some(0), file("Fire.mov"));
        assert_eq!(jump(&work), 0.1, "another loop goes on like the one before");
        // It answers the drums by itself, and the service refuses a jump of it.
        work.hang(3, Some(0), What::Live("rays".into()));
        assert_eq!(jump(&work), 0.0);
        work.jolt(3, 0, 0.2);
        assert_eq!(jump(&work), 0.0);
        work.hang(3, Some(0), file("Fire.mov"));
        work.jolt(3, 0, 0.2);
        assert_eq!(jump(&work), 0.2);
        assert_eq!(work.draft().backgrounds.unwrap()[1].loops[0].pulse, 0.2);
    }

    #[test]
    fn motions_of_both_tracks_change_and_come_back() {
        let mut work = Work::new(song());
        let before = work.motions();
        let other = |track| Change {
            track,
            number: 1,
            motion: Some(vec![fresh("pop")]),
            ..Change::default()
        };
        work.moves([other(Track::Main), other(Track::Second)].iter());
        let names = |work: &Work| {
            let names =
                |phrase: &Phrase| phrase.motion.iter().map(|one| one.name.clone()).collect();
            work.phrases()
                .iter()
                .map(names)
                .collect::<Vec<Vec<String>>>()
        };
        assert_eq!(names(&work), [vec!["pop"], vec!["rise"], vec!["pop"]]);
        work.moves(before.iter());
        let as_before = names(&Work::new(song()));
        assert_eq!(names(&work), as_before);
        assert_eq!(as_before[2], [""; 0]);
    }

    #[test]
    fn a_background_can_be_seen_alone() {
        let mut work = Work::new(behind());
        work.dim(3, 0, 0.5);
        let expected = Alone {
            loops: vec![lit("Neon.mov", Over::Add, 0.5)],
            bpm: work.song().bpm,
            colours: work.colours(),
            whole: false,
        };
        assert_eq!(work.alone(3), Some(expected));
        assert_eq!(work.alone(9), None);
    }

    #[test]
    fn a_phrase_can_be_seen_over_a_background() {
        let mut work = Work::new(behind());
        let black = work.question(0, None).unwrap();
        assert_eq!(black.behind, []);
        assert_eq!(work.question(0, Some(9)).unwrap(), black);
        work.dim(3, 0, 0.5);
        assert_eq!(work.question(0, None).unwrap(), black, "it is not seen");
        let over = work.question(0, Some(3)).unwrap();
        assert_eq!(over.behind, [lit("Neon.mov", Over::Add, 0.5)]);
        assert_eq!(over.draft, black.draft);
        // What was looked at counts, whatever is behind it now.
        let shape = Shape {
            length: 9.0,
            ..Shape::default()
        };
        work.looked(&over, shape.clone());
        assert_eq!(work.phrases()[0].shape, shape);
    }

    #[test]
    fn a_phrase_without_a_text_cannot_be_saved() {
        let mut work = Work::new(song());
        assert_eq!(work.mistake(), None);
        work.write(1, " \n".into());
        assert_eq!(work.mistake().unwrap(), "Fráza 3 nemá text.");
        assert_eq!(work.question(1, None), None);
        assert!(work.question(0, None).is_some());
    }

    /// The font is the song's own, the rest is that of the event, which holds the shadow.
    fn dressed() -> Song {
        let event = Look {
            font: "Anton".into(),
            weight: 400.0,
            colour: "#ffffff".into(),
            ..Look::default()
        };
        let mut song = song();
        song.phrases[0].own = [Property::Colour].into();
        Song {
            look: OwnLook {
                look: Look {
                    font: "Big Shoulders".into(),
                    ..event.clone()
                },
                own: [Property::Font].into(),
            },
            event: Style {
                look: event,
                everywhere: [Property::Shadow].into(),
                ..Style::default()
            },
            ..song
        }
    }

    #[test]
    fn what_is_changed_in_the_look_is_the_song_s_own() {
        let mut work = Work::new(dressed());
        assert!(!work.unsaved() && work.draft().look.is_none());
        assert!(work.is_of_event(Property::Colour) && !work.is_of_event(Property::Font));
        let blue = Look {
            colour: "#0000ff".into(),
            ..work.look()
        };
        work.dress(blue.clone());
        assert!(work.unsaved() && !work.is_of_event(Property::Colour));
        let look = OwnLook {
            look: blue,
            own: [Property::Font, Property::Colour].into(),
        };
        assert_eq!(work.draft().look, Some(look.clone()));
        assert_eq!(work.draft().seen, Some(dressed().look.look));
        // It is seen in the film of every phrase.
        assert_eq!(work.question(1, None).unwrap().draft.look, Some(look));
        work.restore_look();
        assert!(!work.unsaved());
    }

    #[test]
    fn what_the_event_holds_is_seen_in_a_song_with_a_colour_of_its_own() {
        let mut song = dressed();
        song.look.look.glow = "#00ff00".into();
        song.look.own.insert(Property::Glow);
        assert_eq!(Work::new(song.clone()).colours().light, "#00ff00");
        song.event.look.glow = "#ff0000".into();
        song.event.everywhere.insert(Property::Glow);
        let mut work = Work::new(song);
        assert_eq!(work.colours().light, "#ff0000", "as on the wall");
        assert_eq!(work.look().glow, "#ff0000");
        // Its own colour is not lost with the next change of something else.
        work.dress(Look {
            size: 0.5,
            ..work.look()
        });
        let look = work.draft().look.unwrap();
        assert_eq!((&*look.look.glow, look.look.size), ("#00ff00", 0.5));
        let own = [Property::Font, Property::Glow, Property::Size];
        assert_eq!(look.own, own.into());
    }

    #[test]
    fn a_song_leaves_a_property_to_the_event_and_takes_it_back() {
        let mut work = Work::new(dressed());
        work.leave_to_event(Property::Font, true);
        assert!(work.unsaved() && work.is_of_event(Property::Font));
        let look = work.look();
        assert_eq!((&*look.font, look.weight), ("Anton", 400.0));
        // The same look as that of the event, but it stays when the event changes.
        work.leave_to_event(Property::Font, false);
        assert!(!work.is_of_event(Property::Font));
        assert_eq!(work.look().font, "Anton");
    }

    #[test]
    fn a_person_reads_where_a_change_of_the_look_is_seen() {
        let mut song = dressed();
        let reach = |song: &Song, property| Work::new(song.clone()).reach(property);
        assert_eq!(reach(&song, Property::Font), "Platí v celej skladbe.");
        let number = song.phrases[0].number;
        let one = format!("Platí v celej skladbe, len fráza {number} má vlastné.");
        assert_eq!(reach(&song, Property::Colour), one);
        song.phrases.push(Phrase {
            number: 40,
            own: [Property::Colour].into(),
            ..Phrase::default()
        });
        let two = format!("Platí v celej skladbe, len frázy {number}, 40 majú vlastné.");
        assert_eq!(reach(&song, Property::Colour), two);
        assert!(reach(&song, Property::Shadow).starts_with("Štýl akcie to drží"));
        assert!(Work::new(song.clone()).is_held(Property::Shadow));
        assert!(Work::new(song.clone()).has_a_say(), "in all the others");
        song.event.everywhere = Property::ALL.into_iter().collect();
        assert!(!Work::new(song).has_a_say());
    }
}
