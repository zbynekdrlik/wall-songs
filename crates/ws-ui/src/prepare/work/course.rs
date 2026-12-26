//! The course of the song on the page: which text and which background is on at which beat, and
//! what a finger makes of it. As long as the song has no steps of its own for its texts, those are
//! seen that the notes of Ableton began last time; the first change takes them over. The same goes
//! for its backgrounds.

use super::Work;
use ws_api::prepare::Track;
use ws_api::prepare::course::{Course, Known, Step};

/// How many times wider than the page the course can be seen.
pub const ZOOMS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

/// A song that nobody has played has room for so many beats.
const ROOM: f64 = 64.0;

/// What begins with the steps of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Background,
    Text(Track),
}

impl Row {
    /// The rows in the order of the page.
    pub const ALL: [Row; 3] = [
        Row::Background,
        Row::Text(Track::Main),
        Row::Text(Track::Second),
    ];

    /// Steps stop so many beats apart: a background goes with the beat, a text with the word.
    pub fn grain(self) -> f64 {
        match self {
            Row::Background => 0.25,
            Row::Text(_) => 0.125,
        }
    }

    /// The rows that are led together.
    pub fn group(self) -> &'static [Row] {
        match self {
            Row::Background => &Row::ALL[..1],
            Row::Text(_) => &Row::ALL[1..],
        }
    }

    fn of(self, course: &Course) -> &Vec<Step> {
        match self {
            Row::Background => &course.background,
            Row::Text(Track::Main) => &course.main,
            Row::Text(Track::Second) => &course.second,
        }
    }

    fn of_mut(self, course: &mut Course) -> &mut Vec<Step> {
        match self {
            Row::Background => &mut course.background,
            Row::Text(Track::Main) => &mut course.main,
            Row::Text(Track::Second) => &mut course.second,
        }
    }

    fn stops(self, beat: f64) -> f64 {
        (beat.max(0.0) / self.grain()).round() * self.grain()
    }
}

/// The place of the step that is on at a beat.
pub fn on(steps: &[Step], beat: f64) -> Option<usize> {
    steps
        .partition_point(|(from, _)| *from <= beat)
        .checked_sub(1)
}

/// The steps after one of them was dragged to a beat. It cannot pass the ones beside it.
pub fn dragged(steps: &[Step], row: Row, place: usize, to: f64) -> Vec<Step> {
    let mut steps = steps.to_vec();
    let before = place.checked_sub(1).and_then(|before| steps.get(before));
    let from = before.map_or(0.0, |(beat, _)| beat + row.grain());
    let until = steps
        .get(place + 1)
        .map_or(f64::INFINITY, |(beat, _)| beat - row.grain());
    // Steps that the notes began can be closer to each other, and then there is no room.
    if let Some((beat, _)) = steps.get_mut(place)
        && from <= until
    {
        *beat = row.stops(to).clamp(from, until);
    }
    steps
}

/// How many beats the page shows: all that is known of the song, and some room behind it.
pub fn whole(known: &Known, course: &Course) -> f64 {
    let passages = known.passages.iter().map(|passage| passage.beat + 16.0);
    let steps = Row::ALL.into_iter().flat_map(|row| row.of(course));
    let steps = steps.map(|(beat, _)| beat + 8.0);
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
    /// The song itself says when its texts or its backgrounds begin; else the notes do.
    pub fn is_led(&self, row: Row) -> bool {
        let mut rows = row.group().iter();
        rows.any(|row| !row.of(&self.course).is_empty())
    }

    /// The steps that count for a row.
    pub fn steps(&self, known: &Known, row: Row) -> Vec<Step> {
        if self.is_led(row) {
            return row.of(&self.course).clone();
        }
        let Some(heard) = &known.heard else {
            return Vec::new();
        };
        let mut steps = row.of(&heard.course).clone();
        // What was played then need not be there any more.
        steps.retain(|(_, number)| *number == 0 || self.has(row, *number));
        steps
    }

    /// All rows as they count.
    pub fn course(&self, known: &Known) -> Course {
        let mut course = Course::default();
        for row in Row::ALL {
            *row.of_mut(&mut course) = self.steps(known, row);
        }
        course
    }

    /// What can begin in a row, by the number.
    pub fn numbers(&self, row: Row) -> Vec<u16> {
        let mut numbers: Vec<u16> = match row {
            Row::Background => self.backgrounds.iter().map(|one| one.number).collect(),
            Row::Text(track) => {
                let its = self.phrases.iter().filter(|phrase| phrase.track == track);
                its.map(|phrase| phrase.number).collect()
            }
        };
        numbers.sort_unstable();
        numbers
    }

    fn has(&self, row: Row, number: u16) -> bool {
        self.numbers(row).contains(&number)
    }

    /// The steps of a row for a change: from now on the song leads them itself.
    fn own(&mut self, known: &Known, row: Row) -> &mut Vec<Step> {
        if !self.is_led(row) {
            // All of them at once: with the first one the song leads the others too.
            let mut seen = self.course(known);
            for row in row.group() {
                *row.of_mut(&mut self.course) = std::mem::take(row.of_mut(&mut seen));
            }
        }
        row.of_mut(&mut self.course)
    }

    /// See [`dragged`].
    pub fn drag(&mut self, known: &Known, row: Row, place: usize, to: f64) {
        let steps = self.own(known, row);
        *steps = dragged(steps, row, place, to);
    }

    /// Lets a step begin at a beat while the song goes on. Those after it make room: whoever goes
    /// along with the singing comes to them next.
    pub fn begin_at(&mut self, known: &Known, row: Row, place: usize, beat: f64) {
        let steps = self.own(known, row);
        let before = place.checked_sub(1).and_then(|before| steps.get(before));
        let mut from = before.map_or(0.0, |(beat, _)| beat + row.grain());
        let Some((now, _)) = steps.get_mut(place) else {
            return;
        };
        *now = row.stops(beat).max(from);
        from = *now;
        for (beat, _) in &mut steps[place + 1..] {
            from += row.grain();
            if *beat >= from {
                break;
            }
            *beat = from;
        }
    }

    /// A new step at a beat, or the one that is there. Returns its place; `None` when the song has
    /// nothing for this row.
    pub fn put(&mut self, known: &Known, row: Row, beat: f64) -> Option<usize> {
        let numbers = self.numbers(row);
        let first = *numbers.first()?;
        let beat = row.stops(beat);
        let steps = self.steps(known, row);
        let place = steps.partition_point(|(from, _)| *from < beat);
        let near = |place: &usize| {
            let step = steps.get(*place);
            step.is_some_and(|(from, _)| (from - beat).abs() < row.grain())
        };
        let beside = [Some(place), place.checked_sub(1)].into_iter().flatten();
        if let Some(there) = beside.into_iter().find(near) {
            return Some(there);
        }
        // The one that follows on the one before, as they are sung.
        let mut before = steps[..place].iter().rev().map(|(_, number)| *number);
        let before = before.find(|number| *number != 0);
        let next = before.and_then(|before| numbers.into_iter().find(|number| *number > before));
        self.own(known, row)
            .insert(place, (beat, next.unwrap_or(first)));
        Some(place)
    }

    /// Something else begins there. The number 0 takes a text away.
    pub fn turn_into(&mut self, known: &Known, row: Row, place: usize, number: u16) {
        if let Some(step) = self.own(known, row).get_mut(place) {
            step.1 = number;
        }
    }

    /// Without its last step a song would be led by the notes again.
    pub fn is_last_step(&self, known: &Known, row: Row) -> bool {
        let steps = row.group().iter().map(|row| self.steps(known, *row).len());
        steps.sum::<usize>() < 2
    }

    pub fn drop_step(&mut self, known: &Known, row: Row, place: usize) {
        if !self.is_last_step(known, row) {
            let steps = self.own(known, row);
            if place < steps.len() {
                steps.remove(place);
            }
        }
    }

    /// The notes of Ableton lead the texts or the backgrounds again.
    pub fn leave_to_notes(&mut self, row: Row) {
        for row in row.group() {
            row.of_mut(&mut self.course).clear();
        }
    }

    /// Puts the course back as it was, but for backgrounds that are not there any more.
    pub fn restore_course(&mut self) {
        self.course.clone_from(&self.base.course);
        self.tidy();
    }

    /// A background that has gone cannot begin anywhere.
    pub(super) fn tidy(&mut self) {
        let numbers = self.numbers(Row::Background);
        let steps = &mut self.course.background;
        steps.retain(|(_, number)| numbers.contains(number));
    }
}

#[cfg(test)]
mod tests;
