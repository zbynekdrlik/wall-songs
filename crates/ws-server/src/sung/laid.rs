//! The words that the band's set has, laid along the texts of a song.

use super::timed::{BEFORE, Found, Place, course_by, list, rounded};
use crate::takes::steps;
use ws_api::prepare::Track;
use ws_api::prepare::course::Course;
use ws_api::prepare::sung::Timed;
use ws_model::{Song, Step};
use ws_rig::ableset::Word;

/// Two backgrounds never begin at once, in beats.
const APART: f64 = 0.25;

/// A text of the course as it is looked for among the words.
struct Text {
    place: Place,
    beat: f64,
    words: Vec<String>,
}

/// The course with each text where its words are, or `None` when none of them is there. A text is
/// there when all its words follow each other: a word that a person wrote differently in Ableton
/// is still that word, as long as half of the text is the same.
fn laid(song: &Song, course: &Course, words: &[Word]) -> Option<Timed> {
    let texts = texts(song, course);
    let before = BEFORE * song.bpm / 60.0;
    let found: Found = pairs(&texts, words)
        .into_iter()
        .zip(&texts)
        .filter_map(|(first, text)| {
            let its = &words[first?..][..text.words.len()];
            let begins = rounded(its[0].beat - before);
            let words = its.iter().map(|word| word.beat - begins).collect();
            Some((text.place, (begins, words)))
        })
        .collect();
    (!found.is_empty()).then(|| course_by(course, |step| *step, &found))
}

/// Gives a song the times that the set has for it, and returns the texts that are not there, by
/// their beats. Those go with the others, and so does what else has a place in the song. `None`
/// when nothing of it is there, and then it stays as its file has it.
pub fn over(song: &mut Song, words: &[Word]) -> Option<Vec<(Track, f64)>> {
    let course = steps(&song.course);
    let timed = laid(song, &course, words)?;
    let moves = moves(&course, &timed.course);
    let mut last = f64::NEG_INFINITY;
    for step in &mut song.course.background {
        step.beat = with(&moves, step.beat).max(last + APART);
        last = step.beat;
    }
    for part in &mut song.part {
        (part.from, part.to) = (with(&moves, part.from), with(&moves, part.to));
    }
    let steps = |steps: Vec<(f64, u16)>| steps.into_iter().map(Step::from).collect();
    song.course.main = steps(timed.course.main);
    song.course.second = steps(timed.course.second);
    for its in timed.words {
        let phrases = match its.track {
            Track::Main => &mut song.main,
            Track::Second => &mut song.second,
        };
        for phrase in phrases.iter_mut().filter(|one| one.number == its.number) {
            phrase.sung.clone_from(&its.sung);
        }
    }
    Some(timed.unsure)
}

/// By how many beats each text is later than in the file. The band puts in whole beats; less is
/// only a text that is nearer to its singing, and a background stays on its beat then.
fn moves(before: &Course, now: &Course) -> Vec<(f64, f64)> {
    // The end of a text can be gone, a text never.
    let texts = |course, track| {
        let texts = list(course, track).iter().copied();
        texts
            .filter(|(_, number)| *number != 0)
            .map(|(beat, _)| beat)
    };
    let of = |track| texts(before, track).zip(texts(now, track));
    let all = of(Track::Main).chain(of(Track::Second));
    let mut moves: Vec<_> = all.map(|(from, to)| (from, (to - from).round())).collect();
    moves.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    moves
}

/// A place of the song as late as the text that comes after it, the last ones as the last text.
/// The start of the song is its start.
fn with(moves: &[(f64, f64)], beat: f64) -> f64 {
    let next = moves.iter().find(|(from, _)| *from >= beat);
    let late = next.or(moves.last()).filter(|_| beat > 0.0);
    late.map_or(beat, |(_, late)| (beat + late).max(0.0))
}

/// The texts of both tracks in the order in which they come.
fn texts(song: &Song, course: &Course) -> Vec<Text> {
    let of = |track, phrases: &[ws_model::Phrase]| {
        let steps = list(course, track).iter().enumerate();
        let texts = steps.filter_map(|(place, (beat, number))| {
            let phrase = phrases.iter().find(|phrase| phrase.number == *number)?;
            let words: Vec<String> = phrase.text.split_whitespace().map(plain).collect();
            (!words.is_empty()).then_some(Text {
                place: (track, place),
                beat: *beat,
                words,
            })
        });
        texts.collect::<Vec<_>>()
    };
    let mut texts = of(Track::Main, &song.main);
    texts.extend(of(Track::Second, &song.second));
    texts.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    texts
}

/// Without its case and what stands around it.
fn plain(word: &str) -> String {
    let word = word.chars().filter(|letter| letter.is_alphanumeric());
    word.flat_map(char::to_lowercase).collect()
}

/// How far two lists are from each other: the words that are missing or others, and then, for a
/// line that is sung more often than it is there, the beats from where its text is now.
type Far = (u32, f64);

/// For each text the word of the set with which it begins.
fn pairs(texts: &[Text], words: &[Word]) -> Vec<Option<usize>> {
    let ours: Vec<(&str, f64)> = texts
        .iter()
        .flat_map(|text| text.words.iter().map(|word| (word.as_str(), text.beat)))
        .collect();
    let theirs: Vec<String> = words.iter().map(|word| plain(&word.text)).collect();
    let is_same = |i: usize, j: usize| ours[i].0 == theirs[j];
    let wide = theirs.len() + 1;
    // The way to every pair of places in the two lists.
    let mut far: Vec<Far> = vec![(0, 0.0); (ours.len() + 1) * wide];
    let step = |far: &[Far], i: usize, j: usize| {
        let (edits, beats) = far[(i - 1) * wide + j - 1];
        let edits = edits + u32::from(!is_same(i - 1, j - 1));
        (edits, beats + (ours[i - 1].1 - words[j - 1].beat).abs())
    };
    let skipped = |(edits, beats): Far| (edits + 1, beats);
    for i in 0..=ours.len() {
        for j in 0..=theirs.len() {
            far[i * wide + j] = match (i, j) {
                (0, 0) => (0, 0.0),
                (0, _) => skipped(far[j - 1]),
                (_, 0) => skipped(far[(i - 1) * wide]),
                _ => {
                    let (over, under) = (far[(i - 1) * wide + j], far[i * wide + j - 1]);
                    let ways = [step(&far, i, j), skipped(over), skipped(under)];
                    let order = |a: &Far, b: &Far| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
                    ways.into_iter().min_by(order).unwrap_or(ways[0])
                }
            };
        }
    }
    let mut pair = vec![None; ours.len()];
    let (mut i, mut j) = (ours.len(), theirs.len());
    while i > 0 && j > 0 {
        let here = far[i * wide + j];
        if here == step(&far, i, j) {
            (i, j) = (i - 1, j - 1);
            pair[i] = Some(j);
        } else if here == skipped(far[(i - 1) * wide + j]) {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    let mut from = 0;
    let begins = texts.iter().map(|text| {
        let its = from..from + text.words.len();
        from = its.end;
        let first = pair[its.start]?;
        let follow = |(place, i): (usize, usize)| pair[i] == Some(first + place);
        let is_whole = its.clone().enumerate().all(follow);
        let same = its.clone().enumerate();
        let same = same.filter(|(place, i)| is_whole && is_same(*i, first + place));
        (is_whole && same.count() * 2 >= its.len()).then_some(first)
    });
    begins.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 60\n\
        [[main]]\nnumber = 1\ntext = \"Haleluja,\\nspievaj mu\"\n\
        [[main]]\nnumber = 2\ntext = \"Radujme sa\"\n\
        [[second]]\nnumber = 1\ntext = \"Amen\"\n";

    /// Words one after another, a beat each, from these beats on.
    fn sung(lines: &[(f64, &str)]) -> Vec<Word> {
        let of = |&(from, line): &(f64, &str)| {
            let words = line.split(' ').enumerate();
            let words = words.map(move |(i, word)| Word {
                text: word.into(),
                beat: from + i as f64,
                to: from + i as f64 + 1.0,
            });
            words.collect::<Vec<_>>()
        };
        lines.iter().flat_map(of).collect()
    }

    fn course(main: &[(f64, u16)], second: &[(f64, u16)]) -> Course {
        Course {
            main: main.to_vec(),
            second: second.to_vec(),
            background: vec![(0.0, 1)],
        }
    }

    fn lay(course: &Course, lines: &[(f64, &str)]) -> Option<Timed> {
        laid(&Song::from_toml(SONG).unwrap(), course, &sung(lines))
    }

    #[test]
    fn each_text_begins_a_little_before_its_first_word() {
        let before = course(&[(4.0, 1), (12.0, 0), (20.0, 2)], &[(16.0, 1)]);
        let lines = [
            (5.0, "haleluja spievaj mu"),
            (15.5, "AMEN"),
            (21.0, "radujme sa"),
        ];
        let timed = lay(&before, &lines).unwrap();
        // A quarter of a second is a quarter of a beat here.
        let after = course(&[(4.75, 1), (12.0, 0), (20.75, 2)], &[(15.25, 1)]);
        assert_eq!(timed.course, after);
        assert!(timed.unsure.is_empty());
        let words = timed
            .words
            .iter()
            .map(|its| (its.track, its.number, &its.sung[..]));
        let expected: [(_, _, &[f64]); 3] = [
            (Track::Main, 1, &[0.25, 1.25, 2.25]),
            (Track::Main, 2, &[0.25, 1.25]),
            (Track::Second, 1, &[0.25]),
        ];
        assert_eq!(words.collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_text_whose_words_are_not_there_stays_and_is_named() {
        let before = course(&[(4.0, 1), (12.0, 2), (20.0, 1)], &[]);
        let begins = |lines: &[(f64, &str)]| {
            let timed = lay(&before, lines).unwrap();
            let beats = timed.course.main.iter().map(|(beat, _)| *beat);
            let unsure = timed.unsure.iter().map(|(_, beat)| *beat);
            (beats.collect::<Vec<_>>(), unsure.collect::<Vec<_>>())
        };
        let whole = "haleluja spievaj mu";
        // One word is missing, or another one stands between them.
        for second in ["radujme", "radujme dnes sa", "vesel sme"] {
            let lines = [(5.0, whole), (13.0, second), (22.0, whole)];
            let expected = (vec![4.75, 12.0, 21.75], vec![12.0]);
            assert_eq!(begins(&lines), expected, "{second}");
        }
        // Somebody corrected a word in Ableton.
        let lines = [
            (5.0, "haleluja spievajme mu"),
            (13.0, "radujte sa"),
            (22.0, whole),
        ];
        assert_eq!(begins(&lines), (vec![4.75, 12.75, 21.75], vec![]));
        assert_eq!(lay(&before, &[(5.0, "nic z toho")]), None);
        assert_eq!(lay(&before, &[]), None);
        assert_eq!(lay(&Course::default(), &[(5.0, whole)]), None);
    }

    #[test]
    fn a_line_that_is_sung_twice_has_its_text_where_it_was_nearer() {
        let whole = "haleluja spievaj mu";
        let begins = |at| {
            let timed = lay(&course(&[(at, 1)], &[]), &[(5.0, whole), (30.0, whole)]);
            timed.unwrap().course.main[0].0
        };
        assert_eq!(begins(4.0), 4.75);
        assert_eq!(begins(29.0), 29.75);
    }

    #[test]
    fn words_that_are_in_no_text_are_passed_over() {
        let before = course(&[(4.0, 1), (12.0, 2), (30.0, 1)], &[]);
        let whole = "haleluja spievaj mu";
        let others = "a potom este dlho nieco celkom ine";
        let lines = [
            (1.0, "raz dva"),
            (5.0, whole),
            (9.0, others),
            (17.0, "radujme sa"),
            (20.0, others),
            (31.0, whole),
            (35.0, others),
        ];
        let timed = lay(&before, &lines).unwrap();
        let expected = [(4.75, 1), (16.75, 2), (30.75, 1)];
        assert_eq!(timed.course.main, expected);
        assert!(timed.unsure.is_empty());
    }

    #[test]
    fn a_song_gets_its_times_from_the_set() {
        let song = Song::from_toml(&format!(
            "{SONG}[course]\nmain = [[4, 1], [12, 0], [20, 2]]\n"
        ))
        .unwrap();
        let sung = sung(&[(5.0, "haleluja spievaj mu"), (30.0, "nic ine")]);
        let mut expected = song.clone();
        expected.course.main[0].beat = 4.75;
        expected.main[0].sung = vec![0.25, 1.25, 2.25];
        let mut now = song.clone();
        assert_eq!(over(&mut now, &sung[3..]), None, "nothing of it is there");
        assert_eq!(now, song);
        // Whoever saves what is seen has it in the file, and nothing moves again.
        for _ in 0..2 {
            let missing = over(&mut now, &sung);
            assert_eq!(
                (missing, &now),
                (Some(vec![(Track::Main, 20.0)]), &expected)
            );
        }
    }

    #[test]
    fn the_backgrounds_and_passages_go_with_their_texts() {
        let song = Song::from_toml(&format!(
            "{SONG}[[background]]\nnumber = 1\nloops = [{{ live = \"rays\" }}]\n\
             [[part]]\nfrom = 8\nto = 16\nmotion = []\n\
             [course]\nmain = [[4, 1], [12, 0], [15.75, 2], [32, 1]]\n\
             background = [[0, 1], [3, 0], [8, 1], [16, 1], [40, 0]]\n"
        ))
        .unwrap();
        let behind = |song: &Song| {
            let steps = song.course.background.iter().map(|step| step.beat);
            let part = &song.part[0];
            (steps.collect::<Vec<_>>(), (part.from, part.to))
        };
        let laid = |lines: &[(f64, &str)]| {
            let mut song = song.clone();
            over(&mut song, &sung(lines)).unwrap();
            behind(&song)
        };
        let first = "haleluja spievaj mu";
        // Only nearer to the singing: they stay on their beats.
        let near = laid(&[(4.5, first), (15.9, "radujme sa"), (32.6, first)]);
        assert_eq!(near, behind(&song));
        // Four bars were put in before the second text, and one more before the last one.
        let later = laid(&[(4.25, first), (32.0, "radujme sa"), (52.25, first)]);
        assert_eq!(later, (vec![0.0, 3.0, 24.0, 36.0, 60.0], (24.0, 36.0)));
        // An intro was put in before everything, and the first background begins with the song.
        let whole = laid(&[(20.25, first), (32.0, "radujme sa"), (48.25, first)]);
        assert_eq!(whole, (vec![0.0, 19.0, 24.0, 32.0, 56.0], (24.0, 32.0)));
        // Everything went forward: nothing begins before the song or before the one before it.
        let sooner = laid(&[(0.25, first), (3.0, "radujme sa"), (6.25, first)]);
        assert_eq!(sooner.0, [0.0, 0.25, 0.5, 0.75, 14.0]);
    }

    #[test]
    fn a_line_that_is_missing_once_is_missing_where_it_was() {
        let before = course(&[(10.0, 2), (100.0, 2), (200.0, 2)], &[]);
        let begins = |at: &[f64]| {
            let lines: Vec<_> = at.iter().map(|at| (*at, "radujme sa")).collect();
            let timed = lay(&before, &lines).unwrap();
            timed
                .unsure
                .iter()
                .map(|(_, beat)| *beat)
                .collect::<Vec<_>>()
        };
        assert_eq!(begins(&[11.0, 201.0]), [100.0]);
        assert_eq!(begins(&[101.0, 201.0]), [10.0]);
        assert_eq!(begins(&[11.0, 101.0]), [200.0]);
        // Sixteen beats were put in before all of them.
        assert_eq!(begins(&[27.0, 217.0]), [100.0]);
    }
}
