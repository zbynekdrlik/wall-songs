//! What to listen for in the recording of a song, and its course by what was heard.

use crate::takes::Sounding;
use std::collections::BTreeMap;
use ws_api::prepare::Track;
use ws_api::prepare::course::{Course, Step};
use ws_api::prepare::sung::{Timed, Why, Words};
use ws_model::Song;
use ws_words::{Line, Sung};

/// Each text is looked for so many seconds around the time in which it was on. With notes that
/// were up to three seconds wrong, sixteen public songs were timed as well as with good ones.
const AROUND: f64 = 4.0;
/// The end of a recording has no room for the words of a text that has only just begun.
const ROOM: f64 = 2.0;
/// A text that is less sure than that is for a person: see [`Sung::sure`]. So is one that was heard
/// further than [`AROUND`] from its note: somebody may sing at the note, only with other words.
const SURE: f64 = 0.3;
/// The notes of a song are all early or late by about the same, and its texts were heard within a
/// second of that. One that is so many seconds off it is another time that the line is sung.
const OFF: f64 = 2.0;
/// Fewer texts do not say yet what is usual in a song.
const USUAL: usize = 5;
/// So many seconds before its first word a text begins, for whoever wants to sing with it.
pub(super) const BEFORE: f64 = 0.25;
/// Two texts have at least so many beats between them.
const APART: f64 = 0.25;

/// A text of the course: its track, and its place in the list of that track.
pub type Place = (Track, usize);

/// The texts that were found: the beat where each begins, and its words in beats from there.
pub(super) type Found = BTreeMap<Place, (f64, Vec<f64>)>;

pub(super) fn list(course: &Course, track: Track) -> &[Step] {
    match track {
        Track::Main => &course.main,
        Track::Second => &course.second,
    }
}

/// The texts that are in the recording, in the order in which they are sung.
pub fn lines(song: &Song, course: &Course, sounding: &Sounding) -> Vec<(Place, Line)> {
    let of = |track| {
        let steps = list(course, track).iter().enumerate();
        steps.map(move |(place, (beat, number))| ((track, place), *beat, *number))
    };
    let mut steps: Vec<_> = of(Track::Main).chain(of(Track::Second)).collect();
    steps.sort_by(|a, b| a.1.total_cmp(&b.1));
    let ends = steps.iter().skip(1).map(|(_, beat, _)| *beat);
    let ends = ends.chain([sounding.to]);
    let line = |(&(place, beat, number), end): (&(Place, f64, u16), f64)| {
        let (begins, ends) = (sounding.second(beat), sounding.second(end));
        let phrases = match place.0 {
            Track::Main => &song.main,
            Track::Second => &song.second,
        };
        let phrase = phrases.iter().find(|phrase| phrase.number == number)?;
        let words: Vec<String> = phrase.text.split_whitespace().map(Into::into).collect();
        let is_there = begins >= -AROUND && begins + ROOM <= sounding.second(sounding.to);
        (is_there && !words.is_empty()).then_some((
            place,
            Line {
                words,
                from: begins - AROUND,
                to: ends + AROUND,
                due: begins,
            },
        ))
    };
    steps.iter().zip(ends).filter_map(line).collect()
}

/// The course with each text a little before its first word.
pub fn timed(course: &Course, sung: &[(Place, Sung)], sounding: &Sounding) -> Result<Timed, Why> {
    if !sung.iter().any(|(_, sung)| sung.sure >= SURE) {
        return Err(Why::Silent);
    }
    let note = |place: Place| sounding.second(list(course, place.0)[place.1].0);
    // How long after its note a text was heard.
    let late = |(place, sung): &(Place, Sung)| {
        let late = sung.words.first()? - note(*place);
        (sung.sure >= SURE && late.abs() <= AROUND).then_some(late)
    };
    let usual = usual(sung.iter().filter_map(late).collect());
    let begins = |place: Place| {
        let late = late(sung.iter().find(|(its, _)| *its == place)?)?;
        let is_there = usual.is_none_or(|usual| (late - usual).abs() <= OFF);
        is_there.then(|| rounded(sounding.beat(note(place) + late - BEFORE)))
    };
    // Where a text begins that was not heard: it goes with the others.
    let guess = |(beat, number): &Step| match usual {
        Some(usual) if *number != 0 => {
            let begins = sounding.second(*beat) + usual - BEFORE;
            (rounded(sounding.beat(begins)), *number)
        }
        _ => (*beat, *number),
    };
    let found = sung.iter().filter_map(|(place, sung)| {
        let begins = begins(*place)?;
        let words = sung.words.iter().map(|word| sounding.beat(*word) - begins);
        Some((*place, (begins, words.collect())))
    });
    Ok(course_by(course, guess, &found.collect()))
}

/// The course with the texts that were found where they are now, and the others where `guess` has
/// them.
pub(super) fn course_by(course: &Course, guess: impl Fn(&Step) -> Step, found: &Found) -> Timed {
    // Each time that a phrase is sung, its words in beats from where it begins then.
    let mut times: BTreeMap<(Track, u16), Vec<Vec<f64>>> = BTreeMap::new();
    for ((track, i), (_, words)) in found {
        let times = times.entry((*track, list(course, *track)[*i].1));
        times.or_default().push(words.clone());
    }
    let words = times.into_iter().map(|((track, number), times)| Words {
        track,
        number,
        sung: middle(&times),
    });
    let mut timed = Timed {
        course: course.clone(),
        unsure: Vec::new(),
        words: words.collect(),
    };
    for track in [Track::Main, Track::Second] {
        let steps: Vec<Step> = list(course, track).iter().map(&guess).collect();
        let begins = |i| found.get(&(track, i)).map(|(begins, _)| *begins);
        let sung: Vec<Option<f64>> = (0..steps.len()).map(begins).collect();
        let (steps, unsure) = moved(&steps, &sung);
        timed
            .unsure
            .extend(unsure.into_iter().map(|beat| (track, beat)));
        match track {
            Track::Main => timed.course.main = steps,
            Track::Second => timed.course.second = steps,
        }
    }
    timed
}

/// How late the texts of a song are, the middle of all.
fn usual(mut late: Vec<f64>) -> Option<f64> {
    late.sort_by(f64::total_cmp);
    (late.len() >= USUAL).then(|| late[late.len() / 2])
}

/// Beats as they are written into the file.
pub(super) fn rounded(beat: f64) -> f64 {
    (beat.max(0.0) * 100.0).round() / 100.0
}

/// The middle time of each word, so that one place where it was heard wrong does not count.
fn middle(times: &[Vec<f64>]) -> Vec<f64> {
    let words = times.first().map_or(0, Vec::len);
    let word = |word: usize| {
        let mut its: Vec<f64> = times.iter().map(|time| time[word]).collect();
        its.sort_by(f64::total_cmp);
        rounded(its[its.len() / 2])
    };
    (0..words).map(word).collect()
}

/// The steps with those moved that have a new beat, and the beats of the texts that have none.
/// What has none stays where it is, when that is still between its neighbours.
fn moved(steps: &[Step], sung: &[Option<f64>]) -> (Vec<Step>, Vec<f64>) {
    let mut moved: Vec<Step> = Vec::new();
    let mut unsure = Vec::new();
    for (place, (beat, number)) in steps.iter().enumerate() {
        let least = moved.last().map_or(0.0, |(before, _)| before + APART);
        if let Some(new) = sung[place] {
            // Two texts can be sung in one breath.
            moved.push((new.max(least), *number));
            continue;
        }
        let next = sung[place..].iter().flatten().next();
        let most = next.map_or(f64::INFINITY, |next| next - APART);
        if *number == 0 {
            // The end of a text that goes on until the next one has nothing to say.
            let beat = beat.max(least);
            if beat <= most {
                moved.push((beat, 0));
            }
            continue;
        }
        let beat = beat.min(most).max(least);
        moved.push((beat, *number));
        unsure.push(beat);
    }
    (moved, unsure)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
        [[main]]\nnumber = 1\ntext = \"Haleluja  spievaj\\nmu\"\n[[main]]\nnumber = 3\ntext = \"b\"\n\
        [[second]]\nnumber = 1\ntext = \"c d\"\n";

    /// Two beats a second, from beat 10 to beat 110: fifty seconds.
    fn sounding() -> Sounding {
        Sounding {
            cuts: Vec::new(),
            from: 10.0,
            to: 110.0,
            bpm: 120.0,
        }
    }

    fn sung(place: Place, first: f64, sure: f64) -> (Place, Sung) {
        let words = vec![first, first + 9.0];
        (place, Sung { words, sure })
    }

    #[test]
    fn every_text_is_looked_for_around_its_time() {
        let song = Song::from_toml(SONG).unwrap();
        let course = Course {
            main: vec![(14.0, 1), (30.0, 0), (40.0, 3), (44.0, 9), (50.0, 1)],
            second: vec![(20.0, 1), (60.0, 7)],
            background: vec![(0.0, 1)],
        };
        let line = |words: &[&str], from, to| Line {
            words: words.iter().map(|word| word.to_string()).collect(),
            from,
            to,
            due: from + 4.0,
        };
        let whole = ["Haleluja", "spievaj", "mu"];
        let expected = [
            ((Track::Main, 0), line(&whole, -2.0, 9.0)),
            ((Track::Second, 0), line(&["c", "d"], 1.0, 14.0)),
            ((Track::Main, 2), line(&["b"], 11.0, 21.0)),
            ((Track::Main, 4), line(&whole, 16.0, 29.0)),
        ];
        assert_eq!(lines(&song, &course, &sounding()), expected);
    }

    #[test]
    fn what_is_not_in_the_recording_is_not_looked_for() {
        let song = Song::from_toml(SONG).unwrap();
        let places = |beats: &[f64]| {
            let course = Course {
                main: beats.iter().map(|beat| (*beat, 1)).collect(),
                ..Course::default()
            };
            let lines = lines(&song, &course, &sounding()).into_iter();
            lines
                .map(|((_, place), line)| (beats[place], line.to))
                .collect::<Vec<_>>()
        };
        assert_eq!(places(&[0.0, 1.9, 2.0, 50.0]), [(2.0, 24.0), (50.0, 54.0)]);
        assert_eq!(places(&[106.0, 106.1, 120.0]), [(106.0, 52.05)]);
        assert_eq!(places(&[]), []);
    }

    #[test]
    fn a_text_begins_a_little_before_its_first_word() {
        let course = Course {
            main: vec![(14.0, 1), (30.0, 0), (40.0, 3), (50.0, 1)],
            second: vec![(20.0, 1)],
            background: vec![(0.0, 1), (40.0, 2)],
        };
        let heard = [
            sung((Track::Main, 0), 3.333, 0.3),
            sung((Track::Second, 0), 4.0, 0.9),
            sung((Track::Main, 2), 14.0, 0.29),
            sung((Track::Main, 3), 21.25, 0.31),
        ];
        let timed = timed(&course, &heard, &sounding()).unwrap();
        // Second 3.333 is beat 16.666, and the text begins half a beat before it.
        let main = [(16.17, 1), (30.0, 0), (40.0, 3), (52.0, 1)];
        assert_eq!(timed.course.main, main);
        assert_eq!(timed.course.second, [(17.5, 1)]);
        assert_eq!(timed.course.background, course.background);
        assert_eq!(timed.unsure, [(Track::Main, 40.0)]);
        let words = |track, number, sung: [f64; 2]| Words {
            track,
            number,
            sung: sung.to_vec(),
        };
        let expected = [
            words(Track::Main, 1, [0.5, 18.5]),
            words(Track::Second, 1, [0.5, 18.5]),
        ];
        assert_eq!(timed.words, expected);
    }

    #[test]
    fn one_place_where_a_word_was_heard_wrong_does_not_count() {
        let times = [
            vec![0.5, 1.504, 3.0],
            vec![-0.1, 1.51, 9.0],
            vec![0.6, 1.0, 3.1],
        ];
        assert_eq!(middle(&times), [0.5, 1.5, 3.1]);
        assert_eq!(middle(&times[1..2]), [0.0, 1.51, 9.0]);
        assert!(middle(&[]).is_empty());
    }

    #[test]
    fn without_any_singing_nothing_is_timed() {
        let course = Course {
            main: vec![(14.0, 1), (20.0, 1)],
            ..Course::default()
        };
        let of = |sure| {
            [
                sung((Track::Main, 0), 3.0, 0.29),
                sung((Track::Main, 1), 6.0, sure),
            ]
        };
        let heard = |sure| timed(&course, &of(sure), &sounding());
        assert_eq!(heard(0.29), Err(Why::Silent));
        assert_eq!(heard(0.3).unwrap().unsure, [(Track::Main, 14.0)]);
    }

    #[test]
    fn a_text_that_is_heard_far_from_its_note_is_for_a_person() {
        let course = Course {
            main: vec![(14.0, 1), (40.0, 3), (60.0, 1), (80.0, 3)],
            ..Course::default()
        };
        // The notes are in the seconds 2, 15, 25 and 35.
        let heard = [
            sung((Track::Main, 0), 6.1, 1.0),
            sung((Track::Main, 1), 19.0, 1.0),
            sung((Track::Main, 2), 21.0, 1.0),
            sung((Track::Main, 3), 30.9, 1.0),
        ];
        let timed = timed(&course, &heard, &sounding()).unwrap();
        let main = [(14.0, 1), (47.5, 3), (51.5, 1), (80.0, 3)];
        assert_eq!(timed.course.main, main);
        assert_eq!(timed.unsure, [(Track::Main, 14.0), (Track::Main, 80.0)]);
    }

    #[test]
    fn a_text_never_begins_before_the_song() {
        let course = Course {
            main: vec![(0.5, 1)],
            ..Course::default()
        };
        let sounding = Sounding {
            from: 0.0,
            ..sounding()
        };
        let timed = timed(&course, &[sung((Track::Main, 0), 0.1, 1.0)], &sounding).unwrap();
        assert_eq!(timed.course.main, [(0.0, 1)]);
    }

    /// A line that is sung every eight beats, four seconds: the one before it is in reach as well.
    #[test]
    fn a_text_that_moved_unlike_the_others_is_for_a_person() {
        let course = |beats: &[f64]| Course {
            main: beats.iter().map(|beat| (*beat, 1)).collect(),
            ..Course::default()
        };
        let beats = [20.0, 28.0, 36.0, 44.0, 52.0, 60.0];
        // Half a second after its note each, only the fifth one was found a line too early.
        let heard = |many: usize, late: f64| {
            let one = move |i: usize| {
                let its = sounding().second(beats[i]) + 0.5;
                let first = if i == 4 { its + late } else { its };
                sung((Track::Main, i), first, 1.0)
            };
            (6 - many..6).map(one).collect::<Vec<_>>()
        };
        let timed = |many, late| timed(&course(&beats), &heard(many, late), &sounding()).unwrap();
        // A quarter of a second before its first word, so half a beat after its note.
        let right = [20.5, 28.5, 36.5, 44.5, 52.5, 60.5];
        let far = timed(6, -4.0);
        assert_eq!(far.course.main, course(&right).main);
        assert_eq!(far.unsure, [(Track::Main, 52.5)]);
        // Nobody sings all lines alike.
        for (late, begins) in [(-2.0, 48.5), (2.0, 56.5)] {
            let near = timed(6, late);
            assert_eq!(near.course.main[4], (begins, 1));
            assert_eq!(near.unsure, []);
        }
        // What was not heard at all goes with the others too.
        let five = timed(5, 0.0);
        assert_eq!(five.course.main, course(&right).main);
        assert_eq!(five.unsure, [(Track::Main, 20.5)]);
        // The end of the last text has nothing to go with.
        let mut ended = course(&beats);
        ended.main.push((70.0, 0));
        let ended = super::timed(&ended, &heard(6, 0.0), &sounding()).unwrap();
        assert_eq!(ended.course.main[5..], [(60.5, 1), (70.0, 0)]);
        // Four texts do not say yet what is usual in this song.
        let four = timed(4, 0.0);
        assert_eq!(four.course.main[..2], [(20.0, 1), (28.0, 1)]);
        assert_eq!(timed(4, -3.0).course.main[4], (46.5, 1));
    }

    #[test]
    fn the_order_stays_whatever_was_heard() {
        let steps = [(10.0, 1), (12.0, 3), (14.0, 0), (16.0, 1)];
        let moved = |sung: [Option<f64>; 4]| moved(&steps, &sung);
        let same = (steps.to_vec(), vec![10.0, 12.0, 16.0]);
        assert_eq!(moved([None; 4]), same);
        // The one between them makes room.
        let (steps, unsure) = moved([Some(12.5), None, None, Some(15.0)]);
        assert_eq!(steps, [(12.5, 1), (12.75, 3), (14.0, 0), (15.0, 1)]);
        assert_eq!(unsure, [12.75]);
        let (steps, unsure) = moved([Some(9.0), None, None, Some(11.5)]);
        assert_eq!(steps, [(9.0, 1), (11.25, 3), (11.5, 1)], "no end is needed");
        assert_eq!(unsure, [11.25]);
        // An end that the text before it has passed comes after it.
        let (steps, _) = moved([None, Some(15.0), None, Some(20.0)]);
        assert_eq!(steps, [(10.0, 1), (15.0, 3), (15.25, 0), (20.0, 1)]);
        let (steps, unsure) = moved([None, Some(15.0), None, Some(15.1)]);
        assert_eq!(steps, [(10.0, 1), (15.0, 3), (15.25, 1)]);
        assert_eq!(unsure, [10.0]);
    }
}
