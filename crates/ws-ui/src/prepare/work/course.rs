//! The course of the song on the page: which text and which background is on at which beat, and
//! what a finger makes of it. As long as the song has no steps of its own for its texts, those are
//! seen that the notes of Ableton or the slides of Presenter began last time; the first change takes
//! them over. The same goes for its backgrounds.
//!
//! The file has a list for each track of texts. When both stand in the same place of the wall,
//! each text sends away the one before, whatever its track; so here they are one row.

use super::Work;
use ws_api::prepare::Track;
use ws_api::prepare::course::{Course, Heard, Known, Passage, Step as Listed};
use ws_api::prepare::sung::Timed;

/// How many times wider than the page the course can be seen.
pub const ZOOMS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

/// A song that nobody has played has room for so many beats.
const ROOM: f64 = 64.0;

/// Whoever goes along with the singing sets a step at most so many beats from where it was.
const ALONG: f64 = 16.0;

/// What takes turns on one place of the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Background,
    Texts,
    /// The second texts of a song that has them small under the others.
    Below,
}

impl Row {
    /// Steps stop so many beats apart: a background goes with the beat, a text with the word.
    pub fn grain(self) -> f64 {
        match self {
            Row::Background => 0.25,
            Row::Texts | Row::Below => 0.125,
        }
    }

    fn stops(self, beat: f64) -> f64 {
        (beat.max(0.0) / self.grain()).round() * self.grain()
    }
}

/// What begins somewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Background(u16),
    Phrase(Track, u16),
    /// The text that is on goes, and none comes.
    End,
    /// The background that is on gets slow and calm.
    Calm,
}

impl Item {
    /// Nothing new begins there.
    pub fn is_rest(self) -> bool {
        matches!(self, Item::End | Item::Calm)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub from: f64,
    pub item: Item,
}

/// The place of the step that is on at a beat.
pub fn on(steps: &[Step], beat: f64) -> Option<usize> {
    steps
        .partition_point(|step| step.from <= beat)
        .checked_sub(1)
}

/// The beat where a step is seen as it stays: its texts need a moment to come. `most` is how
/// many beats they get for it, and a short step has only its first half for that.
pub fn seen(steps: &[Step], place: usize, stays: f64, most: f64) -> Option<f64> {
    let from = steps.get(place)?.from;
    let next = steps.get(place + 1).map_or(f64::INFINITY, |next| next.from);
    Some(from + ((next - from).min(stays) / 2.0).min(most))
}

/// The steps after one of them was dragged to a beat. It cannot pass the ones beside it.
pub fn dragged(steps: &[Step], row: Row, place: usize, to: f64) -> Vec<Step> {
    let mut steps = steps.to_vec();
    let before = place.checked_sub(1).and_then(|before| steps.get(before));
    let from = before.map_or(0.0, |step| step.from + row.grain());
    let until = steps
        .get(place + 1)
        .map_or(f64::INFINITY, |step| step.from - row.grain());
    // Steps that the notes began can be closer to each other, and then there is no room.
    if let Some(step) = steps.get_mut(place)
        && from <= until
    {
        step.from = row.stops(to).clamp(from, until);
    }
    steps
}

/// The lists of the tracks as one row. Of what begins at the same beat the second track is the
/// last, as on the wall.
fn together(lists: &[(Track, &[Listed])]) -> Vec<Step> {
    let steps = lists.iter().flat_map(|(track, list)| {
        let step = move |(from, number): &Listed| (*from, *track, *number);
        list.iter().map(step)
    });
    let mut steps: Vec<_> = steps.collect();
    steps.sort_by(|(a, ..), (b, ..)| a.total_cmp(b));
    let mut last = None;
    let steps = steps.into_iter().filter_map(|(from, track, number)| {
        let item = match number {
            // An empty track does nothing to the text of the other one.
            0 if last.is_some_and(|last| last != track) => return None,
            0 => Item::End,
            _ => {
                last = Some(track);
                Item::Phrase(track, number)
            }
        };
        Some(Step { from, item })
    });
    steps.collect()
}

/// The list of one track out of a row, as the file has it. The end of a text stands in the track
/// of that text.
fn list_of(steps: &[Step], track: Track, first: Track) -> Vec<Listed> {
    let mut last = first;
    let its = steps.iter().filter_map(|step| {
        let number = match step.item {
            Item::Phrase(of, number) => {
                last = of;
                number
            }
            Item::End => 0,
            Item::Background(_) | Item::Calm => return None,
        };
        (last == track).then_some((step.from, number))
    });
    its.collect()
}

/// How many beats the page shows: all that is known of the song, and some room behind it.
pub fn whole(known: &Known, course: &Course) -> f64 {
    let passages = known.passages.iter().map(|passage| passage.beat + 16.0);
    let steps = [&course.background, &course.main, &course.second];
    let steps = steps.into_iter().flatten().map(|(beat, _)| beat + 8.0);
    let heard = known.heard.iter().map(|heard| heard.to);
    let last = passages.chain(steps).chain(heard);
    let last = last.fold(0.0, f64::max).ceil();
    if last > 0.0 { last } else { ROOM }
}

/// The verse or chorus at a beat.
pub fn passage(known: &Known, beat: f64) -> Option<&str> {
    let passages = &known.passages;
    let begun = passages.partition_point(|passage| passage.beat <= beat);
    Some(&passages[begun.checked_sub(1)?].name)
}

/// The verses and choruses whose notes nobody has heard yet: the band can have tried only a part
/// of the song.
pub fn unheard(known: &Known) -> Vec<&Passage> {
    let Some(heard) = &known.heard else {
        return Vec::new();
    };
    let ends = known.passages.iter().skip(1).map(|next| Some(next.beat));
    let all = known.passages.iter().zip(ends.chain([None]));
    let unheard = all.filter(|(passage, end)| {
        // Nobody says where the last one ends.
        let middle = end.map_or(passage.beat + 4.0, |end| f64::midpoint(passage.beat, end));
        let mut parts = heard.parts.iter();
        !parts.any(|(from, to)| (*from..=*to).contains(&middle))
    });
    unheard.map(|(passage, _)| passage).collect()
}

/// Which time of the song the page plays, and why it has no sound of it. `day` says when that was.
pub fn played(heard: Option<&Heard>, day: impl Fn(u64) -> String) -> String {
    const LINE: &str = "Čiara ide v jej tempe.";
    let Some(heard) = heard else {
        return format!(
            "Skladba za posledných 30 dní nehrala, preto tu nie je jej zvuk ani to, čo v nej \
             spustili noty a slajdy. {LINE}"
        );
    };
    let day = day(heard.zero);
    if heard.foreign {
        format!(
            "Skladba hrala {day}, ale v sále bola vtedy pustená iná hudba, preto tu jej zvuk nie \
             je. {LINE}"
        )
    } else if heard.wave.is_empty() {
        format!("Skladba hrala naposledy {day}, zvuk z toho nie je. {LINE}")
    } else {
        format!("Takto skladba hrala {day}.")
    }
}

/// A beat as a time of the song: `1:12,5`.
pub fn time(beat: f64, bpm: f64) -> String {
    let tenths = (beat * 600.0 / bpm).round() as u64;
    let (minutes, tenths) = (tenths / 600, tenths % 600);
    format!("{minutes}:{:02},{}", tenths / 10, tenths % 10)
}

/// The corners of the picture of how loud the hall was, in a field of so many parts and 200 high.
pub fn wave(wave: &[u8]) -> String {
    let corner = |(x, y): (usize, i32)| format!("{x},{y}");
    let above = wave.iter().map(|loud| 100 - i32::from(*loud) * 100 / 255);
    let below = wave.iter().map(|loud| 100 + i32::from(*loud) * 100 / 255);
    let corners = above.enumerate().chain(below.enumerate().rev());
    corners.map(corner).collect::<Vec<_>>().join(" ")
}

impl Work {
    /// The rows in the order of the page.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = vec![Row::Background, Row::Texts];
        if self.song().second_below {
            rows.push(Row::Below);
        }
        rows
    }

    /// The tracks whose phrases take turns in a row.
    fn tracks(&self, row: Row) -> &'static [Track] {
        match row {
            Row::Background => &[],
            Row::Texts if self.song().second_below => &[Track::Main],
            Row::Texts => &[Track::Main, Track::Second],
            Row::Below => &[Track::Second],
        }
    }

    /// The song itself says when its texts or its backgrounds begin; else the notes or the slides
    /// do. All texts go together.
    pub fn is_led(&self, row: Row) -> bool {
        match row {
            Row::Background => !self.course.background.is_empty(),
            Row::Texts | Row::Below => {
                !(self.course.main.is_empty() && self.course.second.is_empty())
            }
        }
    }

    /// The steps that count for a row.
    pub fn steps(&self, known: &Known, row: Row) -> Vec<Step> {
        let is_led = self.is_led(row);
        let heard = known.heard.as_ref().map(|heard| &heard.course);
        let Some(course) = is_led.then_some(&self.course).or(heard) else {
            return Vec::new();
        };
        let mut steps = match row {
            Row::Background => {
                let list = course.background.iter();
                let step = |(from, number): &Listed| Step {
                    from: *from,
                    item: match number {
                        0 => Item::Calm,
                        _ => Item::Background(*number),
                    },
                };
                list.map(step).collect()
            }
            Row::Texts | Row::Below => {
                let lists = self.tracks(row).iter().map(|track| {
                    let list = match track {
                        Track::Main => &course.main,
                        Track::Second => &course.second,
                    };
                    (*track, list.as_slice())
                });
                together(&lists.collect::<Vec<_>>())
            }
        };
        if !is_led {
            // What was played then need not be there any more.
            let items = self.items(row);
            steps.retain(|step| step.item.is_rest() || items.contains(&step.item));
        }
        steps
    }

    /// All rows as they count.
    pub fn course(&self, known: &Known) -> Course {
        let mut course = Course::default();
        for row in self.rows() {
            self.lay(&mut course, row, &self.steps(known, row));
        }
        course
    }

    fn lay(&self, course: &mut Course, row: Row, steps: &[Step]) {
        if row == Row::Background {
            let list = steps.iter().filter_map(|step| match step.item {
                Item::Background(number) => Some((step.from, number)),
                Item::Calm => Some((step.from, 0)),
                Item::Phrase(..) | Item::End => None,
            });
            course.background = list.collect();
        }
        let tracks = self.tracks(row);
        for track in tracks {
            let list = list_of(steps, *track, tracks[0]);
            match track {
                Track::Main => course.main = list,
                Track::Second => course.second = list,
            }
        }
    }

    /// What can begin in a row, beside the end of a text and the calm: by the number, the main track first.
    pub fn items(&self, row: Row) -> Vec<Item> {
        if row == Row::Background {
            let numbers = self.backgrounds.iter().map(|one| one.number);
            let mut numbers: Vec<u16> = numbers.collect();
            numbers.sort_unstable();
            return numbers.into_iter().map(Item::Background).collect();
        }
        let tracks = self.tracks(row);
        let phrases = self.phrases.iter().map(|one| (one.track, one.number));
        let mut phrases: Vec<_> = phrases.filter(|(on, _)| tracks.contains(on)).collect();
        phrases.sort_unstable();
        let item = |(track, number)| Item::Phrase(track, number);
        phrases.into_iter().map(item).collect()
    }

    /// How many beats something stays at most. `None` until the next step.
    pub fn stays(&self, item: Item) -> Option<f64> {
        let Item::Phrase(track, number) = item else {
            return None;
        };
        self.phrases[self.place_of(track, number)?].beats
    }

    /// The band's set in Ableton says when this text is sung, so that is changed there.
    pub fn is_by_set(&self, step: &Step) -> bool {
        let (Item::Phrase(track, number), Some(missing)) = (step.item, &self.base.by_set) else {
            return false;
        };
        let its = match track {
            Track::Main => &self.base.course.main,
            Track::Second => &self.base.course.second,
        };
        let is_led = self.is_led(Row::Texts);
        is_led && its.contains(&(step.from, number)) && !missing.contains(&(track, step.from))
    }

    /// Changes the steps of a row: from now on the song leads them itself. A change that would
    /// move a text of the band's set is none: it would not last. Whether there is one.
    fn conduct(&mut self, known: &Known, row: Row, change: impl FnOnce(&mut Vec<Step>)) -> bool {
        let before = self.steps(known, row);
        let mut steps = before.clone();
        change(&mut steps);
        let mut by_set = before.iter().filter(|step| self.is_by_set(step));
        if steps == before || !by_set.all(|step| steps.contains(step)) {
            return false;
        }
        let mut course = self.course(known);
        self.lay(&mut course, row, &steps);
        if row == Row::Background {
            self.course.background = course.background;
        } else {
            // With the first step the song leads both tracks, so what is seen goes in as a whole.
            (self.course.main, self.course.second) = (course.main, course.second);
        }
        true
    }

    /// See [`dragged`].
    pub fn drag(&mut self, known: &Known, row: Row, place: usize, to: f64) {
        self.conduct(known, row, |steps| *steps = dragged(steps, row, place, to));
    }

    /// Lets a step begin at a beat. Those that it comes to make room, because whoever goes along
    /// with the singing sets them next. One that goes far away leaves them where they are and
    /// takes its new place among the others. Returns its place.
    pub fn begin_at(&mut self, known: &Known, row: Row, before: usize, beat: f64) -> usize {
        let mut place = before;
        let is_changed = self.conduct(known, row, |steps| {
            let Some(mut step) = steps.get(place).copied() else {
                return;
            };
            let beat = row.stops(beat);
            if (step.from - beat).abs() > ALONG {
                steps.remove(place);
                place = steps.partition_point(|step| step.from <= beat);
                steps.insert(place, step);
            }
            let before = place.checked_sub(1).and_then(|before| steps.get(before));
            step.from = before.map_or(beat, |before| beat.max(before.from + row.grain()));
            steps[place] = step;
            let mut from = step.from;
            for step in &mut steps[place + 1..] {
                from += row.grain();
                if step.from.total_cmp(&from).is_ge() {
                    break;
                }
                step.from = from;
            }
        });
        if is_changed { place } else { before }
    }

    /// A new step at a beat, or the one that is there. Returns its place; `None` when the song has
    /// nothing for this row.
    pub fn put(&mut self, known: &Known, row: Row, beat: f64) -> Option<usize> {
        let items = self.items(row);
        let first = *items.first()?;
        let beat = row.stops(beat);
        let steps = self.steps(known, row);
        let place = steps.partition_point(|step| step.from.total_cmp(&beat).is_lt());
        let near = |place: &usize| {
            let step = steps.get(*place);
            step.is_some_and(|step| (step.from - beat).abs() < row.grain())
        };
        let beside = [Some(place), place.checked_sub(1)].into_iter().flatten();
        if let Some(there) = beside.into_iter().find(near) {
            return Some(there);
        }
        let item = follows(&steps[..place], &items).unwrap_or(first);
        let step = Step { from: beat, item };
        self.conduct(known, row, |steps| steps.insert(place, step));
        Some(place)
    }

    /// Something else begins there.
    pub fn turn_into(&mut self, known: &Known, row: Row, place: usize, item: Item) {
        self.conduct(known, row, |steps| {
            if let Some(step) = steps.get_mut(place) {
                step.item = item;
            }
        });
    }

    /// Puts the texts where they are sung, and tells them when their words are. Only on the timeline that was `asked` about: what
    /// somebody has changed since is not lost. Whether it did.
    pub fn take_timed(&mut self, known: &Known, asked: &Course, timed: &Timed) -> bool {
        let is_same = self.course(known) == *asked;
        if is_same {
            self.course.main.clone_from(&timed.course.main);
            self.course.second.clone_from(&timed.course.second);
            for words in &timed.words {
                self.time(words);
            }
        }
        is_same
    }

    /// Without its last step a song would be led by the notes or the slides again.
    pub fn is_last_step(&self, known: &Known, row: Row) -> bool {
        let its = |other: &Row| (*other == Row::Background) == (row == Row::Background);
        let rows = self.rows().into_iter().filter(its);
        rows.map(|row| self.steps(known, row).len()).sum::<usize>() < 2
    }

    pub fn drop_step(&mut self, known: &Known, row: Row, place: usize) {
        if !self.is_last_step(known, row) {
            self.conduct(known, row, |steps| {
                if place < steps.len() {
                    steps.remove(place);
                }
            });
        }
    }

    /// The notes of Ableton, or the slides of Presenter, lead the texts or the backgrounds again.
    pub fn leave(&mut self, row: Row) {
        if row == Row::Background {
            self.course.background.clear();
        } else {
            self.course.main.clear();
            self.course.second.clear();
        }
    }

    /// Puts the course back as it was. It can begin only what the song has, so backgrounds that
    /// were taken away since come back with it.
    pub fn restore_course(&mut self) {
        self.course.clone_from(&self.base.course);
        self.tidy();
        if self.course != self.base.course {
            self.restore_backgrounds();
        }
    }

    /// A background that has gone cannot begin anywhere, and without any nothing gets calm.
    pub(super) fn tidy(&mut self) {
        let backgrounds = &self.backgrounds;
        let steps = &mut self.course.background;
        steps.retain(|(_, number)| {
            *number == 0 || backgrounds.iter().any(|one| one.number == *number)
        });
        if steps.iter().all(|(_, number)| *number == 0) {
            steps.clear();
        }
    }
}

/// A text was not heard well when the song was timed by its singing, and it still begins there.
pub fn is_unsure(step: &Step, unsure: &[(Track, f64)]) -> bool {
    let its = |(track, from): &(Track, f64)| {
        matches!(step.item, Item::Phrase(of, _) if of == *track) && step.from == *from
    };
    unsure.iter().any(its)
}

/// The next such text after a beat, from the end on the first one of the song.
pub fn next_of(
    work: &Work,
    known: &Known,
    unsure: &[(Track, f64)],
    beat: f64,
) -> Option<(Row, usize)> {
    let rows = work
        .rows()
        .into_iter()
        .map(|row| (row, work.steps(known, row)));
    let all = rows.flat_map(|(row, steps)| {
        let steps = steps.into_iter().enumerate();
        steps.map(move |(place, step)| (row, place, step))
    });
    let its = all.filter(|(.., step)| is_unsure(step, unsure));
    let next = its.min_by(|(.., a), (.., b)| {
        let order = |step: &Step| (step.from <= beat, step.from);
        let ((a_before, a), (b_before, b)) = (order(a), order(b));
        a_before.cmp(&b_before).then(a.total_cmp(&b))
    });
    next.map(|(row, place, _)| (row, place))
}

/// What is sung after these steps: what followed the last of them another time, else the next
/// one by its number.
fn follows(steps: &[Step], items: &[Item]) -> Option<Item> {
    let mut begun = steps.iter().rev().filter(|step| !step.item.is_rest());
    let last = begun.next()?.item;
    let again = steps
        .windows(2)
        .rfind(|two| two[0].item == last && !two[1].item.is_rest());
    let next = || {
        let place = items.iter().position(|item| *item == last)?;
        items.get(place + 1).copied()
    };
    again.map(|two| two[1].item).or_else(next)
}

#[cfg(test)]
mod tests;
