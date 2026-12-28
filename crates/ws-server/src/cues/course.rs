//! A song with a course is led by its place in AbleSet: what stands in the course at a beat begins
//! when the place gets there. Where the band jumps, what stands there in the course is on at once.

use super::{Begun, Cue, Cues, Due, LATE, Named, place_at};
use crate::behind::Behind;
use crate::library::Index;
use crate::tempo::Tempo;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ws_model::{Course, Step, Track, begun};
use ws_rig::ableset::Place;

/// The place goes on when it is told anew this close to where it was awaited, in beats. AbleSet
/// is asked four times a second, and each answer is a little late.
const GOES_ON: f64 = 1.0;

/// Up to where the course of a song was played, and what the song said then.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Led {
    song: u16,
    beat: f64,
    course: Arc<Course>,
}

impl Cues {
    /// A song that AbleSet plays from its beginning on, with beat 0 at `zero`, for whoever wants
    /// to see any place of it. Nothing leads it but its course.
    pub fn along(song: u16, bpm: f64, zero: Instant, index: &Index) -> Cues {
        let mut cues = Cues::default();
        cues.take(Cue::Deck(song), zero, index);
        cues.tempo = Some(Tempo { bpm });
        let beat = 0.0;
        cues.move_to(Some(Place { song, beat, bpm }), zero);
        cues
    }

    /// The course of the song that Ableton plays, with the place that leads it. Without a place
    /// the notes lead.
    fn course<'a>(&self, index: &'a Index) -> Option<(&'a Arc<Course>, Place, Instant)> {
        let (place, told) = self.place?;
        let song = index.song_in(self.deck?)?;
        let course = &index.songs.get(&song)?.course;
        (place.song == song && !course.is_empty()).then_some((course, place, told))
    }

    /// Whether a note for this does nothing, because the course says when it begins.
    pub(super) fn is_in_course(&self, cue: Cue, index: &Index) -> bool {
        self.course(index).is_some_and(|(course, ..)| match cue {
            Cue::Deck(_) => false,
            Cue::Phrase(..) => course.has_texts(),
            Cue::Background(_) => !course.background.is_empty(),
        })
    }

    /// Whether the course of this song leads it, or did so up to where AbleSet stopped.
    pub(super) fn is_led(&self, song: u16) -> bool {
        self.led.as_ref().is_some_and(|led| led.song == song)
    }

    /// AbleSet does not play, and Presenter has another slide: whoever leads a song by slides goes
    /// on with them.
    pub(super) fn leave_to_slides(&mut self, index: &Index) {
        let led = self.led.as_ref().map(|led| led.song);
        if self.place.is_none() && led.is_some_and(|song| !index.has_phrases(song)) {
            self.led = None;
        }
    }

    /// Ableton plays the note with the name of a song only at its beginning. AbleSet knows the song
    /// everywhere, so where one begins in its middle it is named here. The same song is named once:
    /// what Ableton says after that counts.
    pub(super) fn name_by_place(
        &mut self,
        place: &Place,
        at: Instant,
        index: &Index,
    ) -> Option<Due> {
        let is_new = self.place.is_none_or(|(known, _)| known.song != place.song);
        let named = self.deck.and_then(|deck| index.song_in(deck));
        if !is_new || named == Some(place.song) || !index.songs.contains_key(&place.song) {
            return None;
        }
        let deck = Cue::Deck(index.decks.deck(place.song)?);
        self.take(deck, at, index);
        // The notes of its beginning were not heard either.
        self.begin_behind(&Named::Deck(self.deck?), false, index);
        Some(Due::Step(at, deck))
    }

    /// AbleSet tells a place. Is it another one than where the song would be by now, everything
    /// that stands there in the course has to be found anew.
    pub(super) fn look_for_jump(&mut self, place: Place, at: Instant) {
        let awaited = match self.place {
            Some(known) => Some(place_at(known, at)).filter(|on| on.song == place.song),
            // It goes on after a stop.
            None => {
                let led = self.led.as_ref().filter(|led| led.song == place.song);
                led.map(|led| Place {
                    beat: led.beat,
                    ..place
                })
            }
        };
        if awaited.is_none_or(|awaited| (awaited.beat - place.beat).abs() >= GOES_ON) {
            self.led = None;
        }
    }

    /// AbleSet has stopped. It did so a moment ago, and what has begun since then only because the
    /// song would have gone on is taken back.
    pub(super) fn stop(&mut self, at: Instant, index: &Index) -> Vec<(Instant, Cue)> {
        let Some((course, place, told)) = self.course(index) else {
            return Vec::new();
        };
        let sure = at.checked_sub(LATE).unwrap_or(told);
        let [sure_beat, beat] = [sure, at].map(|at| place_at((place, told), at).beat);
        let mut steps = [&course.background, &course.main, &course.second].into_iter();
        if !steps.any(|steps| begun(steps, sure_beat) < begun(steps, beat)) {
            return Vec::new();
        }
        self.led = None;
        self.lead(sure, index)
    }

    /// When the course begins something next, if AbleSet goes on as it does.
    pub fn next_step(&self, index: &Index) -> Option<Instant> {
        let (course, place, told) = self.course(index)?;
        if place.bpm <= 0.0 {
            return None;
        }
        let led = self.led.as_ref().filter(|led| led.song == place.song)?;
        let steps = [&course.background, &course.main, &course.second].into_iter();
        let next = steps.filter_map(|steps| steps.get(begun(steps, led.beat)));
        let next = next.map(|step| step.beat).min_by(f64::total_cmp)?;
        Some(moment(next, place, told))
    }

    /// Begins what the course has up to `now`, and returns it with the moment it began.
    pub(super) fn lead(&mut self, now: Instant, index: &Index) -> Vec<(Instant, Cue)> {
        let Some((course, place, told)) = self.course(index) else {
            // While AbleSet is stopped it stays where it was.
            if self.place.is_some() {
                self.led = None;
            }
            return Vec::new();
        };
        let song = place.song;
        let beat = place_at((place, told), now).beat;
        let led = self.led.as_ref().filter(|led| led.song == song);
        let mut before = led.map(|led| led.beat);
        // Presenter can have the wall meanwhile. Then the song waits for its next text, and with
        // that one all comes back that stands there.
        let deck = self.deck.map(Named::Deck);
        let is_away = deck
            .zip(self.song.as_ref())
            .is_none_or(|(deck, on)| !on.is(&deck, index));
        let comes_back = before.is_some_and(|before| {
            let mut texts = [&course.main, &course.second].into_iter();
            is_away && texts.any(|steps| begun(steps, before) < begun(steps, beat))
        });
        // Somebody saved the song while it plays: what stands there now can be something else.
        let is_changed = !is_away && led.is_some_and(|led| led.course != *course);
        if comes_back || is_changed {
            before = None;
        }
        if before.is_some_and(|before| beat <= before) {
            return Vec::new();
        }
        let new = |step: &&Step| before.is_none_or(|before| before < step.beat);
        let cues = |steps: &[Step], cue: fn(u16) -> Cue| {
            let begun = steps[..begun(steps, beat)].iter().filter(new);
            let begun = begun.map(|step| (moment(step.beat, place, told), *step, cue(step.number)));
            begun.collect::<Vec<_>>()
        };
        let mut steps = cues(&course.background, Cue::Background);
        steps.extend(cues(&course.main, |number| {
            Cue::Phrase(Track::Main, number)
        }));
        steps.extend(cues(&course.second, |number| {
            Cue::Phrase(Track::Second, number)
        }));
        steps.sort_by(|(_, a, _), (_, b, _)| a.beat.total_cmp(&b.beat));

        // After a jump everything up to there is gone through again: whether a phrase is still on
        // depends on those after it.
        let mut known = Vec::new();
        if before.is_none() && course.has_texts() {
            known = std::mem::take(&mut self.begun);
            self.phrase = None;
        }
        let mut began = Vec::new();
        for (place_in, (at, step, cue)) in steps.iter().enumerate() {
            let is_last = |other: &(Instant, Step, Cue)| lane(other.2) != lane(*cue);
            let is_last = steps[place_in + 1..].iter().all(is_last);
            let mut at = *at;
            match *cue {
                Cue::Phrase(track, number) => {
                    // The song is played: whatever else is on goes, as with a note.
                    if let Some(deck) = self.deck {
                        self.name(Named::Deck(deck), index);
                    }
                    (self.noted, self.claim) = (Some(now), None);
                    // A note can have begun it before AbleSet said where it is.
                    let its = |on: &&Begun| (on.track, on.number) == (track, number);
                    let on = known
                        .iter()
                        .rfind(its)
                        .filter(|on| apart(on.at, at) <= LATE);
                    if let Some(on) = on.filter(|_| is_last) {
                        at = on.at;
                    }
                    let place = Place {
                        beat: step.beat,
                        ..place
                    };
                    self.begin_at(track, number, at, Some(place), true);
                    if on.is_some() {
                        continue;
                    }
                }
                Cue::Background(_) if !is_last => continue,
                Cue::Background(number) => {
                    // What gets calm is the one before.
                    let mut to_here = steps[..=place_in].iter().rev();
                    let on = to_here.find_map(|(.., cue)| match *cue {
                        Cue::Background(number) if number > 0 => Some(Behind { song, number }),
                        _ => None,
                    });
                    let (on, calm) = (on.or(self.behind), number == 0);
                    self.stands = None;
                    let is_new = on.is_some_and(|on| self.hang(on));
                    if !is_new && calm == self.calm {
                        continue;
                    }
                    self.calm = calm;
                    // The band begins here, or has jumped here.
                    self.at_once = before.is_none() || is_new && self.at_once;
                }
                Cue::Deck(_) => {}
            }
            // What was over before the jump nobody has seen.
            if before.is_some() || is_last {
                began.push((at, *cue));
            }
        }
        let course = course.clone();
        self.led = Some(Led { song, beat, course });
        began
    }
}

/// What takes the place of what.
fn lane(cue: Cue) -> Option<Track> {
    match cue {
        Cue::Phrase(track, _) => Some(track),
        _ => None,
    }
}

fn apart(one: Instant, other: Instant) -> Duration {
    let later = one.saturating_duration_since(other);
    later.max(other.saturating_duration_since(one))
}

/// When the song was or will be at this beat, as it goes on from the place that was told.
fn moment(beat: f64, place: Place, told: Instant) -> Instant {
    if place.bpm <= 0.0 {
        return told;
    }
    let seconds = (beat - place.beat) * 60.0 / place.bpm;
    let apart = Duration::try_from_secs_f64(seconds.abs()).unwrap_or_default();
    if seconds.is_sign_negative() {
        told.checked_sub(apart).unwrap_or(told)
    } else {
        told + apart
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::{Effect, Want, What};
    use crate::decks::Decks;
    use crate::input::{Arrived, Input, Tap};
    use crate::library::{InFile, Key};
    use std::sync::Arc;
    use ws_api::Source;
    use ws_model::{Colours, Song};
    use ws_rig::presenter::Slide;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    /// 120 beats a minute: a beat is half a second. The course has no step before beat 2.
    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
        [[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 3\ntext = \"b\"\n\
        [[second]]\nnumber = 1\ntext = \"c\"\n\
        [[background]]\nnumber = 1\nloops = [{ live = \"waves\" }]\n\
        [[background]]\nnumber = 2\nloops = [{ live = \"rays\" }]\n";
    const COURSE: &str = "[course]\nmain = [[2, 1], [10, 3], [18, 0], [40, 1]]\n\
        second = [[6, 1]]\nbackground = [[0, 1], [10, 2]]\n";

    struct Run {
        song: Song,
        index: Index,
        start: Instant,
        cues: Cues,
    }

    fn main(number: u16) -> Cue {
        Cue::Phrase(Track::Main, number)
    }

    fn second(number: u16) -> Cue {
        Cue::Phrase(Track::Second, number)
    }

    impl Run {
        /// Song 900 in deck 6 was named by its note; 901 is in deck 7.
        fn new(course: &str) -> Run {
            let song = Song::from_toml(&format!("{SONG}{course}")).unwrap();
            let file = |number: u16, course: Course| {
                let key = Key::File(number.to_string().into());
                let file = InFile {
                    key,
                    has_phrases: true,
                    backgrounds: song.background.clone().into(),
                    course: Arc::new(course),
                    colours: Colours::default(),
                };
                (number, file)
            };
            let songs = [file(900, song.course.clone()), file(901, Course::default())];
            let index = Index {
                decks: Decks::parse("6 = 900\n7 = 901\n8 = 12").unwrap(),
                songs: songs.into(),
                ..Index::default()
            };
            let mut run = Run {
                song,
                index,
                // Far enough from the first moment of the clock to look back.
                start: Instant::now() + Duration::from_secs(100),
                cues: Cues::default(),
            };
            run.note(0, Cue::Deck(6));
            run
        }

        fn push(&mut self, at: u64, input: Input) {
            let at = self.start + MS(at);
            self.cues.push(Arrived { at, input });
        }

        fn note(&mut self, at: u64, cue: Cue) {
            self.push(at, Input::Note(cue.note().unwrap()));
        }

        /// Two beats a second.
        fn place(&mut self, at: u64, song: u16, beat: f64) {
            let bpm = 120.0;
            self.push(at, Input::Place(Some(Place { song, beat, bpm })));
        }

        /// What the course began up to this moment, with the millisecond of each.
        fn steps(&mut self, at: u64) -> Vec<(u64, Cue)> {
            let due = self.cues.advance(self.start + MS(at), &self.index);
            let steps = due.into_iter().filter_map(|due| match due {
                Due::Step(at, cue) => Some(((at - self.start).as_millis() as u64, cue)),
                _ => None,
            });
            steps.collect()
        }

        /// What became of the notes up to this moment.
        fn effects(&mut self, at: u64) -> Vec<Effect> {
            let due = self.cues.advance(self.start + MS(at), &self.index);
            let effects = due.into_iter().filter_map(|due| match due {
                Due::Cue(_, _, effect) => Some(effect),
                _ => None,
            });
            effects.collect()
        }

        /// The texts that are on and since how many milliseconds.
        fn on(&mut self, at: u64) -> [Option<(&'static str, u64)>; 2] {
            let now = self.start + MS(at);
            self.cues.advance(now, &self.index);
            let want = self.cues.want(&self.index);
            let stage = self.cues.stage(&want, &self.song, now);
            let of = |texts: [&'static str; 2], on: Option<ws_model::Playing>| {
                let on = on.filter(|on| on.strength == 1.0)?;
                Some((texts[on.phrase], (on.seconds * 1000.0).round() as u64))
            };
            let [main, second] = stage;
            [of(["a", "b"], main), of(["c", ""], second)]
        }

        fn behind(&self) -> Option<u16> {
            self.cues.behind().map(|behind| behind.number)
        }

        /// The same song, whose texts the slides of Presenter start where its course does not.
        fn by_slides(course: &str) -> Run {
            let mut run = Run::new(course);
            run.index.songs.get_mut(&900).unwrap().has_phrases = false;
            run
        }

        fn slide(&mut self, at: u64, number: u16, text: &str) {
            let slide = Slide {
                presentation: Some(number.to_string()),
                number: Some(number),
                text: text.into(),
                ..Slide::default()
            };
            self.push(at, Input::Slide(slide));
        }

        /// Whose texts are on, of which song.
        fn source(&mut self, at: u64) -> (Option<Source>, Option<u16>) {
            self.steps(at);
            let number = match self.cues.want(&self.index) {
                Want::Phrases(number) => Some(number),
                Want::Text { number, .. } => number,
                _ => None,
            };
            (self.cues.source(&self.index), number)
        }

        /// Somebody saves the song with another course while it is on.
        fn save(&mut self, course: &str) {
            let song = Song::from_toml(&format!("{SONG}{course}")).unwrap();
            let file = self.index.songs.get_mut(&900).unwrap();
            file.course = Arc::new(song.course);
        }
    }

    #[test]
    fn the_place_begins_what_stands_in_the_course() {
        let mut run = Run::new(COURSE);
        assert_eq!(run.steps(10), [], "nobody knows where AbleSet is");
        run.place(1_000, 900, 0.0);
        assert_eq!(run.steps(1_990), [], "its first background is on already");
        assert_eq!((run.behind(), run.on(1_990)), (Some(1), [None, None]));
        assert_eq!(run.steps(2_100), [(2_000, main(1))]);
        assert_eq!(run.on(2_500), [Some(("a", 500)), None]);
        assert_eq!(run.steps(3_999), []);
        assert_eq!(run.steps(4_000), [(4_000, second(1))]);
        assert_eq!(run.steps(4_010), [], "once");
        assert_eq!(run.on(5_999), [None, Some(("c", 1_999))]);
        let both = [(6_000, Cue::Background(2)), (6_000, main(3))];
        assert_eq!(run.steps(6_010), both);
        assert_eq!(
            (run.behind(), run.on(9_000)),
            (Some(2), [Some(("b", 3_000)), None])
        );
        assert_eq!(run.steps(10_100), [(10_000, main(0))]);
        assert_eq!(run.on(20_000), [None, None], "0 takes it away");
        assert_eq!(run.steps(21_000), [(21_000, main(1))]);
    }

    /// Background 1 from the beginning, calm from beat 20 on; two beats are a second.
    const CALM: &str = "[course]\nmain = [[2, 1]]\nbackground = [[0, 1], [20, 0]]\n";

    impl Run {
        fn is_calm(&mut self, at: u64) -> bool {
            self.steps(at);
            self.cues.is_calm(self.start + MS(at))
        }
    }

    #[test]
    fn the_background_gets_calm_where_the_course_says_so() {
        let mut run = Run::new(CALM);
        run.place(1_000, 900, 0.0);
        assert!(!run.is_calm(10_990));
        assert_eq!(run.steps(11_010), [(11_000, Cue::Background(0))]);
        assert_eq!((run.is_calm(11_010), run.behind()), (true, Some(1)));
        assert_eq!(run.steps(12_000), [], "once");
        // Back to the chorus, and from there to the end again.
        run.place(13_000, 900, 4.0);
        let back = [(11_000, Cue::Background(1)), (12_000, main(1))];
        assert_eq!(run.steps(13_010), back);
        assert!(!run.is_calm(13_010));
        assert!(run.is_calm(21_010));
        // Nobody has seen the background that is calm there, because the service began just now.
        let mut run = Run::new(CALM);
        run.place(1_000, 900, 30.0);
        assert!(run.is_calm(1_010));
        assert_eq!(run.behind(), Some(1));
    }

    #[test]
    fn a_calm_background_wakes_with_the_next_one() {
        let mut run = Run::new(CALM);
        run.place(1_000, 900, 20.0);
        assert!(run.is_calm(1_010));
        // The next song has none in its course, so the notes lead.
        run.note(2_000, Cue::Deck(7));
        run.place(2_000, 901, 0.0);
        assert!(run.is_calm(2_010), "it has not asked for one yet");
        run.note(3_000, Cue::Background(1));
        assert!(!run.is_calm(3_010));
        // This one has, so it is there from the first beat on.
        run.push(9_000, Input::Place(None));
        assert!(run.is_calm(20_000));
        run.note(20_000, Cue::Deck(6));
        run.place(20_000, 900, 0.0);
        assert!(!run.is_calm(20_010));
        assert_eq!(run.behind(), Some(1));
    }

    /// The owner on 27.12.2026: up to two seconds after the start of a song is late.
    #[test]
    fn a_song_begins_with_the_first_background_of_its_course_at_once() {
        let mut run = Run::new(COURSE);
        run.steps(0);
        assert_eq!(run.behind(), Some(1), "with the note of its name");
        assert!(run.cues.comes_at_once());
        run.place(200, 900, 0.4);
        run.steps(4_900);
        assert_eq!((run.behind(), run.cues.comes_at_once()), (Some(1), true));
        run.steps(5_100);
        assert_eq!((run.behind(), run.cues.comes_at_once()), (Some(2), false));
        // It jumps within that one.
        run.place(5_200, 900, 12.0);
        run.steps(5_200);
        assert_eq!((run.behind(), run.cues.comes_at_once()), (Some(2), false));
        // The band begins the song anew.
        run.place(6_000, 900, 0.0);
        run.steps(6_000);
        assert_eq!((run.behind(), run.cues.comes_at_once()), (Some(1), true));

        // These say nothing about their first beats. What was behind the song before is not theirs.
        for (course, its) in [("[[4, 2]]", 2), ("[[0, 0], [4, 2]]", 2), ("[[12, 0]]", 1)] {
            let mut run = Run::new(&format!("[course]\nbackground = {course}\n"));
            run.steps(0);
            let on = (run.behind(), run.cues.comes_at_once());
            assert_eq!(on, (Some(its), true), "{course}");
            run.place(100, 900, 0.0);
            assert_eq!(run.is_calm(200), course.starts_with("[[0, 0]"), "{course}");
            assert_eq!(run.behind(), Some(its), "{course}");
        }
    }

    #[test]
    fn what_was_calm_within_a_song_comes_back_slowly() {
        let mut run = Run::new("[course]\nbackground = [[0, 1], [4, 0], [8, 1]]\n");
        run.place(0, 900, 0.0);
        assert!(!run.is_calm(1_900) && run.cues.comes_at_once());
        assert!(run.is_calm(2_100));
        assert!(!run.is_calm(4_100) && !run.cues.comes_at_once());
        // The band jumps out of it.
        run.place(5_000, 900, 5.0);
        assert!(run.is_calm(5_000));
        run.place(5_100, 900, 0.0);
        assert!(!run.is_calm(5_100) && run.cues.comes_at_once());
    }

    /// Ableton plays the note with the name of a song at its beginning only. Who begins in the
    /// middle, at a rehearsal or after wall-songs has started, hears none.
    #[test]
    fn a_song_that_begins_in_its_middle_is_named_by_its_place() {
        let course =
            "[course]\nmain = [[2, 1], [10, 3]]\nbackground = [[0, 1], [10, 2], [20, 0]]\n";
        let mut run = Run::new(course);
        run.cues = Cues::default();
        run.place(0, 900, 12.0);
        assert_eq!(run.on(100), [Some(("b", 1_100)), None]);
        assert_eq!(run.behind(), Some(2));
        assert!(run.is_calm(4_100), "at beat 20");

        // Another song was on before.
        let mut run = Run::new(course);
        run.note(0, Cue::Deck(7));
        run.place(1_000, 901, 0.0);
        assert_eq!(run.behind(), None);
        run.push(5_000, Input::Place(None));
        run.place(6_000, 900, 12.0);
        assert_eq!(run.source(6_100), (Some(Source::Notes), Some(900)));
        assert_eq!(run.behind(), Some(2));
        // What Ableton names after that counts.
        run.note(7_000, Cue::Deck(7));
        run.place(7_100, 900, 14.2);
        assert_eq!(run.source(7_200), (Some(Source::Notes), Some(901)));
        // One without a file is another song as well: its texts are in Presenter.
        run.place(7_500, 12, 30.0);
        assert_eq!(run.source(7_600), (Some(Source::Presenter), Some(12)));
        run.note(7_700, Cue::Deck(7));
        // A song that no note can ask for is not named.
        run.place(8_000, 903, 0.0);
        assert_eq!(run.source(8_100), (Some(Source::Notes), Some(901)));
    }

    #[test]
    fn a_long_look_ahead_finds_every_step_at_its_moment() {
        let mut run = Run::new(COURSE);
        run.place(1_000, 900, 0.0);
        run.steps(1_100);
        // Nothing is asked for eight seconds; a recorded run goes like that from note to note.
        let steps = [
            (2_000, main(1)),
            (4_000, second(1)),
            (6_000, Cue::Background(2)),
            (6_000, main(3)),
        ];
        assert_eq!(run.steps(9_000), steps);
        assert_eq!(run.on(9_000), [Some(("b", 3_000)), None]);
    }

    #[test]
    fn notes_do_nothing_where_the_course_leads_and_lead_where_it_does_not() {
        use Effect::*;
        let mut run = Run::new(COURSE);
        run.note(100, main(3));
        run.note(100, Cue::Background(2));
        assert_eq!(run.effects(200), [Taken, Taken, Taken], "without a place");
        run.place(1_000, 900, 3.0);
        run.note(1_100, main(3));
        run.note(1_100, second(1));
        run.note(1_100, Cue::Background(2));
        assert_eq!(run.effects(1_200), [InCourse, InCourse, InCourse]);
        assert_eq!(run.on(1_200), [Some(("a", 700)), None]);
        assert_eq!(run.behind(), Some(1));
        // AbleSet cannot be asked any more, or plays a song that is not here.
        run.push(2_000, Input::Place(None));
        run.note(2_100, main(3));
        run.place(3_000, 903, 3.0);
        run.note(3_100, main(1));
        assert_eq!(run.effects(3_200), [Taken, Taken]);
        assert_eq!(run.on(3_200), [Some(("a", 100)), None]);
        // The next song has no course.
        run.note(4_000, Cue::Deck(7));
        run.note(4_100, main(3));
        assert_eq!(run.effects(4_200), [Taken, Taken]);
    }

    #[test]
    fn a_course_of_backgrounds_alone_leaves_the_texts_to_the_notes() {
        use Effect::*;
        let mut run = Run::new("[course]\nbackground = [[0, 1], [10, 2]]\n");
        run.place(0, 900, 0.0);
        run.note(500, main(3));
        run.note(600, Cue::Background(2));
        assert_eq!(run.effects(700), [Taken, Taken, InCourse]);
        assert_eq!(
            (run.behind(), run.on(700)),
            (Some(1), [Some(("b", 200)), None])
        );
        assert_eq!(run.steps(5_100), [(5_000, Cue::Background(2))]);
        let mut run = Run::new("[course]\nsecond = [[1, 1]]\n");
        run.place(0, 900, 0.0);
        run.note(100, main(3));
        run.note(200, Cue::Background(2));
        assert_eq!(run.effects(300), [Taken, InCourse, Taken]);
        assert_eq!((run.behind(), run.on(300)), (Some(2), [None, None]));
    }

    const SLIDES: (Option<Source>, Option<u16>) = (Some(Source::Presenter), Some(900));
    const PHRASES: (Option<Source>, Option<u16>) = (Some(Source::Notes), Some(900));

    #[test]
    fn the_course_leads_a_song_of_slides_while_ableset_plays_it() {
        let mut run = Run::by_slides(COURSE);
        run.slide(100, 900, "x");
        assert_eq!(run.source(200), SLIDES, "nobody knows where AbleSet is");
        assert!(!run.cues.has_phrases(&run.index));
        run.place(1_000, 900, 0.0);
        assert_eq!(run.source(1_100), PHRASES);
        assert!(run.cues.has_phrases(&run.index));
        assert_eq!(run.on(2_500), [Some(("a", 500)), None]);
        // Another slide of it does nothing now, not even to what the operator has tapped, and one
        // of another song waits.
        run.push(2_550, Input::Tap(Tap::Phrase(Track::Main, 3)));
        run.slide(2_600, 900, "y");
        assert_eq!(run.source(2_700), PHRASES);
        assert_eq!(run.on(2_900), [Some(("b", 350)), None]);
        run.slide(3_000, 901, "z");
        assert_eq!(run.source(3_100), PHRASES);
        run.slide(3_200, 900, "x");
        assert_eq!(run.on(5_000), [None, Some(("c", 1_000))]);
        // AbleSet stops, and the text stays until Presenter has another one.
        run.push(5_100, Input::Place(None));
        assert_eq!(run.source(5_200), PHRASES);
        assert_eq!(run.on(5_300), [None, Some(("c", 1_300))]);
        run.slide(6_000, 900, "y");
        assert_eq!(run.source(6_100), SLIDES);
        // It plays again, and all that stands there is on.
        run.place(7_000, 900, 12.0);
        assert_eq!(run.source(7_100), PHRASES);
        assert_eq!(run.on(7_100), [Some(("b", 1_100)), None]);
        // The next song has no course.
        run.note(8_000, Cue::Deck(7));
        run.place(8_100, 901, 0.0);
        assert_eq!(run.source(8_200).1, Some(901));
    }

    #[test]
    fn the_slides_lead_where_the_course_has_no_texts_or_another_song_plays() {
        let mut run = Run::by_slides("[course]\nbackground = [[0, 1], [10, 2]]\n");
        run.place(0, 900, 0.0);
        run.slide(100, 900, "x");
        assert_eq!(run.source(5_100), SLIDES);
        assert_eq!(run.behind(), Some(2), "its backgrounds go by the place");
        let mut run = Run::by_slides(COURSE);
        run.place(0, 903, 4.0);
        assert_eq!(run.source(100), SLIDES);
    }

    #[test]
    fn a_slide_after_a_stop_changes_nothing_in_a_song_of_notes() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 2.0);
        run.steps(100);
        run.push(1_000, Input::Place(None));
        run.slide(1_100, 900, "x");
        assert_eq!(run.source(1_200), PHRASES);
        assert_eq!(run.on(1_200), [Some(("a", 1_200)), None]);
        // It goes on from where it was, which is no jump: nothing begins anew.
        run.place(1_300, 900, 4.0);
        assert_eq!(run.steps(1_400), []);
    }

    #[test]
    fn where_the_band_jumps_the_course_is_found_again() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        assert_eq!(run.on(6_000), [Some(("b", 1_000)), None]);
        // Back to beat 7: phrase 1 of the second track began half a second earlier.
        run.place(6_300, 900, 7.0);
        let found = [
            (1_300, Cue::Background(1)),
            (3_800, main(1)),
            (5_800, second(1)),
        ];
        let steps = run.steps(6_310);
        assert_eq!(steps.len(), 3, "{steps:?}");
        for ((_, cue), (_, wanted)) in steps.iter().zip(found) {
            assert_eq!(*cue, wanted);
        }
        assert_eq!(run.on(6_400), [None, Some(("c", 600))]);
        assert_eq!(run.behind(), Some(1));
        assert_eq!(
            run.steps(8_000),
            [(7_800, Cue::Background(2)), (7_800, main(3))]
        );
        // To the place where nothing is on, and before the first step.
        run.place(9_000, 900, 25.0);
        assert_eq!(run.on(9_010), [None, None]);
        run.place(10_000, 900, 41.0);
        assert_eq!(run.on(10_010), [Some(("a", 510)), None]);
        run.place(11_000, 900, 0.5);
        assert_eq!(run.on(11_010), [None, None]);
        assert_eq!(run.behind(), Some(1));
        // Forward: what is over by then nobody sees.
        run.place(11_500, 900, 30.0);
        let steps = run.steps(11_510);
        let steps: Vec<_> = steps.into_iter().map(|(_, cue)| cue).collect();
        assert_eq!(steps, [second(1), Cue::Background(2), main(0)]);
    }

    #[test]
    fn a_place_that_is_told_a_little_differently_is_no_jump() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        assert_eq!(run.on(1_100), [Some(("a", 100)), None]);
        // A quarter of a second back, over the beat at which the phrase began.
        run.place(1_150, 900, 1.8);
        assert_eq!(run.steps(1_300), [], "it does not begin again");
        assert_eq!(run.on(1_300), [Some(("a", 300)), None]);
        // And forward over the next step.
        run.place(2_900, 900, 6.1);
        assert_eq!(run.steps(2_900), [(2_850, second(1))]);
        // A beat is a jump.
        run.place(3_500, 900, 2.5);
        assert!(!run.steps(3_510).is_empty());
    }

    #[test]
    fn after_a_stop_it_goes_on() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        assert_eq!(run.on(2_000), [Some(("a", 1_000)), None]);
        run.push(2_100, Input::Place(None));
        assert_eq!(run.on(9_000), [Some(("a", 8_000)), None]);
        run.place(10_000, 900, 4.3);
        assert_eq!(run.steps(10_100), [], "at the same place");
        assert_eq!(run.on(10_100), [Some(("a", 9_100)), None]);
        assert_eq!(run.steps(10_900), [(10_850, second(1))]);
        // It begins from the start.
        run.push(12_000, Input::Place(None));
        run.place(13_000, 900, 0.0);
        assert_eq!(run.on(13_100), [None, None]);
        assert_eq!(run.on(14_100), [Some(("a", 100)), None]);
    }

    #[test]
    fn a_note_that_came_before_the_place_was_known_has_begun_the_phrase() {
        let mut run = Run::new(COURSE);
        run.note(1_000, main(1));
        run.note(1_000, Cue::Background(1));
        run.place(1_300, 900, 2.5);
        assert_eq!(run.steps(1_310), [], "it is on already");
        assert_eq!(run.on(1_400), [Some(("a", 400)), None]);
        // Another one than the course has there, and the same one long ago.
        let mut run = Run::new(COURSE);
        run.note(1_000, main(3));
        run.place(1_300, 900, 2.5);
        assert_eq!(run.on(1_400), [Some(("a", 350)), None]);
        let mut run = Run::new(COURSE);
        run.note(1_000, main(1));
        run.place(9_000, 900, 3.0);
        assert_eq!(run.on(9_100), [Some(("a", 600)), None]);
    }

    #[test]
    fn a_tap_of_the_operator_stays_until_the_next_step() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        run.push(2_000, Input::Tap(Tap::Phrase(Track::Main, 3)));
        assert_eq!(run.on(2_900), [Some(("b", 900)), None]);
        assert_eq!(run.on(3_100), [None, Some(("c", 100))]);
        // A stop takes back only what the course began.
        run.push(3_900, Input::Tap(Tap::Phrase(Track::Main, 3)));
        run.push(4_100, Input::Place(None));
        assert_eq!(run.on(4_200), [Some(("b", 300)), None]);
    }

    #[test]
    fn a_step_brings_the_song_back_after_another_one_took_over() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 20.0);
        run.steps(100);
        let slide = Slide {
            presentation: Some("other".into()),
            number: Some(901),
            text: "x".into(),
            ..Slide::default()
        };
        run.push(1_000, Input::Slide(slide));
        // From beat 18 to beat 40 nothing begins, and after 20 seconds Presenter may take over.
        run.push(9_000, Input::Place(None));
        run.steps(25_000);
        let on = |run: &Run| run.cues.want(&run.index);
        assert_ne!(on(&run), Want::Phrases(900));
        run.place(26_000, 900, 39.0);
        run.steps(26_600);
        assert_eq!(on(&run), Want::Phrases(900));
        assert_eq!(run.on(26_600), [Some(("a", 100)), None]);
    }

    #[test]
    fn presenter_takes_over_where_the_course_has_nothing_for_long() {
        let course = "[course]\nmain = [[2, 1], [100, 3]]\nbackground = [[0, 1], [4, 2]]\n";
        let mut run = Run::new(course);
        run.place(0, 900, 0.0);
        run.steps(1_000);
        run.steps(2_000);
        let slide = Slide {
            presentation: Some("other".into()),
            number: Some(901),
            text: "x".into(),
            ..Slide::default()
        };
        run.push(5_000, Input::Slide(slide));
        let on = |run: &mut Run, at: u64| {
            run.steps(at);
            let behind = run.cues.behind().map(|on| (on.song, on.number));
            (run.cues.want(&run.index), behind)
        };
        // AbleSet plays the song all the time, and its last text came in the first second.
        let ours = Want::Phrases(900);
        assert_eq!(on(&mut run, 20_900), (ours.clone(), Some((900, 2))));
        let (want, behind) = on(&mut run, 21_100);
        assert_ne!(want, ours);
        assert_eq!(behind, Some((901, 1)));
        // AbleSet says again and again where the song is. That is no jump.
        run.place(30_000, 900, 60.0);
        run.place(40_000, 900, 80.0);
        assert_ne!(on(&mut run, 49_900).0, ours, "it stays");
        // The next text brings the song back with all that stands there.
        assert_eq!(on(&mut run, 50_100), (ours, Some((900, 2))));
        assert_eq!(run.on(50_100), [Some(("b", 100)), None]);
    }

    #[test]
    fn what_began_only_because_nobody_knew_of_the_stop_goes_back() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        assert_eq!(run.on(4_900), [None, Some(("c", 1_900))]);
        assert_eq!(run.on(5_200), [Some(("b", 200)), None]);
        assert_eq!(run.behind(), Some(2));
        // The band stopped right before beat 10, and AbleSet is asked only now and then.
        run.push(5_250, Input::Place(None));
        assert_eq!(run.on(5_300), [None, Some(("c", 2_300))]);
        assert_eq!(run.behind(), Some(1));
        // It goes on from there.
        run.place(8_000, 900, 9.9);
        let both = [(8_050, Cue::Background(2)), (8_050, main(3))];
        assert_eq!(run.steps(8_100), both);
        // What had been on for longer than that was meant.
        run.push(8_900, Input::Place(None));
        assert_eq!(run.on(9_000), [Some(("b", 950)), None]);
    }

    #[test]
    fn a_course_that_is_saved_while_the_song_plays_counts_at_once() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        assert_eq!(run.on(4_000), [None, Some(("c", 1_000))]);
        // What came at beat 10 comes at beat 7 now, where the song has been already.
        let earlier = "[course]\nmain = [[2, 1], [7, 3], [18, 0]]\nsecond = [[6, 1]]\n\
                       background = [[0, 1], [7, 2]]\n";
        run.save(earlier);
        assert_eq!(run.on(4_010), [Some(("b", 510)), None]);
        assert_eq!(run.behind(), Some(2));
        // The same again changes nothing.
        run.push(4_100, Input::Tap(Tap::Phrase(Track::Main, 1)));
        assert_eq!(run.on(4_150), [Some(("a", 50)), None]);
        run.save(earlier);
        assert_eq!(run.steps(4_200), []);
        assert_eq!(run.on(4_200), [Some(("a", 100)), None]);
        // A song that has lost the wall to Presenter waits for its next text also then.
        let slide = Slide {
            presentation: Some("other".into()),
            number: Some(901),
            text: "x".into(),
            ..Slide::default()
        };
        // The text that ends at nine seconds cancels a wish from before, as a note does.
        run.steps(9_000);
        run.push(9_500, Input::Slide(slide));
        run.steps(29_100);
        let ours = Want::Phrases(900);
        assert_ne!(run.cues.want(&run.index), ours);
        run.save(COURSE);
        run.steps(29_200);
        assert_ne!(run.cues.want(&run.index), ours);
    }

    #[test]
    fn the_end_of_a_text_is_no_phrase() {
        let mut run = Run::new(COURSE);
        run.place(0, 900, 0.0);
        run.steps(9_500);
        assert_eq!(run.on(9_500), [None, None]);
        assert_eq!(run.cues.phrase(), Some((Track::Main, 3)), "the last one");
        let want = run.cues.want(&run.index);
        assert_eq!(run.cues.missing(&want, &run.song), []);
        // Before the first text there was none.
        run.place(10_000, 900, 0.5);
        run.steps(10_100);
        assert_eq!(run.cues.phrase(), None);
    }

    #[test]
    fn a_step_keeps_its_beat_when_the_place_is_told_better() {
        let mut run = Run::new(COURSE);
        run.place(1_000, 900, 9.0);
        run.steps(1_600);
        run.place(1_700, 900, 10.1);
        run.steps(1_800);
        let want = run.cues.want(&run.index);
        let began = run.cues.began(&want).pop().unwrap();
        assert_eq!(began.place.map(|place| place.beat), Some(10.0));
    }

    #[test]
    fn what_begins_in_the_course_knows_its_beat() {
        let mut run = Run::new(COURSE);
        run.place(1_000, 900, 9.0);
        run.steps(1_600);
        let want = run.cues.want(&run.index);
        let began = run.cues.began(&want);
        let began: Vec<_> = began
            .iter()
            .map(|began| match began.what {
                What::Phrase(track, number) => (track, number, began.place.map(|place| place.beat)),
                What::Slide(_) => panic!("there is no slide"),
            })
            .collect();
        assert_eq!(began.last(), Some(&(Track::Main, 3, Some(10.0))));
    }

    #[test]
    fn the_next_step_is_known_ahead() {
        let mut run = Run::new(COURSE);
        let next = |run: &Run| {
            let next = run.cues.next_step(&run.index)?;
            Some((next - run.start).as_millis())
        };
        assert_eq!(next(&run), None, "nobody knows where AbleSet is");
        run.place(1_000, 900, 0.0);
        let mut told = Vec::new();
        for at in [1_000, 2_000, 4_000, 6_000, 10_000, 21_000] {
            run.steps(at);
            told.push(next(&run));
        }
        let expected = [2_000, 4_000, 6_000, 10_000, 21_000].map(Some);
        assert_eq!((&told[..5], told[5]), (&expected[..], None));
        // It stands: without a tempo nothing comes.
        let song = Place {
            song: 900,
            beat: 0.0,
            bpm: 0.0,
        };
        run.push(22_000, Input::Place(Some(song)));
        run.steps(22_100);
        assert_eq!(next(&run), None);
    }

    #[test]
    fn a_moment_is_counted_from_the_place_both_ways() {
        let told = Instant::now() + Duration::from_secs(10);
        let place = |bpm| Place {
            song: 900,
            beat: 10.0,
            bpm,
        };
        assert_eq!(moment(12.0, place(120.0), told), told + MS(1_000));
        assert_eq!(moment(8.0, place(60.0), told), told - MS(2_000));
        assert_eq!(moment(10.0, place(60.0), told), told);
        assert_eq!(moment(90.0, place(0.0), told), told, "it stands");
    }
}
