//! What Ableton's notes, Presenter's slides and the taps of the operator mean, and what is on
//! because of them. There is no clock here: what is on at a moment follows from what arrived up
//! to that moment, so a recorded run gives the same pictures again.
//!
//! The rules, with their reasons, are in the designs on zbynekdrlik/wall-songs#4 (notes) and
//! zbynekdrlik/wall-songs#6 (slides).

mod course;

use crate::behind::Behind;
use crate::input::{Arrived, Input, Tap};
use crate::library::Index;
use crate::lights::beat::{Band, Beat, to_one};
use crate::tempo::{Taps, Tempo};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use ws_api::Source;
use ws_midi::{Heard, Note};
use ws_model::moves::LEAVE_SECONDS;
use ws_model::{Playing, SecondPlace, Song, Stage, Track};
use ws_rig::ableset::Place;
use ws_rig::presenter::Slide;

/// While Ableton plays a song by its notes, a slide of another song waits until no note has come
/// for this long. The phrases of a song mostly follow each other faster, so a stray click in
/// Presenter changes nothing on the stage; and who goes on by hand after the song waits no longer
/// than this.
const SILENCE: Duration = Duration::from_secs(20);

/// Where AbleSet is after a jump is known so long after the note of the phrase that started with it.
const LATE: Duration = Duration::from_millis(600);

/// The background gets calm so long after AbleSet has stopped. The band stops for a moment to go on
/// somewhere else in the song, and nobody has to see that.
const STANDS: Duration = Duration::from_secs(2);

/// What a note asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// A song, by the number of its deck in Arena.
    Deck(u16),
    /// A phrase of the song that is on, by the number it has in the song file.
    Phrase(Track, u16),
    /// A background of that song, by its number there.
    Background(u16),
}

/// On both channels of the phrases: Arena brings that track to the front. Ableton sends it with
/// every phrase, and a phrase that starts sends the other track away by itself, so there is
/// nothing left to do.
const TO_THE_FRONT: u8 = 99;

impl Cue {
    /// The map of Arena's MIDI preset. `None` for a released key, which leaves everything as it
    /// is, and for notes that are not for the texts.
    pub fn of(note: &Note) -> Option<Cue> {
        let number = u16::from(note.number);
        match note.channel {
            _ if note.velocity == 0 => None,
            12 => Some(Cue::Deck(number + 2)),
            10 => Some(Cue::Deck(number + 102)),
            14 | 9 if note.number == TO_THE_FRONT => None,
            14 => Some(Cue::Phrase(Track::Main, number + 1)),
            9 => Some(Cue::Phrase(Track::Second, number + 1)),
            13 => Some(Cue::Background(number + 1)),
            _ => None,
        }
    }

    /// The note that asks for this; `None` when there is none.
    pub fn note(self) -> Option<Note> {
        let (channel, number) = match self {
            Cue::Deck(deck @ 2..=129) => (12, deck - 2),
            Cue::Deck(deck @ 130..=229) => (10, deck - 102),
            Cue::Phrase(Track::Main, phrase @ 1..=128) => (14, phrase - 1),
            Cue::Phrase(Track::Second, phrase @ 1..=128) => (9, phrase - 1),
            Cue::Background(number @ 1..=128) => (13, number - 1),
            _ => return None,
        };
        let note = Note {
            channel,
            number: number as u8,
            velocity: 100,
        };
        (Cue::of(&note) == Some(self)).then_some(note)
    }
}

/// As it is written in a file with notes.
impl std::fmt::Display for Cue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cue::Deck(deck) => write!(f, "deck {deck}"),
            Cue::Phrase(track, number) => write!(f, "{} {number}", track.name()),
            Cue::Background(number) => write!(f, "background {number}"),
        }
    }
}

/// What became of a cue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Another song, or the phrase starts.
    Taken,
    /// The song is on already: nothing changes.
    SameSong,
    /// The background is on already, and goes on as it is.
    SameBackground,
    /// A phrase or a background, but nobody said of which song.
    NoSong,
    /// The song has no such background: what is on stays.
    NoBackground,
    /// The course of the song says when it begins, and not the note.
    InCourse,
}

/// What has to be there to be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Want {
    /// Nobody named a song yet: the one that plays by itself, when there is one.
    Alone,
    /// Phrases are asked for, but nobody said of which song.
    Unknown,
    /// Ableton named a deck without a song, and Presenter has nothing on.
    Deck(u16),
    /// The tuned phrases of a song file, started by notes.
    Phrases(u16),
    /// The text of Presenter: of the presentation with this id, or of the song with this number
    /// as long as Presenter has something else on.
    Text {
        id: Option<String>,
        number: Option<u16>,
    },
}

/// Something that arrived and what became of it.
#[derive(Debug, Clone, PartialEq)]
pub enum Due {
    Cue(Heard, Cue, Effect),
    Slide(Instant, Slide),
    Tap(Instant, Tap),
    /// It stands in the course of the song at the place where AbleSet was then.
    Step(Instant, Cue),
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Begun {
    track: Track,
    number: u16,
    at: Instant,
    /// When the operator turned the text off. At once with `at`: nobody has seen it.
    until: Option<Instant>,
    /// Where AbleSet was at `at`.
    place: Option<Place>,
    /// That place stands in the course of the song, so AbleSet cannot tell it better.
    by_course: bool,
}

/// A slide that is or was on.
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    slide: Slide,
    at: Instant,
    /// When the next one came or the operator turned the text off.
    until: Option<Instant>,
    /// Where AbleSet was at `at`.
    place: Option<Place>,
}

/// When something of a song began, for whoever goes through a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Began<'a> {
    pub what: What<'a>,
    pub at: Instant,
    /// Where AbleSet was then. It can still be corrected for a moment.
    pub place: Option<Place>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What<'a> {
    /// A phrase by its number, whether the song has it or not.
    Phrase(Track, u16),
    /// A slide of Presenter.
    Slide(&'a Slide),
}

/// Who named the song that is on, and how.
#[derive(Debug, Clone, PartialEq)]
enum Named {
    /// A note, by the deck of Arena.
    Deck(u16),
    /// Presenter, by a slide with a text.
    Presentation { id: String, number: Option<u16> },
}

impl Named {
    fn number(&self, index: &Index) -> Option<u16> {
        match self {
            Named::Deck(deck) => index.song_in(*deck),
            Named::Presentation { number, .. } => *number,
        }
    }

    /// Whether the other one is the same song.
    fn is(&self, other: &Named, index: &Index) -> bool {
        let number = self.number(index);
        self == other || (number.is_some() && number == other.number(index))
    }
}

/// What came so far.
#[derive(Debug, Default)]
pub struct Cues {
    /// Arrived, but after the moment of the last picture.
    waiting: VecDeque<Arrived>,
    /// A phrase was asked for before any song.
    unknown: bool,
    song: Option<Named>,
    /// The deck Ableton named last: its phrase notes and its taps belong there.
    deck: Option<u16>,
    /// The last note for the song that was on.
    noted: Option<Instant>,
    /// The song of the slide that is on in Presenter, and when it takes the place of this one.
    claim: Option<(Named, Instant)>,
    /// The presentation that is chosen in Presenter, and since when.
    chosen: Option<(String, Instant)>,
    /// The phrases of this song in the order they were asked for, as far back as they matter.
    begun: Vec<Begun>,
    /// The last one of them that has a text; the course ends a text with the number 0.
    phrase: Option<(Track, u16)>,
    /// What Presenter told last.
    told: Option<Slide>,
    /// That slide, or the one the operator tapped after it.
    slide: Option<Shown>,
    before: Option<Shown>,
    /// Where the song that is on has its text from, when the operator said so.
    source: Option<Source>,
    /// The operator turned the text off.
    hidden: bool,
    black: bool,
    taps: Taps,
    /// From its last full count.
    tempo: Option<Tempo>,
    /// The song that is on is that of the deck.
    in_tempo: bool,
    /// Where AbleSet was, and when.
    place: Option<(Place, Instant)>,
    /// Up to where the course of the song was played.
    led: Option<course::Led>,
    /// What was asked for behind the texts. It stays over a change of the song until another one
    /// is asked for.
    behind: Option<Behind>,
    /// See [`Cues::lacks`].
    lacks: Option<Behind>,
    /// It begins its song, or the band begins there after a stop or a jump.
    at_once: bool,
    /// The course lets it be calm from here on.
    calm: bool,
    /// AbleSet played when it was heard of last.
    plays: bool,
    /// AbleSet itself says where it is, or that it plays no song: not only the record of before
    /// the start.
    answers: bool,
    /// Since when the song of that background is over: AbleSet stopped then. `None` while it plays.
    stands: Option<Instant>,
    /// It is not over, because somebody goes on by hand.
    by_hand: bool,
}

/// Arena's tempo tap in the same MIDI preset.
fn is_tap(note: &Note) -> bool {
    (note.channel, note.number) == (1, 69) && note.velocity > 0
}

fn is_behind(behind: Option<Behind>, song: u16) -> bool {
    behind.is_some_and(|on| on.song == song)
}

impl Cues {
    /// Adds what arrived, in the order of the times. Only notes and slides say what is on.
    pub fn push(&mut self, arrived: Arrived) {
        self.waiting.push_back(arrived);
    }

    /// Goes on to `now` and returns what was due. What arrived later waits for the next picture;
    /// its phrase is then that much further.
    pub fn advance(&mut self, now: Instant, index: &Index) -> Vec<Due> {
        let mut due = Vec::new();
        while let Some(Arrived { at, input }) = self.waiting.pop_front_if(|next| next.at <= now) {
            self.settle(at, index);
            due.extend(self.steps(at, index));
            match input {
                Input::Note(note) => {
                    if is_tap(&note) {
                        self.taps.tap(at);
                        // While the same song is counted in again, the tempo known so far holds.
                        self.tempo = self.taps.tempo().or(self.tempo);
                    }
                    if let Some(cue) = Cue::of(&note) {
                        let effect = self.take(cue, at, index);
                        due.push(Due::Cue(Heard { at, note }, cue, effect));
                    }
                }
                Input::Slide(slide) => {
                    self.take_slide(slide.clone(), at, index);
                    due.push(Due::Slide(at, slide));
                }
                Input::Tap(tap) => {
                    self.tap(&tap, at, index);
                    due.push(Due::Tap(at, tap));
                }
                Input::Place(place) => {
                    if let Some(place) = &place {
                        self.by_hand = false;
                        due.extend(self.name_by_place(place, at, index));
                        // What was behind another song waits for the one of this song.
                        if is_behind(self.behind, place.song) && self.stands.is_some() {
                            (self.at_once, self.stands) = (true, None);
                        }
                    } else {
                        let steps = self.stop(at, index).into_iter();
                        due.extend(steps.map(|(at, cue)| Due::Step(at, cue)));
                        // A song without a background can stop after it.
                        self.stands = self.stands.or(self.plays.then_some(at));
                    }
                    (self.plays, self.answers) = (place.is_some(), true);
                    self.move_to(place, at);
                }
                // The band can be playing on: only a stop lets the background be calm.
                Input::Away => {
                    self.answers = false;
                    self.move_to(None, at);
                }
                Input::Live(_) | Input::Ahead(_) => {}
            }
        }
        self.settle(now, index);
        due.extend(self.steps(now, index));
        due
    }

    fn steps(&mut self, now: Instant, index: &Index) -> impl Iterator<Item = Due> + use<> {
        let steps = self.lead(now, index).into_iter();
        steps.map(|(at, cue)| Due::Step(at, cue))
    }

    fn take(&mut self, cue: Cue, at: Instant, index: &Index) -> Effect {
        match cue {
            Cue::Deck(deck) => {
                if self.deck != Some(deck) {
                    self.deck = Some(deck);
                    self.taps.another_song(at);
                    (self.tempo, self.lacks) = (None, None);
                }
                (self.noted, self.claim) = (Some(at), None);
                self.name(Named::Deck(deck), index)
            }
            Cue::Phrase(..) if self.song.is_none() => {
                self.unknown = true;
                Effect::NoSong
            }
            Cue::Phrase(track, number) => {
                // Ableton is still playing its song: whatever else is on goes.
                let deck = self.deck.map(Named::Deck);
                if let Some(deck) = deck.filter(|deck| self.is_in_phrases(deck, index)) {
                    self.name(deck, index);
                }
                if self.has_phrases(index) {
                    (self.noted, self.claim) = (Some(at), None);
                }
                if self.is_in_course(cue, index) {
                    return Effect::InCourse;
                }
                self.go_on_by_hand(self.on_number(index));
                self.begin(track, number, at);
                Effect::Taken
            }
            Cue::Background(number) => {
                let on = self.deck.map(Named::Deck).or_else(|| self.song.clone());
                let song = on.as_ref().and_then(|song| song.number(index));
                let (Some(on), Some(song)) = (on, song) else {
                    return Effect::NoSong;
                };
                if self.is_in_course(cue, index) {
                    return Effect::InCourse;
                }
                let asked = Behind { song, number };
                if !index.has_background(asked) {
                    // A song that has others does not go on with what was behind the one before.
                    self.begin_behind(&on, false, index);
                    self.lacks = Some(asked);
                    return Effect::NoBackground;
                }
                self.wake();
                match self.hang(asked) {
                    true => Effect::Taken,
                    false => Effect::SameBackground,
                }
            }
        }
    }

    /// What is asked for behind the texts.
    pub fn behind(&self) -> Option<Behind> {
        self.behind
    }

    /// The background that was asked for last, when its song does not have it.
    pub fn lacks(&self) -> Option<Behind> {
        self.lacks
    }

    /// Whether that is to be there without the slow change from one to the next.
    pub fn comes_at_once(&self) -> bool {
        self.at_once
    }

    /// Whether that is to be calm: its song got quiet or is over.
    pub fn is_calm(&self, now: Instant) -> bool {
        let stood = self
            .stands
            .map(|since| now.saturating_duration_since(since));
        !self.by_hand && (self.calm || stood.is_some_and(|stood| stood >= STANDS))
    }

    /// This is behind the texts now. `false` when it was already.
    fn hang(&mut self, behind: Behind) -> bool {
        self.lacks = None;
        let is_new = self.behind != Some(behind);
        if is_new {
            self.at_once = !is_behind(self.behind, behind.song);
            self.behind = Some(behind);
        }
        is_new
    }

    fn wake(&mut self) {
        (self.calm, self.stands, self.by_hand) = (false, None, false);
    }

    /// A text of a song comes, and not from its course. If AbleSet has stopped the song goes on
    /// without it, until there is no text any more or another song comes.
    fn go_on_by_hand(&mut self, song: Option<u16>) {
        let has_stopped = self.stands.is_some() && self.place.is_none();
        if has_stopped && song.is_some_and(|song| is_behind(self.behind, song)) {
            self.by_hand = true;
        }
    }

    fn on_number(&self, index: &Index) -> Option<u16> {
        self.song.as_ref().and_then(|song| song.number(index))
    }

    /// A song does not begin with what was behind the one before: it has the first background of
    /// its course, or its first one. Where Ableton names a song whose texts it starts, its notes
    /// for the backgrounds come as well.
    fn begin_behind(&mut self, song: &Named, by_notes: bool, index: &Index) {
        let its = song.number(index);
        let its = its.and_then(|number| Some((number, index.songs.get(&number)?)));
        let Some((song, file)) = its.filter(|(song, _)| !is_behind(self.behind, *song)) else {
            return;
        };
        let is_led = by_notes && file.has_phrases && file.course.background.is_empty();
        let first = file.course.first_background(&file.backgrounds);
        if let Some(number) = first.filter(|_| !is_led) {
            self.wake();
            self.hang(Behind { song, number });
        }
    }

    fn begin(&mut self, track: Track, number: u16, at: Instant) {
        self.begin_at(track, number, at, self.place_at(at), false);
    }

    fn begin_at(
        &mut self,
        track: Track,
        number: u16,
        at: Instant,
        place: Option<Place>,
        by_course: bool,
    ) {
        self.begun.push(Begun {
            track,
            number,
            at,
            until: self.hidden.then_some(at),
            place,
            by_course,
        });
        if number > 0 {
            self.phrase = Some((track, number));
        }
        // What was before the last phrase of the other track cannot be seen any more.
        let other = self.begun.iter().rposition(|b| b.track != track);
        self.begun.drain(..other.unwrap_or(self.begun.len() - 1));
    }

    /// The operator counts as the band does: who taps a phrase plays the song.
    fn tap(&mut self, tap: &Tap, at: Instant, index: &Index) {
        let has_phrases = self.has_phrases(index);
        if let Tap::Phrase(..) | Tap::Slide(_) = tap {
            // What is tapped is meant to be seen.
            self.hidden = false;
            self.go_on_by_hand(self.on_number(index));
            if has_phrases {
                (self.noted, self.claim) = (Some(at), None);
            }
        }
        let place = self.place_at(at);
        match tap {
            Tap::Phrase(track, number) if has_phrases => self.begin(*track, *number, at),
            Tap::Slide(slide) if self.song.is_some() => self.put(slide.clone(), at),
            Tap::Source(source) if has_phrases && self.source(index) != Some(*source) => {
                self.source = Some(*source);
                if let (Source::Presenter, Some(on)) = (source, &mut self.slide) {
                    // The text comes now, whenever it was put on in Presenter.
                    (on.at, on.until) = (at, self.hidden.then_some(at));
                    on.place = place;
                    self.before = None;
                }
            }
            Tap::Hide(hide) => {
                self.hidden = *hide;
                if *hide {
                    self.by_hand = false;
                    let phrases = self.begun.iter_mut().map(|begun| &mut begun.until);
                    let slide = self.slide.iter_mut().map(|on| &mut on.until);
                    for until in phrases.chain(slide) {
                        until.get_or_insert(at);
                    }
                }
            }
            Tap::Black(black) => self.black = *black,
            // The first three have nothing to act on; a type is a matter of the texts.
            Tap::Phrase(..) | Tap::Slide(_) | Tap::Source(_) | Tap::Type(_) => {}
        }
    }

    /// This slide takes the place of the one that is on.
    fn put(&mut self, slide: Slide, at: Instant) {
        let until = self.hidden.then_some(at);
        let place = self.place_at(at);
        let now = Shown {
            slide,
            at,
            until,
            place,
        };
        let before = self.slide.replace(now);
        self.before = before.map(|mut before| {
            before.until.get_or_insert(at);
            before
        });
    }

    /// Goes on to this song. Mostly Ableton and Presenter name the same.
    fn name(&mut self, song: Named, index: &Index) -> Effect {
        let deck = self.deck.map(Named::Deck);
        self.in_tempo = deck.is_some_and(|deck| deck.is(&song, index));
        if self.song.as_ref().is_some_and(|on| on.is(&song, index)) {
            return Effect::SameSong;
        }
        self.begin_behind(&song, matches!(song, Named::Deck(_)), index);
        let number = song.number(index);
        if number.is_none_or(|number| !is_behind(self.behind, number)) {
            self.by_hand = false;
        }
        // Presenter only takes the wall: the song goes on in AbleSet, and its course with it.
        if let Named::Deck(_) = song {
            self.led = None;
        }
        self.song = Some(song);
        self.begun.clear();
        (self.phrase, self.before, self.source) = (None, None, None);
        Effect::Taken
    }

    fn take_slide(&mut self, slide: Slide, at: Instant, index: &Index) {
        let told = self.told.replace(slide.clone());
        if told.is_some_and(|told| is_told_again(&told, &slide)) {
            if let Some(((chosen, _), id)) = self.chosen.as_mut().zip(slide.presentation) {
                *chosen = id;
            }
            return;
        }
        self.put(slide.clone(), at);
        self.leave_to_slides(index);
        // One that the wall does not show, a last click after the song, says nothing.
        if self.source(index) == Some(Source::Presenter) {
            match slide.text.is_empty() {
                true => self.by_hand = false,
                false => self.go_on_by_hand(slide.number),
            }
        }
        self.claim = None;
        let Some(id) = slide.presentation else {
            self.chosen = None;
            return;
        };
        let since = match self.chosen.take() {
            Some((chosen, since)) if chosen == id => since,
            _ => at,
        };
        self.chosen = Some((id.clone(), since));
        let number = slide.number;
        let song = Named::Presentation { id, number };
        // To choose a presentation is not to show it, and nobody sees an empty slide.
        if slide.text.is_empty() || self.song.as_ref().is_some_and(|on| on.is(&song, index)) {
            return;
        }
        let waits = self.song.as_ref().is_some_and(|on| {
            // The last slides of a song can still come after Ableton has named the next one.
            let late = self.noted.is_some_and(|noted| since <= noted);
            self.is_in_phrases(on, index) || (late && on.number(index).is_some())
        });
        let silent = self.noted.filter(|_| waits).map(|noted| noted + SILENCE);
        self.claim = Some((song, silent.map_or(at, |silent| silent.max(at))));
        self.settle(at, index);
    }

    /// The song of the slide takes over when its time has come. The slide starts then.
    fn settle(&mut self, now: Instant, index: &Index) {
        if let Some((song, from)) = self.claim.take_if(|(_, from)| *from <= now) {
            self.name(song, index);
            let place = self.place;
            if let Some(on) = &mut self.slide {
                on.at = from.max(on.at);
                on.place = place.map(|place| place_at(place, on.at));
                on.until = self.hidden.then_some(on.at);
            }
        }
    }

    /// Whether the phrases of the file of the song that is on are started here: by the notes, or by
    /// its course.
    pub fn has_phrases(&self, index: &Index) -> bool {
        let song = self.song.as_ref();
        song.is_some_and(|song| self.is_in_phrases(song, index))
    }

    fn is_in_phrases(&self, song: &Named, index: &Index) -> bool {
        song.number(index).is_some_and(|song| {
            let by_course = || index.has_texts_in_course(song) && self.is_led(song);
            index.has_phrases(song) || by_course()
        })
    }

    /// The one place that decides whose text is on: a song file with phrases is led by notes or by
    /// its course unless the operator says otherwise, every other song has its text from
    /// Presenter. `None` when no song is on.
    pub fn source(&self, index: &Index) -> Option<Source> {
        self.song.as_ref()?;
        let phrases = self.has_phrases(index);
        let notes = phrases && self.source != Some(Source::Presenter);
        Some(if notes {
            Source::Notes
        } else {
            Source::Presenter
        })
    }

    /// What has to be there to show the text of the song that is on.
    pub fn want(&self, index: &Index) -> Want {
        let Some(song) = &self.song else {
            return if self.unknown {
                Want::Unknown
            } else {
                Want::Alone
            };
        };
        let on = self.slide();
        let notes = self.source(index) == Some(Source::Notes);
        match (song.number(index), song) {
            (Some(number), _) if notes => Want::Phrases(number),
            (Some(number), _) => {
                // The slide before counts too: it still leaves when nothing is chosen any more.
                let before = self.before.as_ref().map(|before| &before.slide);
                let mut slides = on.into_iter().chain(before);
                let slide = slides.find(|slide| slide.number == Some(number));
                Want::Text {
                    id: slide.and_then(|slide| slide.presentation.clone()),
                    number: Some(number),
                }
            }
            (None, Named::Presentation { id, .. }) => Want::Text {
                id: Some(id.clone()),
                number: None,
            },
            // Nobody here knows the deck, but Presenter knows what is sung.
            (None, Named::Deck(deck)) => match on.and_then(|on| on.presentation.clone()) {
                Some(id) => Want::Text {
                    id: Some(id),
                    number: None,
                },
                None => Want::Deck(*deck),
            },
        }
    }

    /// What is on of `song`, which is there because of `want`.
    pub fn stage(&self, want: &Want, song: &Song, now: Instant) -> Stage {
        match want {
            Want::Phrases(_) => self.phrases(song, now),
            Want::Text { id: Some(id), .. } => self.slides(id, song, now),
            _ => [None, None],
        }
    }

    pub fn black(&self) -> bool {
        self.black
    }

    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// The slide that is on or would be if the text were not turned off.
    pub fn slide(&self) -> Option<&Slide> {
        self.slide.as_ref().map(|on| &on.slide)
    }

    /// The phrase asked for last.
    pub fn phrase(&self) -> Option<(Track, u16)> {
        self.phrase
    }

    /// The slide that is on, on the main track, and beside it the one that has just gone.
    fn slides(&self, id: &str, song: &Song, now: Instant) -> Stage {
        let playing = |shown: &Shown| {
            let Shown {
                slide,
                at,
                until,
                place,
            } = shown;
            let is_it = slide.presentation.as_deref() == Some(id);
            // A slide that was changed a moment ago is on as soon as its text is prepared.
            let mut phrases = song.main.iter();
            let phrase = phrases.position(|phrase| is_it && phrase.text == slide.text)?;
            let left = left(*at, *until, now)?;
            Some(Playing {
                strength: (1.0 - left.unwrap_or(0.0)) as f32,
                leaving: left,
                part: part(song, *place),
                ..Playing::new(phrase, self.written(song, *at, now))
            })
        };
        [&self.slide, &self.before].map(|shown| shown.as_ref().and_then(playing))
    }

    /// What has begun while the song is on that is meant by `want`, as far back as it matters for
    /// a picture, the oldest first.
    pub fn began(&self, want: &Want) -> Vec<Began<'_>> {
        match want {
            Want::Phrases(_) => {
                let begun = self.begun.iter().map(|begun| Began {
                    what: What::Phrase(begun.track, begun.number),
                    at: begun.at,
                    place: begun.place,
                });
                begun.collect()
            }
            // One of another presentation, or none, ends the one before as well.
            Want::Text { .. } => {
                let slides = [&self.before, &self.slide].into_iter().flatten();
                let began = slides.map(|on| Began {
                    what: What::Slide(&on.slide),
                    at: on.at,
                    place: on.place,
                });
                began.collect()
            }
            _ => Vec::new(),
        }
    }

    /// AbleSet says where it is. What has just begun gets its place from there.
    fn move_to(&mut self, place: Option<Place>, at: Instant) {
        if let Some(place) = place {
            self.look_for_jump(place, at);
        }
        self.place = place.map(|place| (place, at));
        let Some(place) = place else { return };
        let begun = self.begun.iter_mut().filter(|begun| !begun.by_course);
        let begun = begun.map(|b| (b.at, &mut b.place));
        let slides = [&mut self.slide, &mut self.before].into_iter().flatten();
        for (began, its) in begun.chain(slides.map(|on| (on.at, &mut on.place))) {
            if at.saturating_duration_since(began) <= LATE {
                *its = Some(place.after(-seconds(began, at)));
            }
        }
    }

    fn place_at(&self, at: Instant) -> Option<Place> {
        self.place.map(|place| place_at(place, at))
    }

    /// The tempo that Ableton tapped for the song that is on, or before it named any.
    pub fn tempo(&self) -> Option<Tempo> {
        self.tempo.filter(|_| self.in_tempo || self.song.is_none())
    }

    /// Takes what was on before the start of this program, as it was recorded.
    pub fn go_on(&mut self, before: Vec<Arrived>, index: &Index) {
        let Some(last) = before.last().map(|last| last.at) else {
            return;
        };
        for arrived in before {
            self.push(arrived);
        }
        self.advance(last, index);
        // Since then the band can have begun another song.
        self.answers = false;
    }

    /// How the band plays now, for whoever goes by it.
    pub fn band(&self, now: Instant, index: &Index) -> Band {
        if !self.answers {
            return Band::Unknown;
        }
        let place = self.place_at(now).filter(|place| place.bpm > 0.0);
        let Some(Place { song, beat, bpm }) = place else {
            return Band::Stands;
        };
        let file = index.songs.get(&song);
        let backgrounds = file.map_or(&[][..], |file| &file.course.background);
        let wait = to_one(backgrounds, beat) * 60.0 / bpm;
        let one = now + Duration::from_secs_f64(wait);
        Band::Plays(Beat { song, bpm, one })
    }

    /// Seconds of `song` as it is written: the band may play it faster or slower than its file
    /// says, and everything in it, the beats, the motions and the lengths, goes with the band.
    fn written(&self, song: &Song, from: Instant, now: Instant) -> f64 {
        let faster = self.tempo().map_or(1.0, |t| t.faster_than(song.bpm));
        seconds(from, now) * faster
    }

    /// The phrases of `song` that are on. When both tracks stand in the same place of the wall, a
    /// phrase that starts sends away the one of the other track.
    fn phrases(&self, song: &Song, now: Instant) -> Stage {
        let one_place = song.second_place == SecondPlace::Centre;
        Track::ALL.map(|track| {
            let last = self.begun.iter().rposition(|b| b.track == track)?;
            let begun = self.begun[last];
            let phrase = position(song, &begun)?;
            let seconds = self.written(song, begun.at, now);
            let beats = song.track(track)[phrase].beats;
            if beats.is_some_and(|beats| seconds >= beats * 60.0 / song.bpm) {
                return None;
            }
            // Those after it are all of the other track. One that the song does not have sends
            // nobody away: an empty column of Arena clears its own layer only.
            let mut others = self.begun[last + 1..].iter();
            let sent_away = others.find(|b| one_place && position(song, b).is_some());
            let until = sent_away.map(|other| other.at);
            let until = begun.until.into_iter().chain(until).min();
            Some(Playing {
                strength: (1.0 - left(begun.at, until, now)?.unwrap_or(0.0)) as f32,
                part: part(song, begun.place),
                ..Playing::new(phrase, seconds)
            })
        })
    }

    /// Seconds of the song since its latest phrase or slide started: the beats are counted from
    /// there.
    pub fn since_phrase(&self, want: &Want, song: &Song, now: Instant) -> Option<f64> {
        if let Want::Text { .. } = want {
            let [on, _] = self.stage(want, song, now);
            return on.map(|on| on.seconds);
        }
        let mut begun = self.begun.iter().rev();
        let latest = begun.find(|begun| position(song, begun).is_some())?;
        Some(self.written(song, latest.at, now))
    }

    /// The phrases asked for last that `song` does not have.
    pub fn missing(&self, want: &Want, song: &Song) -> Vec<Cue> {
        if !matches!(want, Want::Phrases(_)) {
            return Vec::new();
        }
        let last = |track| self.begun.iter().rfind(|b| b.track == track);
        let begun = Track::ALL.into_iter().filter_map(last);
        begun
            .filter(|begun| begun.number > 0 && position(song, begun).is_none())
            .map(|begun| Cue::Phrase(begun.track, begun.number))
            .collect()
    }
}

/// Where AbleSet is at `at` when nothing was told since.
fn place_at((place, told): (Place, Instant), at: Instant) -> Place {
    place.after(seconds(told, at))
}

/// The passage of `song` that begins or goes on at this place. AbleSet may play another song.
fn part(song: &Song, place: Option<Place>) -> Option<usize> {
    let place = place.filter(|place| place.song == song.number)?;
    song.part_at(place.beat)
}

fn position(song: &Song, begun: &Begun) -> Option<usize> {
    let mut phrases = song.track(begun.track).iter();
    phrases.position(|phrase| phrase.number == begun.number)
}

/// After a restart Presenter tells what is on, which is known already: from a recording, that has
/// the text of a slide but not its id. The slide goes on and does not come again.
fn is_told_again(told: &Slide, slide: &Slide) -> bool {
    let numbers = told.number.is_some() && told.number == slide.number;
    let same_song = numbers || told.presentation == slide.presentation;
    let recorded = told.id.is_none() && slide.id.is_some();
    recorded && same_song && told.text == slide.text
}

/// How much of its way out is done, from 0 to 1, by what began at `at` and has to go at `until`;
/// `None` inside when it stays. `None` outside when it cannot be seen: it is gone, or it had to
/// go before it was there.
fn left(at: Instant, until: Option<Instant>, now: Instant) -> Option<Option<f64>> {
    let Some(until) = until else {
        return Some(None);
    };
    let left = seconds(until, now) / LEAVE_SECONDS;
    (until > at && left < 1.0).then_some(Some(left))
}

fn seconds(from: Instant, to: Instant) -> f64 {
    to.saturating_duration_since(from).as_secs_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Decks;
    use crate::library::{InFile, Key};
    use std::sync::Arc;
    use std::time::Duration;
    use ws_model::motion::Uses;
    use ws_model::{Background, Course, Part};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    /// 120 beats a minute: a beat is half a second. The numbers are not the positions.
    const PHRASES: &str = r#"
        number = 900
        title = "x"
        bpm = 120
        [[main]]
        number = 1
        text = "a"
        beats = 8
        [[main]]
        number = 3
        text = "b"
        [[second]]
        number = 1
        text = "c"
        [[second]]
        number = 2
        text = "d"
        beats = 1
    "#;

    fn song(second_place: &str) -> Song {
        let head = format!("second_place = \"{second_place}\"");
        Song::from_toml(&(head + PHRASES)).unwrap()
    }

    /// The songs of the decks: 900 and 901 have a file with phrases, that of 163 has only a
    /// style, 12 has no file, and nobody knows deck 9.
    fn index() -> Index {
        let file = |number: u16, has_phrases| {
            let key = Key::File(format!("songs/{number}.toml").into());
            let background = |number| Background {
                number,
                loops: Vec::new(),
                lights: None,
            };
            let file = InFile {
                key,
                has_phrases,
                backgrounds: [4, 2].map(background).into(),
                course: Arc::default(),
                colours: ws_model::Colours::default(),
            };
            (number, file)
        };
        Index {
            decks: Decks::parse("6 = 900\n7 = 901\n5 = 163\n8 = 12").unwrap(),
            songs: [file(900, true), file(901, true), file(163, false)].into(),
            ..Index::default()
        }
    }

    /// The song files are led by notes.
    const NOTES: Want = Want::Phrases(900);

    struct Run {
        song: Song,
        start: Instant,
        cues: Cues,
    }

    impl Run {
        /// The song in deck 6 with these cues, in milliseconds from the start.
        fn new(list: &[(u64, Cue)]) -> Run {
            let mut run = Run {
                song: song("centre"),
                start: Instant::now(),
                cues: Cues::default(),
            };
            run.push(0, Cue::Deck(6));
            for (at, cue) in list {
                run.push(*at, *cue);
            }
            run
        }

        fn push(&mut self, at: u64, cue: Cue) {
            self.push_note(at, cue.note().unwrap());
        }

        fn push_note(&mut self, at: u64, note: Note) {
            self.push_input(at, Input::Note(note));
        }

        fn push_input(&mut self, at: u64, input: Input) {
            let at = self.start + MS(at);
            self.cues.push(Arrived { at, input });
        }

        fn advance(&mut self, at: u64) -> Vec<(Cue, Effect)> {
            let due = self.cues.advance(self.start + MS(at), &index());
            let cue = |due| match due {
                Due::Cue(_, cue, effect) => Some((cue, effect)),
                Due::Slide(..) | Due::Tap(..) | Due::Step(..) => None,
            };
            due.into_iter().filter_map(cue).collect()
        }

        fn want(&mut self, at: u64) -> Want {
            self.advance(at);
            self.cues.want(&index())
        }

        /// Position in the track, milliseconds and percent of the strength, by track.
        fn on(&mut self, at: u64, one_place: bool) -> [Option<(usize, u64, u64)>; 2] {
            self.advance(at);
            let song = song(if one_place { "centre" } else { "below" });
            let stage = self.cues.stage(&NOTES, &song, self.start + MS(at));
            stage.map(|on| {
                let on = on?;
                let ms = (on.seconds * 1000.0).round() as u64;
                Some((on.phrase, ms, (on.strength * 100.0).round() as u64))
            })
        }
    }

    const fn main(number: u16) -> Cue {
        Cue::Phrase(Track::Main, number)
    }

    const fn second(number: u16) -> Cue {
        Cue::Phrase(Track::Second, number)
    }

    #[test]
    fn the_map_is_that_of_arenas_preset() {
        let of = |channel, number| {
            Cue::of(&Note {
                channel,
                number,
                velocity: 1,
            })
        };
        assert_eq!(of(12, 0), Some(Cue::Deck(2)));
        assert_eq!(of(12, 127), Some(Cue::Deck(129)));
        assert_eq!(of(10, 0), Some(Cue::Deck(102)));
        assert_eq!(of(10, 127), Some(Cue::Deck(229)));
        assert_eq!(of(14, 0), Some(main(1)));
        assert_eq!(of(9, 127), Some(second(128)));
        assert_eq!(of(13, 0), Some(Cue::Background(1)));
        for other in [1, 8, 11, 15, 16] {
            assert_eq!(of(other, 5), None, "channel {other}");
        }
        for channel in [9, 10, 12, 13, 14] {
            let released = Note {
                channel,
                number: 5,
                velocity: 0,
            };
            assert_eq!(Cue::of(&released), None, "channel {channel}");
        }
    }

    #[test]
    fn every_cue_has_its_note_and_no_other_has() {
        let all = |cue: fn(u16) -> Cue| {
            let there = (0..=300).filter(|n| cue(*n).note().is_some());
            for number in there.clone() {
                assert_eq!(Cue::of(&cue(number).note().unwrap()), Some(cue(number)));
            }
            (
                there.clone().min().unwrap(),
                there.clone().max().unwrap(),
                there.count(),
            )
        };
        assert_eq!(all(Cue::Deck), (2, 229, 228));
        // Without the one that brings the track to the front.
        assert_eq!(all(main), (1, 128, 127));
        assert_eq!(all(second), (1, 128, 127));
        assert_eq!(all(Cue::Background), (1, 128, 128));
    }

    #[test]
    fn a_phrase_starts_when_its_note_arrived_and_not_at_the_picture() {
        let mut run = Run::new(&[(1000, main(1))]);
        assert_eq!(run.on(999, true), [None, None], "it has not arrived yet");
        assert_eq!(run.on(1000, true), [Some((0, 0, 100)), None]);
        // The picture came 13 ms after the note.
        assert_eq!(run.on(1013, true), [Some((0, 13, 100)), None]);
    }

    #[test]
    fn a_note_that_arrives_after_the_moment_of_the_picture_waits_for_the_next() {
        let mut run = Run::new(&[(10, main(1)), (20, main(3))]);
        assert_eq!(run.advance(9), [(Cue::Deck(6), Effect::Taken)]);
        assert_eq!(run.advance(19), [(main(1), Effect::Taken)]);
        assert_eq!(run.advance(20), [(main(3), Effect::Taken)]);
        assert_eq!(run.advance(5000), []);
    }

    #[test]
    fn a_phrase_replaces_the_one_of_its_track_at_once() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(1)), (500, main(3))]);
            assert_eq!(run.on(499, one_place)[0], Some((0, 499, 100)));
            assert_eq!(run.on(500, one_place), [Some((1, 0, 100)), None]);
        }
    }

    #[test]
    fn the_same_phrase_again_starts_from_its_beginning() {
        let mut run = Run::new(&[(0, main(1)), (700, main(1))]);
        assert_eq!(run.on(699, true)[0], Some((0, 699, 100)));
        assert_eq!(run.on(710, true)[0], Some((0, 10, 100)));
    }

    #[test]
    fn in_one_place_a_phrase_sends_the_other_track_away() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (3000, main(1))]);
        assert_eq!(run.on(999, true), [Some((1, 999, 100)), None]);
        assert_eq!(
            run.on(1000, true),
            [Some((1, 1000, 100)), Some((0, 0, 100))]
        );
        // The one that leaves goes on with its motion and gets weaker.
        assert_eq!(
            run.on(1075, true),
            [Some((1, 1075, 50)), Some((0, 75, 100))]
        );
        assert_eq!(run.on(1150, true), [None, Some((0, 150, 100))]);
        assert_eq!(run.on(2999, true), [None, Some((0, 1999, 100))]);
        // And back again.
        assert_eq!(
            run.on(3030, true),
            [Some((0, 30, 100)), Some((0, 2030, 80))]
        );
        assert_eq!(run.on(3200, true), [Some((0, 200, 100)), None]);
    }

    #[test]
    fn in_two_places_both_tracks_stay_on() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1))]);
        for at in [1000, 1075, 1150, 60_000] {
            let expected = [Some((1, at, 100)), Some((0, at - 1000, 100))];
            assert_eq!(run.on(at, false), expected);
        }
    }

    #[test]
    fn a_phrase_ends_after_its_length_even_while_it_leaves() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(1))]);
            assert!(run.on(3999, one_place)[0].is_some(), "8 beats");
            assert_eq!(run.on(4000, one_place), [None, None]);
        }
        let mut run = Run::new(&[(0, second(2)), (450, main(3))]);
        assert_eq!(run.on(499, true)[1], Some((1, 499, 67)));
        assert_eq!(run.on(500, true)[1], None, "its own end came first");
    }

    /// As it came from Ableton on 22 December 2026: with every phrase comes note 99 of its
    /// channel, which in Arena brings that track to the front.
    fn to_the_front(track: Track) -> Note {
        let phrase = Cue::Phrase(track, 1).note().unwrap();
        Note {
            number: 99,
            ..phrase
        }
    }

    #[test]
    fn the_note_that_brings_a_track_to_the_front_is_not_a_phrase() {
        let mut run = Run::new(&[(0, main(3))]);
        run.push_note(0, to_the_front(Track::Main));
        run.push(2000, second(1));
        run.push_note(2000, to_the_front(Track::Second));
        for one_place in [true, false] {
            assert_eq!(run.on(1000, one_place), [Some((1, 1000, 100)), None]);
        }
        assert_eq!(run.on(2500, true), [None, Some((0, 500, 100))]);
        assert_eq!(run.cues.missing(&NOTES, &run.song), []);
    }

    #[test]
    fn a_phrase_the_song_does_not_have_empties_only_its_own_track() {
        for one_place in [true, false] {
            let mut run = Run::new(&[(0, main(3)), (1000, main(2))]);
            assert_eq!(run.on(1000, one_place), [None, None]);
            assert_eq!(run.cues.missing(&NOTES, &run.song), [main(2)]);
            // Arena: an empty column on one layer, the new text on the other one.
            let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (1000, main(2))]);
            assert_eq!(run.on(1500, one_place), [None, Some((0, 500, 100))]);
            assert_eq!(run.cues.missing(&NOTES, &run.song), [main(2)]);
        }
        let mut run = Run::new(&[(0, second(9)), (0, main(2))]);
        run.advance(0);
        assert_eq!(
            run.cues.missing(&NOTES, &run.song),
            [main(2), second(9)],
            "by track"
        );
    }

    #[test]
    fn who_was_sent_away_does_not_come_back_when_the_other_track_gets_empty() {
        let mut run = Run::new(&[(0, main(3)), (1000, second(1)), (2000, second(9))]);
        assert_eq!(run.on(2500, true), [None, None]);
        assert_eq!(run.on(2500, false), [Some((1, 2500, 100)), None]);
    }

    #[test]
    fn another_song_is_empty_until_its_first_phrase() {
        let mut run = Run::new(&[(0, main(3)), (0, second(1)), (1000, Cue::Deck(7))]);
        assert_eq!(run.on(1000, false), [None, None]);
        assert_eq!(run.want(1000), Want::Phrases(901));
        assert_eq!(run.cues.missing(&NOTES, &run.song), []);
        run.push(1200, main(1));
        assert_eq!(run.on(1300, false), [Some((0, 100, 100)), None]);
    }

    #[test]
    fn the_same_song_again_changes_nothing() {
        let mut run = Run::new(&[(0, main(3)), (1000, Cue::Deck(6))]);
        run.advance(999);
        assert_eq!(run.advance(1000), [(Cue::Deck(6), Effect::SameSong)]);
        assert_eq!(run.on(1500, true)[0], Some((1, 1500, 100)));
    }

    #[test]
    fn a_background_belongs_to_the_song_of_ableton_and_stays_until_the_next() {
        let on = |song, number| Some(Behind { song, number });
        let mut run = Run::new(&[]);
        assert_eq!(run.advance(0).len(), 1);
        assert_eq!(run.cues.behind(), None, "a song alone asks for none");
        run.push(100, Cue::Background(4));
        assert_eq!(run.advance(100), [(Cue::Background(4), Effect::Taken)]);
        assert_eq!(run.cues.behind(), on(900, 4));
        run.push(200, Cue::Background(4));
        let same = [(Cue::Background(4), Effect::SameBackground)];
        assert_eq!(run.advance(200), same);
        // The next song is there, but its background was not asked for yet.
        run.push(300, Cue::Deck(7));
        run.advance(300);
        assert_eq!(run.cues.behind(), on(900, 4));
        run.push(400, Cue::Background(4));
        assert_eq!(run.advance(400), [(Cue::Background(4), Effect::Taken)]);
        assert_eq!(run.cues.behind(), on(901, 4));
        // Nobody knows the song of deck 9.
        run.push(500, Cue::Deck(9));
        run.push(500, Cue::Background(1));
        assert_eq!(run.advance(500)[1], (Cue::Background(1), Effect::NoSong));
        assert_eq!(run.cues.behind(), on(901, 4));
    }

    #[test]
    fn the_background_gets_calm_when_ableset_has_stopped() {
        let place = |song, beat| {
            Input::Place(Some(Place {
                song,
                beat,
                bpm: 120.0,
            }))
        };
        let calm = |run: &mut Run, at| {
            run.advance(at);
            run.cues.is_calm(run.start + MS(at))
        };
        let stopped = || {
            let mut run = Run::new(&[(0, Cue::Background(4)), (0, main(1))]);
            run.push_input(100, place(900, 0.0));
            run.push_input(5_000, Input::Place(None));
            run
        };
        let mut run = stopped();
        assert!(!calm(&mut run, 4_000));
        assert!(!calm(&mut run, 6_990), "it can be a jump");
        assert!(calm(&mut run, 7_000));
        run.push_input(7_500, Input::Place(None));
        assert!(calm(&mut run, 7_510), "it still stands");
        assert_eq!(run.cues.behind().map(|on| on.number), Some(4));
        run.push_input(8_000, place(900, 12.0));
        assert!(!calm(&mut run, 8_000));

        // Whatever begins by hand after the song wakes it.
        let mut by_hand: Vec<Run> = (0..3).map(|_| stopped()).collect();
        by_hand[0].push(8_000, Cue::Background(4));
        by_hand[1].push(8_000, main(3));
        by_hand[2].push_input(8_000, Input::Slide(slide_of(163, "b")));
        for (i, run) in by_hand.iter_mut().enumerate() {
            assert!(calm(run, 7_990), "{i}");
            assert!(!calm(run, 60_000), "{i}");
        }
        // A slide does not where the wall has the phrases of the song, and neither do the texts of
        // a song without a background.
        for song in [900, 12] {
            let mut run = stopped();
            run.push_input(8_000, Input::Slide(slide_of(song, "a")));
            assert!(calm(&mut run, 60_000), "{song}");
        }

        // The next one has no background here, and it stops as well.
        let mut run = stopped();
        run.push_input(8_000, place(12, 0.0));
        assert!(calm(&mut run, 20_000));
        run.push_input(20_000, Input::Place(None));
        assert!(calm(&mut run, 20_010), "nobody plays");

        // The next song begins with its own background, not with that of the one before.
        let mut run = stopped();
        run.push(8_000, Cue::Deck(7));
        run.push_input(8_100, place(901, 0.0));
        run.push(8_200, main(1));
        run.push_input(8_300, Input::Slide(slide_of(900, "a")));
        assert!(calm(&mut run, 10_000));
        run.push(10_100, Cue::Background(2));
        assert!(!calm(&mut run, 10_100));
        assert_eq!(run.cues.behind().map(|on| on.song), Some(901));

        // AbleSet does not answer: the band can be playing on. It is over when AbleSet says so.
        let mut run = Run::new(&[(0, Cue::Background(4))]);
        run.push_input(100, place(900, 0.0));
        run.push_input(5_000, Input::Away);
        assert!(!calm(&mut run, 60_000));
        run.push_input(60_000, Input::Place(None));
        assert!(!calm(&mut run, 61_990));
        assert!(calm(&mut run, 62_000));

        // It goes on after a stop, and with it the background at once.
        let mut run = stopped();
        run.advance(8_000);
        assert!(run.cues.is_calm(run.start + MS(8_000)));
        run.push_input(8_100, place(900, 12.0));
        run.advance(8_100);
        assert!(run.cues.comes_at_once());

        // Where AbleSet never played nobody waits for it.
        let mut run = Run::new(&[(0, Cue::Background(4))]);
        run.push_input(100, Input::Place(None));
        assert!(!calm(&mut run, 60_000));
    }

    #[test]
    fn who_goes_on_by_hand_after_a_song_wakes_its_background_until_the_text_goes() {
        let calm = |run: &mut Run, at| {
            run.advance(at);
            run.cues.is_calm(run.start + MS(at))
        };
        let (beat, bpm) = (0.0, 120.0);
        let place = |song| Input::Place(Some(Place { song, beat, bpm }));
        let slide = |song, text| Input::Slide(slide_of(song, text));
        let hide = |hide| Input::Tap(Tap::Hide(hide));
        // Its texts come from Presenter.
        let stopped = || {
            let mut run = Run::silent();
            run.push_input(0, place(163));
            run.push_input(5_000, Input::Place(None));
            run
        };
        // The last one says something else: nothing to read, no text on the wall, another song.
        for ends in [slide(163, ""), hide(true), slide(12, "c"), place(12)] {
            let mut run = stopped();
            run.push_input(8_000, slide(163, "a"));
            assert!(calm(&mut run, 7_990));
            assert!(!calm(&mut run, 60_000), "it goes on by hand");
            run.push_input(60_000, ends.clone());
            assert!(calm(&mut run, 60_000), "{ends:?}");
            assert_eq!(run.cues.behind().map(|on| on.song), Some(163));
        }
        let mut run = stopped();
        run.push_input(8_000, slide(163, "a"));
        run.push_input(9_000, slide(163, ""));
        run.push_input(10_000, slide(163, "b"));
        assert!(!calm(&mut run, 60_000), "after a pause in the text");
        run.push_input(60_000, hide(false));
        assert!(!calm(&mut run, 60_000), "the text was on");
        // While AbleSet plays, or does not answer, a slide is only a slide.
        for away in [false, true] {
            let mut run = Run::silent();
            run.push_input(0, place(163));
            if away {
                run.push_input(3_000, Input::Away);
            }
            run.push_input(4_000, slide(163, "a"));
            run.push_input(5_000, Input::Place(None));
            assert!(!calm(&mut run, 6_990), "{away}");
            assert!(calm(&mut run, 7_000), "{away}");
        }
        // AbleSet leads again, and then it stops.
        run.push_input(61_000, place(163));
        assert!(!calm(&mut run, 70_000));
        run.push_input(70_000, Input::Place(None));
        assert!(calm(&mut run, 72_000));
    }

    #[test]
    fn a_background_that_a_song_does_not_have_changes_nothing() {
        let on = |song, number| Some(Behind { song, number });
        let mut run = Run::new(&[(0, Cue::Background(4))]);
        run.advance(0);
        let ask = |run: &mut Run, at, number| {
            run.push(at, Cue::Background(number));
            let [(_, effect)] = run.advance(at)[..] else {
                panic!("one note, one effect");
            };
            (effect, run.cues.behind(), run.cues.lacks())
        };
        let missed = |song, number| (Effect::NoBackground, on(900, 4), on(song, number));
        assert_eq!(ask(&mut run, 100, 3), missed(900, 3));
        // It is told until another one comes.
        assert_eq!(ask(&mut run, 200, 2), (Effect::Taken, on(900, 2), None));
        assert_eq!(ask(&mut run, 300, 4), (Effect::Taken, on(900, 4), None));
        // A song without a file leaves what was there, and it does not get lively again.
        run.cues.calm = true;
        run.push(400, Cue::Deck(8));
        run.advance(400);
        assert_eq!(ask(&mut run, 500, 1), missed(12, 1));
        assert!(run.cues.is_calm(run.start));
        // One that has others begins with its first one. What the song before missed is over.
        run.push(600, Cue::Deck(7));
        run.advance(600);
        assert_eq!((run.cues.behind(), run.cues.lacks()), (on(900, 4), None));
        let begun = (Effect::NoBackground, on(901, 2), on(901, 9));
        assert_eq!(ask(&mut run, 700, 9), begun);
        assert!(run.cues.comes_at_once() && !run.cues.is_calm(run.start));
    }

    #[test]
    fn a_song_without_notes_of_its_own_begins_with_its_first_background_at_once() {
        let on = |song, number| Some(Behind { song, number });
        let place = |song| {
            let (beat, bpm) = (0.0, 120.0);
            Input::Place(Some(Place { song, beat, bpm }))
        };
        // Its texts come from Presenter, and Ableton or AbleSet names it.
        for named in [Input::Note(Cue::Deck(5).note().unwrap()), place(163)] {
            let mut run = Run::silent();
            run.cues.behind = on(900, 4);
            run.push_input(0, named);
            run.advance(0);
            assert_eq!(run.cues.behind(), on(163, 2));
            assert!(run.cues.comes_at_once());
            run.push(100, Cue::Background(4));
            run.advance(100);
            assert_eq!(run.cues.behind(), on(163, 4));
            assert!(!run.cues.comes_at_once());
        }
        // The notes of this one come from Ableton, but nobody heard them where it began.
        let mut run = Run::silent();
        run.push_input(0, place(901));
        run.advance(0);
        assert_eq!(run.cues.behind(), on(901, 2));
        // With the note of its name those of its backgrounds come as well.
        let mut run = Run::new(&[(0, Cue::Background(4)), (100, Cue::Deck(7))]);
        run.advance(100);
        assert_eq!(run.cues.behind(), on(900, 4));
        run.push(200, Cue::Background(4));
        run.advance(200);
        assert_eq!(run.cues.behind(), on(901, 4));
        assert!(run.cues.comes_at_once());
    }

    #[test]
    fn a_song_of_presenter_alone_begins_with_its_first_background() {
        let on = |song, number| Some(Behind { song, number });
        let mut run = Run::silent();
        run.push_input(0, Input::Slide(slide_of(12, "a")));
        run.advance(0);
        assert_eq!(run.cues.behind(), None, "it has no file");
        run.push_input(100, Input::Slide(slide_of(163, "b")));
        run.advance(100);
        assert_eq!(run.cues.behind(), on(163, 2));
        // Ableton names the song as well, and then it leads.
        run.push(200, Cue::Deck(5));
        run.push(200, Cue::Background(4));
        run.push_input(300, Input::Slide(slide_of(163, "c")));
        run.advance(300);
        assert_eq!(run.cues.behind(), on(163, 4));
        // What was behind another song does not stay behind one of Presenter alone.
        let mut run = Run::silent();
        run.cues.behind = on(900, 4);
        run.push_input(0, Input::Slide(slide_of(163, "b")));
        run.advance(0);
        assert_eq!(run.cues.behind(), on(163, 2));
    }

    #[test]
    fn a_released_key_and_other_notes_change_nothing() {
        let mut run = Run::new(&[(0, main(3))]);
        let released = Note {
            velocity: 0,
            ..main(3).note().unwrap()
        };
        run.push_note(100, released);
        let light = Note {
            channel: 15,
            number: 5,
            velocity: 100,
        };
        run.push_note(200, light);
        assert_eq!(run.advance(300).len(), 2, "the song and the phrase");
        assert_eq!(run.on(300, true)[0], Some((1, 300, 100)));
    }

    #[test]
    fn until_a_song_is_named_there_is_nothing_to_play() {
        let mut run = Run {
            cues: Cues::default(),
            ..Run::new(&[])
        };
        assert_eq!(run.want(0), Want::Alone);
        let mut hear = |note| {
            run.push_note(0, note);
            let due = run.advance(0);
            (due.first().map(|(_, effect)| *effect), run.want(0))
        };
        let light = Note {
            channel: 15,
            number: 5,
            velocity: 100,
        };
        assert_eq!(hear(light), (None, Want::Alone), "not one for the texts");
        let phrase = main(1).note().unwrap();
        assert_eq!(hear(phrase), (Some(Effect::NoSong), Want::Unknown));
        let deck = Cue::Deck(6).note().unwrap();
        assert_eq!(hear(deck), (Some(Effect::Taken), NOTES));
        assert_eq!(run.on(0, false), [None, None]);
    }

    #[test]
    fn the_beat_counts_from_the_latest_phrase_there_is() {
        let mut run = Run::new(&[(0, main(3)), (400, second(1)), (900, main(2))]);
        let mut since = |at| {
            run.advance(at);
            let since = {
                let now = run.start + MS(at);
                run.cues.since_phrase(&NOTES, &run.song, now)
            };
            since.map(|s| (s * 1000.0).round() as u64)
        };
        assert_eq!(since(300), Some(300));
        assert_eq!(since(500), Some(100));
        assert_eq!(since(1000), Some(600), "the last one does not exist");
        let nothing = Run::new(&[]).cues;
        assert_eq!(nothing.since_phrase(&NOTES, &run.song, run.start), None);
    }

    impl Run {
        /// Taps this many milliseconds apart, the first one at `at`.
        fn count_in(&mut self, at: u64, apart: u64, count: u64) {
            for tap in 0..count {
                let note = Note {
                    channel: 1,
                    number: 69,
                    velocity: 100,
                };
                self.push_note(at + tap * apart, note);
            }
        }
    }

    #[test]
    fn a_song_goes_with_the_tempo_that_ableton_taps() {
        // The file says 120 beats a minute, the band plays 150: a quarter faster.
        let mut run = Run::new(&[]);
        run.count_in(0, 400, 8);
        run.push(4000, main(1));
        assert_eq!(run.on(4400, true)[0], Some((0, 500, 100)), "after a beat");
        let tempo = run.cues.tempo().unwrap();
        assert!((tempo.bpm - 150.0).abs() < 1e-6, "{tempo:?}");
        let since = run
            .cues
            .since_phrase(&NOTES, &run.song, run.start + MS(4400));
        assert!((since.unwrap() - 0.5).abs() < 1e-6, "{since:?}");
        assert!(run.on(7199, true)[0].is_some());
        assert_eq!(run.on(7200, true)[0], None, "8 beats of the band");
    }

    #[test]
    fn a_phrase_leaves_equally_fast_in_every_tempo() {
        let mut run = Run::new(&[]);
        run.count_in(0, 250, 8);
        run.push(3000, main(3));
        run.push(4000, second(1));
        assert_eq!(run.on(4075, false)[1], Some((0, 75, 100)), "240 is 120");
        assert_eq!(run.on(4075, true)[0], Some((1, 1075, 50)));
        let mut run = Run::new(&[]);
        run.count_in(0, 400, 8);
        run.push(4000, main(3));
        run.push(5000, second(1));
        assert_eq!(run.on(5075, true)[0], Some((1, 1344, 50)));
    }

    #[test]
    fn the_tempo_belongs_to_its_song() {
        let mut run = Run::new(&[]);
        run.count_in(0, 400, 8);
        run.advance(3000);
        let first = run.cues.tempo();
        assert!(first.is_some());
        // The same song from its start: until it is counted in again, the known tempo holds.
        run.push(10_000, Cue::Deck(6));
        run.count_in(10_000, 400, 2);
        run.advance(11_000);
        assert_eq!(run.cues.tempo(), first);
        // Another one: only its own taps count, also the one just before its note.
        run.count_in(19_990, 500, 1);
        run.push(20_000, Cue::Deck(7));
        run.advance(20_400);
        assert_eq!(run.cues.tempo(), None);
        run.count_in(20_490, 500, 2);
        run.advance(21_100);
        assert_eq!(run.cues.tempo(), None, "two beats are not enough");
        run.count_in(21_490, 500, 1);
        run.advance(21_490);
        let tempo = run.cues.tempo().unwrap();
        assert!((tempo.bpm - 120.0).abs() < 1e-6, "{tempo:?}");
    }

    #[test]
    fn only_the_tap_of_arenas_preset_is_a_tap() {
        let mut run = Run::new(&[]);
        let taps = [(1, 68, 100), (2, 69, 100), (1, 69, 0)];
        for (i, (channel, number, velocity)) in taps.into_iter().enumerate() {
            for beat in 0..8 {
                let note = Note {
                    channel,
                    number,
                    velocity,
                };
                run.push_note(i as u64 * 10_000 + beat * 500, note);
            }
        }
        run.advance(60_000);
        assert_eq!(run.cues.tempo(), None);
        let mut cues = Cues::default();
        let note = Note {
            channel: 1,
            number: 69,
            velocity: 100,
        };
        let at = Instant::now();
        let input = Input::Note(note);
        cues.push(Arrived { at, input });
        assert_eq!(cues.advance(at, &index()), [], "a tap asks for nothing");
        assert_eq!(
            cues.want(&index()),
            Want::Alone,
            "and does not start a song"
        );
    }

    #[test]
    fn what_cannot_be_seen_any_more_is_forgotten() {
        let turns: Vec<_> = (0..500)
            .map(|i| (i * 10, if i % 2 == 0 { main(3) } else { second(1) }))
            .collect();
        let mut run = Run::new(&turns);
        assert_eq!(run.on(4_999, true), [Some((1, 19, 94)), Some((0, 9, 100))]);
        assert_eq!(run.cues.begun.len(), 2);
    }

    /// Slides of Presenter, `None` as their presentation when none is chosen.
    impl Run {
        /// Nothing came yet.
        fn silent() -> Run {
            Run {
                cues: Cues::default(),
                ..Run::new(&[])
            }
        }

        fn slide(&mut self, at: u64, presentation: Option<&str>, text: &str) {
            let slide = Slide {
                presentation: presentation.map(String::from),
                // As the ids are written here: `163` and `163b` are the song 163 in the library
                // of the band, `foreign` is from another one.
                number: presentation.and_then(|id| id.trim_end_matches('b').parse().ok()),
                text: text.into(),
                ..Slide::default()
            };
            self.push_input(at, Input::Slide(slide));
        }

        /// What is on of the presentation that is wanted: text, milliseconds, percent.
        fn slides(&mut self, at: u64) -> [Option<(&'static str, u64, u64)>; 2] {
            const TEXTS: [&str; 3] = ["Haj", "Radujme sa!", "Veseľme sa!"];
            let want = self.want(at);
            let phrases = TEXTS.iter().zip(1..);
            let phrases = phrases.map(|(text, number)| ws_model::Phrase::new(number, text));
            let song = Song {
                main: phrases.clone().collect(),
                second: phrases.collect(),
                ..song("centre")
            };
            let now = self.start + MS(at);
            let ms = |seconds: f64| (seconds * 1000.0).round() as u64;
            let stage = self.cues.stage(&want, &song, now);
            let since = self.cues.since_phrase(&want, &song, now);
            assert_eq!(since.map(ms), stage[0].map(|on| ms(on.seconds)));
            assert_eq!(self.cues.missing(&want, &song), []);
            stage.map(|on| {
                let on = on?;
                let strength = (on.strength * 100.0).round() as u64;
                Some((TEXTS[on.phrase], ms(on.seconds), strength))
            })
        }
    }

    /// The passages of the songs in these tests: from beat 10 and from beat 20, ten beats each.
    fn with_parts(song: Song) -> Song {
        let part = |from: f64| Part {
            to: from + 10.0,
            from,
            motion: Uses::default(),
        };
        Song {
            part: vec![part(10.0), part(20.0)],
            ..song
        }
    }

    impl Run {
        /// Two beats a second.
        fn place(&mut self, at: u64, song: u16, beat: f64) {
            let bpm = 120.0;
            self.push_input(at, Input::Place(Some(Place { song, beat, bpm })));
        }

        /// The passages of what is on of song 900, main and second.
        fn parts(&mut self, at: u64) -> [Option<Option<usize>>; 2] {
            assert_eq!(self.want(at), NOTES);
            let song = with_parts(song("centre"));
            let stage = self.cues.stage(&NOTES, &song, self.start + MS(at));
            stage.map(|on| on.map(|on| on.part))
        }
    }

    #[test]
    fn the_band_plays_what_ableset_says_and_nothing_else() {
        let mut index = index();
        let band = |run: &mut Run, at, index: &Index| {
            run.advance(at);
            run.cues.band(run.start + MS(at), index)
        };
        let mut run = Run::new(&[]);
        let zero = run.start;
        let plays = |song, at| {
            let (bpm, one) = (120.0, zero + MS(at));
            Band::Plays(Beat { song, bpm, one })
        };
        // The taps of Ableton alone say nothing: they are old after a while.
        run.count_in(0, 700, 8);
        assert_eq!(band(&mut run, 5_000, &index), Band::Unknown);
        assert!(run.cues.tempo().is_some());
        run.place(5_100, 900, 0.5);
        assert_eq!(band(&mut run, 5_350, &index), plays(900, 5_350));
        // A song that wall-songs has nothing of, and no note of it.
        run.place(5_400, 77, 0.5);
        assert_eq!(band(&mut run, 5_550, &index), plays(77, 5_650));
        run.push_input(5_600, Input::Place(None));
        assert_eq!(band(&mut run, 5_600, &index), Band::Stands);
        run.push_input(5_700, Input::Away);
        assert_eq!(band(&mut run, 5_700, &index), Band::Unknown);
        // Somebody wrote it by hand.
        let (song, beat, bpm) = (900, 0.0, 0.0);
        run.push_input(5_800, Input::Place(Some(Place { song, beat, bpm })));
        assert_eq!(band(&mut run, 5_800, &index), Band::Stands);
        // The backgrounds of a song say where the bars begin.
        let song = index.songs.get_mut(&900).unwrap();
        let background = vec![(0.0, 2).into(), (17.0, 4).into()];
        song.course = Arc::new(Course {
            background,
            ..Course::default()
        });
        run.place(6_000, 900, 0.0);
        assert_eq!(band(&mut run, 6_000, &index), plays(900, 6_500));
    }

    #[test]
    fn a_recording_of_before_says_nothing_of_the_band_now() {
        let index = index();
        let place = |song: Option<u16>| {
            let (beat, bpm) = (0.0, 120.0);
            Input::Place(song.map(|song| Place { song, beat, bpm }))
        };
        // The record ends in a song, or after it.
        for last in [Some(900), None] {
            let mut run = Run::new(&[]);
            let at = |at| run.start + MS(at);
            let before = [(0, Some(900)), (500, last)].map(|(moment, song)| Arrived {
                at: at(moment),
                input: place(song),
            });
            run.cues.go_on(before.into(), &index);
            assert_eq!(run.cues.band(at(600), &index), Band::Unknown, "{last:?}");
            // AbleSet itself.
            run.push_input(700, place(None));
            run.advance(700);
            assert_eq!(run.cues.band(run.start + MS(700), &index), Band::Stands);
        }
    }

    #[test]
    fn a_phrase_belongs_to_the_passage_in_which_it_begins() {
        let mut run = Run::new(&[(0, Cue::Deck(6)), (0, main(3))]);
        assert_eq!(
            run.parts(100),
            [Some(None), None],
            "nobody said where it is"
        );
        run.place(1_000, 900, 0.0);
        run.push(5_700, main(3));
        assert_eq!(run.parts(5_750), [Some(None), None], "beat 9.4");
        run.push(5_900, main(3));
        assert_eq!(run.parts(5_950), [Some(Some(0)), None], "beat 9.8");
        run.push(6_000, main(3));
        assert_eq!(run.parts(6_050), [Some(Some(0)), None], "beat 10");
        assert_eq!(run.parts(12_000), [Some(Some(0)), None], "it stays with it");
        run.push(12_000, second(1));
        assert_eq!(run.parts(12_050), [Some(Some(0)), Some(Some(1))]);

        // A jump back, then a song on the line of AbleSet that is not here, then a stop.
        run.place(13_000, 900, 12.0);
        run.push(13_100, main(3));
        assert_eq!(run.parts(14_000), [Some(Some(0)), None]);
        run.place(14_500, 903, 12.0);
        run.push(14_600, main(3));
        assert_eq!(run.parts(15_000), [Some(None), None]);
        run.place(15_500, 900, 22.0);
        run.push(15_600, main(3));
        assert_eq!(run.parts(16_000), [Some(Some(1)), None]);
        run.push_input(16_500, Input::Place(None));
        run.push(16_600, main(3));
        assert_eq!(run.parts(17_000), [Some(None), None]);
    }

    #[test]
    fn a_jump_that_is_told_late_counts_for_the_phrase_that_began_with_it() {
        let mut run = Run::new(&[(0, Cue::Deck(6)), (0, main(3))]);
        run.place(500, 900, 12.0);
        assert_eq!(run.parts(550), [Some(Some(0)), None], "it began at beat 11");
        // It plays on, and the note comes before AbleSet says that it has jumped.
        run.push(2_000, main(3));
        assert_eq!(run.parts(2_050), [Some(Some(0)), None]);
        run.place(2_400, 900, 20.8);
        assert_eq!(run.parts(2_450), [Some(Some(1)), None]);
        // What has been on for longer stays as it is, and a stop says nothing about it.
        run.place(2_700, 900, 0.0);
        assert_eq!(run.parts(2_750), [Some(Some(1)), None]);
        run.push(3_000, main(3));
        run.push_input(3_100, Input::Place(None));
        run.place(3_300, 900, 12.0);
        run.push_input(3_400, Input::Place(None));
        assert_eq!(run.parts(3_450), [Some(Some(0)), None]);
        // Now it is in the next passage, but the phrase began before the edge.
        run.push(4_000, main(3));
        run.place(4_400, 900, 20.2);
        assert_eq!(run.parts(4_450), [Some(Some(0)), None]);
    }

    #[test]
    fn a_slide_belongs_to_the_passage_in_which_it_comes() {
        let mut run = Run::silent();
        let song = |main: &str| {
            let mut phrases = [
                ws_model::Phrase::new(1, "Haj"),
                ws_model::Phrase::new(2, main),
            ];
            phrases[1].text = main.into();
            with_parts(Song {
                number: 163,
                main: phrases.to_vec(),
                second: phrases.to_vec(),
                ..song("centre")
            })
        };
        let song = song("Radujme sa!");
        let parts = |run: &mut Run, at: u64| {
            let want = run.want(at);
            let stage = run.cues.stage(&want, &song, run.start + MS(at));
            stage.map(|on| on.map(|on| on.part))
        };
        run.place(0, 163, 12.0);
        run.slide(0, Some("163"), "Haj");
        assert_eq!(parts(&mut run, 50), [Some(Some(0)), None]);
        run.slide(5_000, Some("163"), "Radujme sa!");
        let both = [Some(Some(1)), Some(Some(0))];
        assert_eq!(
            parts(&mut run, 5_050),
            both,
            "the first one leaves as it came"
        );
        assert_eq!(parts(&mut run, 9_000), [Some(Some(1)), None]);
    }

    #[test]
    fn what_began_is_told_with_its_moment_and_its_place() {
        let mut run = Run::new(&[(1_000, main(3)), (2_000, second(9))]);
        let told = |run: &mut Run, at: u64| {
            let want = run.want(at);
            let began = run.cues.began(&want).into_iter();
            let began = began.map(|Began { what, at, place }| {
                let what = match what {
                    What::Phrase(track, number) => format!("{} {number}", track.name()),
                    What::Slide(slide) => slide.text.clone(),
                };
                let beat = place.map(|place| place.beat.round());
                (what, (at - run.start).as_millis() as u64, beat)
            });
            began.collect::<Vec<_>>()
        };
        let began = |what: &str, at, beat| (what.to_string(), at, beat);
        assert_eq!(told(&mut run, 1_000), [began("main 3", 1_000, None)]);
        // What came last is told a little late.
        run.place(2_400, 900, 20.8);
        let both = [
            began("main 3", 1_000, None),
            began("second 9", 2_000, Some(20.0)),
        ];
        assert_eq!(told(&mut run, 2_400), both);

        let mut run = Run::silent();
        assert_eq!(told(&mut run, 0), []);
        run.slide(0, Some("163"), "Haj");
        run.slide(500, None, "");
        let both = [began("Haj", 0, None), began("", 500, None)];
        assert_eq!(told(&mut run, 500), both);
        run.slide(900, Some("163"), "Radujme sa!");
        let both = [began("", 500, None), began("Radujme sa!", 900, None)];
        assert_eq!(told(&mut run, 900), both);
    }

    fn text(id: Option<&str>, number: Option<u16>) -> Want {
        let id = id.map(String::from);
        Want::Text { id, number }
    }

    #[test]
    fn a_song_with_phrases_is_led_by_notes_and_any_other_by_presenter() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "Haj");
        assert_eq!(run.want(0), text(Some("163"), Some(163)), "only a style");
        run.slide(10, Some("12"), "Haj");
        assert_eq!(run.want(10), text(Some("12"), Some(12)), "no file");
        run.slide(20, Some("foreign"), "Haj");
        assert_eq!(run.want(20), text(Some("foreign"), None));
        // The tuned phrases are not covered by the same words in Presenter.
        run.slide(30, Some("900"), "Haj");
        assert_eq!(run.want(30), NOTES);
        run.push(40, main(3));
        assert_eq!(run.on(50, true), [Some((1, 10, 100)), None]);
    }

    #[test]
    fn a_slide_replaces_the_one_before_and_that_one_leaves() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "Haj");
        assert_eq!(run.slides(13), [Some(("Haj", 13, 100)), None]);
        run.slide(1000, Some("163"), "Radujme sa!");
        assert_eq!(run.slides(999), [Some(("Haj", 999, 100)), None]);
        let both = [Some(("Radujme sa!", 75, 100)), Some(("Haj", 1075, 50))];
        assert_eq!(run.slides(1075), both);
        assert_eq!(run.slides(1150), [Some(("Radujme sa!", 150, 100)), None]);
        // An empty slide, and nothing chosen at all.
        run.slide(2000, Some("163"), "");
        let leaves = [None, Some(("Radujme sa!", 1075, 50))];
        assert_eq!(run.slides(2075), leaves);
        assert_eq!(run.slides(2150), [None, None]);
        run.slide(3000, Some("163"), "Haj");
        run.slide(4000, None, "");
        assert_eq!(run.slides(4075), [None, Some(("Haj", 1075, 50))]);
        assert_eq!(run.slides(4150), [None, None]);
        // It comes back; the song is still the same.
        run.slide(5000, Some("163"), "Haj");
        assert_eq!(run.slides(5010), [Some(("Haj", 10, 100)), None]);
    }

    #[test]
    fn a_song_of_presenter_goes_with_the_tempo_that_was_tapped_for_it() {
        let mut run = Run::silent();
        run.push(0, Cue::Deck(8));
        run.count_in(0, 400, 8);
        run.slide(4000, Some("12"), "Haj");
        assert_eq!(run.slides(4400)[0], Some(("Haj", 500, 100)));
        // The taps are not for a song that only Presenter names.
        run.slide(5000, Some("foreign"), "Haj");
        assert_eq!(run.slides(5400)[0], Some(("Haj", 400, 100)));
        assert_eq!(run.cues.tempo(), None);
        run.slide(6000, Some("12"), "Haj");
        assert_eq!(run.slides(6400)[0], Some(("Haj", 500, 100)), "it is back");
    }

    #[test]
    fn a_changed_slide_waits_until_its_text_is_prepared() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "Haj");
        run.slide(1000, Some("163"), "not prepared yet");
        assert_eq!(run.slides(1075), [None, Some(("Haj", 1075, 50))]);
        assert_eq!(run.slides(1200), [None, None]);
    }

    #[test]
    fn the_last_slides_of_a_song_do_not_bring_it_back() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "Haj");
        run.push(1000, Cue::Deck(8));
        assert_eq!(run.want(1000), text(None, Some(12)));
        assert_eq!(run.slides(1000), [None, None]);
        run.slide(1100, Some("163"), "Radujme sa!");
        assert_eq!(run.want(1100), text(None, Some(12)));
        run.slide(1200, Some("12"), "");
        run.slide(1300, Some("12"), "Haj");
        assert_eq!(run.slides(1310), [Some(("Haj", 10, 100)), None]);
        // Who stays with the old song shows it again after a while: then it is meant.
        run.push(2000, Cue::Deck(5));
        run.slide(2500, Some("12"), "Radujme sa!");
        assert_eq!(run.want(21_999), text(None, Some(163)));
        assert_eq!(run.want(22_000), text(Some("12"), Some(12)));
        assert_eq!(run.slides(22_010), [Some(("Radujme sa!", 10, 100)), None]);
    }

    #[test]
    fn the_same_song_named_by_the_other_one_changes_nothing() {
        let mut run = Run::silent();
        run.slide(2000, Some("163"), "Haj");
        run.push(2500, Cue::Deck(5));
        run.advance(2499);
        assert_eq!(run.advance(2500), [(Cue::Deck(5), Effect::SameSong)]);
        assert_eq!(run.slides(2500), [Some(("Haj", 500, 100)), None]);
        // Nor does another presentation of it.
        run.slide(3000, Some("163b"), "Haj");
        assert_eq!(run.slides(3010), [Some(("Haj", 10, 100)), None]);
        assert_eq!(run.want(3010), text(Some("163b"), Some(163)));
    }

    #[test]
    fn a_presentation_takes_over_only_with_a_text() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "");
        assert_eq!(run.want(0), Want::Alone, "it is only chosen");
        run.slide(100, Some("163"), "Haj");
        assert_eq!(run.want(100), text(Some("163"), Some(163)));
        run.slide(200, Some("foreign"), "");
        run.slide(300, None, "");
        assert_eq!(run.want(300), text(None, Some(163)));
        // The first slide with a text is not the first slide.
        run.slide(400, Some("foreign"), "");
        run.slide(500, Some("foreign"), "Haj");
        assert_eq!(run.slides(510), [Some(("Haj", 10, 100)), None]);
    }

    #[test]
    fn a_stray_click_during_a_song_changes_nothing() {
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(5_000, Some("163"), "Haj");
        run.push(10_000, main(1));
        for at in [5_000, 9_999, 10_000, 13_999, 30_000, 90_000] {
            assert_eq!(run.want(at), NOTES, "at {at}");
        }
        // The next slide of the wrong song neither.
        run.push(100_000, main(3));
        run.slide(100_100, Some("163"), "Radujme sa!");
        run.push(119_999, second(1));
        assert_eq!(run.want(150_000), NOTES);
        assert_eq!(run.on(150_000, true), [None, Some((0, 30_001, 100))]);
    }

    /// The tracks take turns, and somebody looks for another song in Presenter all the time.
    #[test]
    fn a_whole_song_as_ableton_plays_it_keeps_the_wall() {
        let mut run = Run::new(&[]);
        let phrases = [main(1), second(1), main(3), second(2)];
        for (turn, phrase) in phrases.into_iter().cycle().take(24).enumerate() {
            let at = 1_000 + turn as u64 * 9_000;
            let Cue::Phrase(track, _) = phrase else {
                unreachable!()
            };
            run.push(at, phrase);
            run.push_note(at, to_the_front(track));
            assert_eq!(run.want(at), NOTES, "at {at}");
            let on = run.on(at, true);
            assert!(on[track as usize].is_some(), "at {at}: {on:?}");
            run.slide(at + 4_000, Some("163"), "Haj");
            assert_eq!(run.want(at + 8_999), NOTES, "at {at}");
        }
        // The last phrase came at 208 seconds.
        assert_eq!(run.want(227_999), NOTES);
        assert_eq!(run.want(228_000), text(Some("163"), Some(163)));
    }

    #[test]
    fn presenter_goes_on_by_hand_after_a_song_of_ableton() {
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(12_000, Some("163"), "Haj");
        run.slide(19_000, Some("163"), "Radujme sa!");
        assert_eq!(run.want(19_999), NOTES);
        // It starts when it is on the wall, not when it was clicked.
        assert_eq!(run.want(20_000), text(Some("163"), Some(163)));
        assert_eq!(run.slides(20_013), [Some(("Radujme sa!", 13, 100)), None]);
        // From then on every slide and every song is on at once.
        run.slide(21_000, Some("163"), "Haj");
        assert_eq!(run.slides(21_200), [Some(("Haj", 200, 100)), None]);
        run.slide(22_000, Some("foreign"), "Haj");
        assert_eq!(run.slides(22_010), [Some(("Haj", 10, 100)), None]);
        // After a longer silence nothing waits.
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(20_000, Some("163"), "Haj");
        assert_eq!(run.slides(20_000), [Some(("Haj", 0, 100)), None]);
        // An empty slide takes the wish back.
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(12_000, Some("163"), "Haj");
        run.slide(13_000, Some("163"), "");
        assert_eq!(run.want(60_000), NOTES);
    }

    #[test]
    fn the_next_phrase_of_ableton_wins_the_wall_back() {
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(30_000, Some("163"), "Haj");
        assert_eq!(run.want(30_000), text(Some("163"), Some(163)));
        run.push(31_000, second(1));
        assert_eq!(run.advance(31_000), [(second(1), Effect::Taken)]);
        assert_eq!(run.want(31_000), NOTES);
        assert_eq!(run.on(31_500, true), [None, Some((0, 500, 100))]);
        // The slide is still on in Presenter, but it does not come back by itself.
        assert_eq!(run.want(90_000), NOTES);
        // Another song with phrases that Presenter named goes too.
        run.slide(100_000, Some("901"), "Haj");
        assert_eq!(run.want(100_000), Want::Phrases(901));
        run.push(101_000, main(3));
        assert_eq!(run.on(101_010, true), [Some((1, 10, 100)), None]);
        assert_eq!(run.want(101_010), NOTES);
    }

    #[test]
    fn a_phrase_note_of_a_song_without_phrases_takes_nothing_back() {
        let mut run = Run::silent();
        run.push(0, Cue::Deck(5));
        run.slide(1000, Some("foreign"), "Haj");
        assert_eq!(run.want(1000), text(Some("foreign"), None), "at once");
        run.push(2000, main(1));
        assert_eq!(run.want(2000), text(Some("foreign"), None));
        run.slide(3000, Some("12"), "Haj");
        assert_eq!(run.want(3000), text(Some("12"), Some(12)));
    }

    #[test]
    fn presenter_naming_the_song_that_plays_leaves_its_phrases_on() {
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(500, Some("900"), "Haj");
        assert_eq!(run.on(1000, true)[0], Some((1, 1000, 100)));
        // Another song ends them, and coming back does not start them again.
        run.slide(25_000, Some("163"), "Haj");
        run.slide(26_000, Some("900"), "Haj");
        assert_eq!(run.want(25_999), text(Some("163"), Some(163)));
        assert_eq!(run.on(26_000, true), [None, None]);
        assert_eq!(run.want(26_000), NOTES);
    }

    #[test]
    fn a_presentation_of_another_library_is_never_our_song() {
        let mut run = Run::silent();
        run.slide(0, Some("foreign"), "Haj");
        assert_eq!(run.slides(10), [Some(("Haj", 10, 100)), None]);
        // Two songs without a number are two songs.
        run.slide(100, Some("other"), "Haj");
        assert_eq!(run.want(100), text(Some("other"), None));
        assert_eq!(run.slides(110), [Some(("Haj", 10, 100)), None]);
        run.push(200, Cue::Deck(5));
        assert_eq!(run.advance(200), [(Cue::Deck(5), Effect::Taken)]);
        assert_eq!(run.want(200), text(None, Some(163)));
    }

    #[test]
    fn an_unknown_deck_shows_what_presenter_has() {
        let mut run = Run::silent();
        run.push(0, Cue::Deck(9));
        assert_eq!(run.want(0), Want::Deck(9));
        run.slide(100, Some("foreign"), "Haj");
        assert_eq!(run.want(100), text(Some("foreign"), None));
        run.push(200, Cue::Deck(9));
        assert_eq!(run.want(200), text(Some("foreign"), None));
        assert_eq!(run.slides(210), [Some(("Haj", 110, 100)), None]);
        run.slide(300, None, "");
        assert_eq!(run.want(300), Want::Deck(9));
    }

    impl Run {
        fn tap(&mut self, at: u64, tap: Tap) {
            self.push_input(at, Input::Tap(tap));
        }

        fn source(&mut self, at: u64) -> Option<Source> {
            self.advance(at);
            self.cues.source(&index())
        }
    }

    fn slide_of(number: u16, text: &str) -> Slide {
        Slide {
            presentation: Some(number.to_string()),
            number: Some(number),
            text: text.into(),
            ..Slide::default()
        }
    }

    #[test]
    fn a_tap_starts_a_phrase_as_its_note_does() {
        let mut run = Run::new(&[(0, main(3))]);
        run.tap(1000, Tap::Phrase(Track::Main, 1));
        assert_eq!(run.on(1010, true), [Some((0, 10, 100)), None]);
        assert_eq!(run.cues.phrase(), Some((Track::Main, 1)));
        // It belongs to the song that is on, not to the deck Ableton named last.
        run.slide(30_000, Some("901"), "Haj");
        run.tap(31_000, Tap::Phrase(Track::Second, 2));
        assert_eq!(run.want(31_000), Want::Phrases(901));
        assert_eq!(run.cues.phrase(), Some((Track::Second, 2)));
        // And who taps is playing: a stray click in Presenter waits.
        run.slide(32_000, Some("163"), "Haj");
        assert_eq!(run.want(50_999), Want::Phrases(901));
        assert_eq!(run.want(51_000), text(Some("163"), Some(163)));
        // Without a song that has phrases there is nothing to start.
        run.tap(52_000, Tap::Phrase(Track::Main, 1));
        assert_eq!(run.want(52_000), text(Some("163"), Some(163)));
        assert_eq!(run.cues.phrase(), None);
    }

    #[test]
    fn a_tapped_slide_is_on_until_presenter_goes_on() {
        let mut run = Run::silent();
        run.tap(0, Tap::Slide(slide_of(163, "Haj")));
        assert_eq!(run.want(0), Want::Alone, "no song is on");
        assert_eq!(run.cues.slide(), None);
        run.push(100, Cue::Deck(5));
        run.tap(1000, Tap::Slide(slide_of(163, "Haj")));
        assert_eq!(run.want(1000), text(Some("163"), Some(163)));
        run.tap(2000, Tap::Slide(slide_of(163, "Radujme sa!")));
        let both = [Some(("Radujme sa!", 75, 100)), Some(("Haj", 1075, 50))];
        assert_eq!(run.slides(2075), both);
        run.slide(3000, Some("163"), "Veseľme sa!");
        assert_eq!(run.slides(3200), [Some(("Veseľme sa!", 200, 100)), None]);
    }

    #[test]
    fn the_operator_can_change_the_source_until_the_next_song() {
        use Source::{Notes, Presenter};
        let mut run = Run::silent();
        assert_eq!(run.source(0), None);
        run.push(0, Cue::Deck(6));
        run.push(10, main(3));
        run.slide(500, Some("900"), "Haj");
        assert_eq!(run.source(500), Some(Notes));
        run.tap(1000, Tap::Source(Presenter));
        assert_eq!(run.source(1000), Some(Presenter));
        // The text comes now and not in the middle of its motion.
        assert_eq!(run.slides(1010), [Some(("Haj", 10, 100)), None]);
        run.tap(1100, Tap::Source(Presenter));
        assert_eq!(run.slides(1110), [Some(("Haj", 110, 100)), None], "once");
        // Notes go on underneath, and nobody else takes the song over.
        run.push(1500, main(1));
        run.push(1600, Cue::Deck(6));
        run.slide(1700, Some("163"), "Haj");
        assert_eq!(run.want(1800), text(Some("900"), Some(900)));
        run.slide(1900, Some("900"), "Radujme sa!");
        assert_eq!(run.slides(2100), [Some(("Radujme sa!", 200, 100)), None]);
        // Back: the phrase is where the band is.
        run.tap(3000, Tap::Source(Notes));
        assert_eq!(run.want(3000), NOTES);
        assert_eq!(run.on(3000, true), [Some((0, 1500, 100)), None]);
        // The next song begins as it was prepared.
        run.tap(4000, Tap::Source(Presenter));
        run.push(5000, Cue::Deck(7));
        assert_eq!(run.source(5000), Some(Notes));
        // A song without phrases has no other source.
        run.push(6000, Cue::Deck(5));
        run.tap(6100, Tap::Source(Notes));
        assert_eq!(run.source(6100), Some(Presenter));
        run.push(6200, Cue::Deck(6));
        assert_eq!(run.source(6200), Some(Notes));
    }

    #[test]
    fn a_text_that_was_turned_off_leaves_and_the_next_one_comes_only_when_it_is_on_again() {
        let mut run = Run::new(&[(0, main(3))]);
        run.tap(1000, Tap::Hide(true));
        assert_eq!(run.on(1075, true), [Some((1, 1075, 50)), None]);
        assert!(run.cues.hidden());
        assert_eq!(run.on(1150, true), [None, None]);
        run.push(2000, main(1));
        assert_eq!(run.on(2000, true), [None, None]);
        assert_eq!(run.on(2075, true), [None, None]);
        assert_eq!(
            run.cues.phrase(),
            Some((Track::Main, 1)),
            "where the band is"
        );
        run.tap(3000, Tap::Hide(false));
        assert_eq!(run.on(3000, true), [None, None], "not in the middle");
        run.push(4000, second(1));
        assert_eq!(run.on(4010, true), [None, Some((0, 10, 100))]);
        // Turned off twice, it leaves once; also when another song comes meanwhile.
        run.tap(5000, Tap::Hide(true));
        run.tap(5075, Tap::Hide(true));
        assert_eq!(run.on(5075, true), [None, Some((0, 1075, 50))]);
        run.push(6000, Cue::Deck(5));
        run.slide(6100, Some("163"), "Haj");
        assert_eq!(run.slides(6175), [None, None]);
        // The slide that is on does not appear by itself, the next one does.
        run.tap(7000, Tap::Hide(false));
        assert_eq!(run.slides(7010), [None, None]);
        run.slide(8000, Some("163"), "Radujme sa!");
        assert_eq!(run.slides(8010), [Some(("Radujme sa!", 10, 100)), None]);
        run.tap(9000, Tap::Hide(true));
        assert_eq!(run.slides(9075), [Some(("Radujme sa!", 1075, 50)), None]);
        // The way out goes on when the next slide comes into it.
        run.slide(9100, Some("163"), "Haj");
        assert_eq!(run.slides(9120), [None, Some(("Radujme sa!", 1120, 20))]);
    }

    #[test]
    fn what_is_tapped_is_seen_also_when_the_text_was_off() {
        let mut run = Run::new(&[(0, main(3))]);
        run.tap(1000, Tap::Hide(true));
        run.tap(2000, Tap::Phrase(Track::Main, 1));
        assert_eq!(run.on(2010, true), [Some((0, 10, 100)), None]);
        assert!(!run.cues.hidden());
        run.push(3000, Cue::Deck(5));
        run.tap(3000, Tap::Hide(true));
        run.tap(4000, Tap::Slide(slide_of(163, "Haj")));
        assert_eq!(run.slides(4010), [Some(("Haj", 10, 100)), None]);
    }

    #[test]
    fn a_slide_that_leaves_is_drawn_as_one_that_leaves() {
        let mut run = Run::silent();
        run.push(0, Cue::Deck(5));
        run.slide(100, Some("163"), "a");
        run.slide(1000, Some("163"), "b");
        let want = run.want(1075);
        let stage = |ms| run.cues.stage(&want, &song("centre"), run.start + MS(ms));
        assert_eq!(stage(1075).map(|on| on.unwrap().leaving), [None, Some(0.5)]);
    }

    #[test]
    fn a_presentation_chosen_after_the_note_does_not_wait_for_the_old_one() {
        let mut run = Run::silent();
        run.slide(0, Some("163"), "Haj");
        // A song without phrases. What is left of the one before must not take it over.
        run.push(1000, Cue::Deck(8));
        assert_eq!(run.want(1000), text(None, Some(12)));
        // Another presentation: somebody has chosen it now.
        run.slide(2000, Some("foreign"), "Haj");
        assert_eq!(run.want(2000), text(Some("foreign"), None));
    }

    #[test]
    fn a_slide_of_a_recording_is_known_by_its_text_and_its_song() {
        let slide = |number: Option<u16>, presentation: Option<&str>, id: Option<&str>| Slide {
            presentation: presentation.map(String::from),
            number,
            id: id.map(String::from),
            text: "Haj".into(),
            ..Slide::default()
        };
        let now = |number, presentation| slide(number, presentation, Some("1"));
        for (told, slide, again) in [
            (
                slide(Some(163), None, None),
                now(Some(163), Some("p")),
                true,
            ),
            (
                slide(Some(163), None, None),
                now(Some(54), Some("p")),
                false,
            ),
            (slide(None, Some("p"), None), now(None, Some("p")), true),
            (slide(None, Some("p"), None), now(None, Some("q")), false),
            // It is the same slide shown again, not a recording.
            (now(Some(163), Some("p")), now(Some(163), Some("p")), false),
        ] {
            assert_eq!(is_told_again(&told, &slide), again, "{told:?} {slide:?}");
        }
    }

    #[test]
    fn a_slide_that_waits_for_the_band_does_not_come_while_the_text_is_off() {
        let mut run = Run::new(&[(0, main(3))]);
        run.slide(12_000, Some("163"), "Haj");
        run.tap(13_000, Tap::Hide(true));
        assert_eq!(run.want(20_000), text(Some("163"), Some(163)));
        assert_eq!(run.slides(20_010), [None, None]);
        run.tap(21_000, Tap::Hide(false));
        run.slide(22_000, Some("163"), "Radujme sa!");
        assert_eq!(run.slides(22_200), [Some(("Radujme sa!", 200, 100)), None]);
    }

    #[test]
    fn black_stays_until_it_is_taken_back() {
        let mut run = Run::new(&[(0, main(3))]);
        run.tap(100, Tap::Black(true));
        run.advance(99);
        assert!(!run.cues.black());
        run.push(200, Cue::Deck(7));
        run.advance(5000);
        assert!(run.cues.black());
        run.tap(6000, Tap::Black(false));
        run.advance(6000);
        assert!(!run.cues.black());
    }
}
