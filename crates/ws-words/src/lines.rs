//! The lines of a song as the letters that the network knows, and where they are sung.

use crate::path::{Token, through};
use crate::{Error, STEP, problem, sound::RATE};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// A line of the text, the seconds between which it is sung, and the one at which it is expected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub words: Vec<String>,
    pub from: f64,
    pub to: f64,
    pub due: f64,
}

/// Where a line is sung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sung {
    /// The second at which each word begins.
    pub words: Vec<f64>,
    /// How much it sounds like the letters of the line, from 0 to 1. Of the lines of sixteen
    /// public songs that had at least 0.3 here, 99 in 100 began where people had heard them.
    pub sure: f64,
}

/// `vocab.json` of the model: the place of each letter in what the network says.
pub struct Alphabet {
    places: HashMap<String, usize>,
    /// Between the letters.
    blank: usize,
    /// Between the words.
    gap: usize,
}

impl Alphabet {
    pub fn open(path: &Path) -> Result<Alphabet, Error> {
        let told = problem(path);
        let text = std::fs::read(path).map_err(|e| told(&e))?;
        let places: HashMap<String, usize> = serde_json::from_slice(&text).map_err(|e| told(&e))?;
        let place = |name: &str| {
            let place = places.get(name).copied();
            place.ok_or_else(|| told(&format!("there is no {name:?} in it")))
        };
        let (blank, gap) = (place("<blank>")?, place("|")?);
        Ok(Alphabet { places, blank, gap })
    }

    /// The letters of a word. One that the network does not know is taken without its accent, and
    /// left out if that does not help.
    fn spell(&self, word: &str) -> Vec<usize> {
        let place = |letter: char| self.places.get(letter.encode_utf8(&mut [0; 4])).copied();
        let known = |letter: char| place(letter).or_else(|| place(letter.nfd().next()?));
        let word: String = word.nfkc().collect();
        let letters = word.chars().flat_map(char::to_lowercase);
        let letters = letters.filter(|letter| letter.is_alphanumeric());
        letters.filter_map(known).collect()
    }

    /// Finds the lines in what the network said, `wide` numbers for each step.
    pub fn find(&self, said: &[f32], wide: usize, lines: &[Line]) -> Option<Vec<Sung>> {
        let gap = Token {
            letter: self.gap,
            steps: 0..usize::MAX,
            since: 0,
        };
        let mut tokens = vec![gap.clone()];
        // For each line its words, each as the places of its letters among the tokens.
        let mut places = Vec::new();
        // Silence costs nothing by itself. So a short word would go wherever something sounds a
        // little like it, seconds away from the others, and a line that is sung twice to either
        // of the two. That is why every second costs, from the one at which a line is expected or
        // begins to its last word.
        for line in lines {
            let due = step(line.due);
            let begin = tokens.len();
            tokens[begin - 1].since = due;
            let mut words = Vec::new();
            for word in &line.words {
                let first = tokens.len();
                tokens.extend(self.spell(word).into_iter().map(|letter| Token {
                    letter,
                    steps: step(line.from)..step(line.to),
                    since: 0,
                }));
                words.push(first..tokens.len());
                if tokens.len() > first {
                    tokens.push(gap.clone());
                }
            }
            if let Some(first) = tokens.get_mut(begin) {
                first.since = due;
            }
            places.push(words);
        }
        // After the last word nothing is waited for.
        if let Some(last) = tokens.last_mut() {
            last.since = usize::MAX;
        }
        let ways = through(said, wide, self.blank, &tokens)?;
        // The best moment of a letter says how much it was heard.
        let heard = |i: usize| {
            let at = ways[i]
                .clone()
                .map(|step| said[step * wide + tokens[i].letter]);
            f64::from(at.fold(f32::NEG_INFINITY, f32::max).exp())
        };
        let sung = |(line, words): (&Line, Vec<Range<usize>>)| {
            let begins = |its: &Range<usize>| its.clone().next().map(|i| second(ways[i].start));
            // A word of which nothing can be heard goes with the one after it, the last one with
            // the one before.
            let last = words.iter().rev().find_map(begins);
            let mut next = last.unwrap_or(line.from);
            let mut times = Vec::new();
            for its in words.iter().rev() {
                next = begins(its).unwrap_or(next);
                times.push(next);
            }
            times.reverse();
            let letters: Vec<f64> = words.into_iter().flatten().map(heard).collect();
            Sung {
                words: times,
                sure: letters.iter().sum::<f64>() / letters.len().max(1) as f64,
            }
        };
        Some(lines.iter().zip(places).map(sung).collect())
    }
}

/// What comes before the recording is its beginning.
fn step(second: f64) -> usize {
    (second * f64::from(RATE) / STEP as f64) as usize
}

fn second(step: usize) -> f64 {
    step as f64 * STEP as f64 / f64::from(RATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alphabet() -> Alphabet {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        Alphabet::open(&folder.join("vocab.json")).expect("it is a good file")
    }

    /// What a network would say that hears these letters, each in one step, and is `sure` of them.
    fn heard(letters: &str, sure: f32) -> Vec<f32> {
        let alphabet = alphabet();
        let wide = alphabet.places.len();
        let step = |letter: char| {
            let place = match letter {
                ' ' => alphabet.gap,
                '.' => alphabet.blank,
                letter => alphabet.places[&letter.to_string()],
            };
            let rest = (1.0 - sure) / (wide - 1) as f32;
            (0..wide).map(move |i| if i == place { sure } else { rest }.ln())
        };
        letters.chars().flat_map(step).collect()
    }

    fn line(words: &[&str], from: f64, to: f64) -> Line {
        Line {
            words: words.iter().map(|word| word.to_string()).collect(),
            from,
            to,
            due: from,
        }
    }

    #[test]
    fn a_word_is_spelled_with_the_letters_that_the_network_knows() {
        let alphabet = alphabet();
        let spell = |word| alphabet.spell(word);
        let (a, d, s, soft, one) = (2, 4, 9, 10, 11);
        assert_eq!(spell("sad"), [s, a, d]);
        assert_eq!(spell("Šá,d!"), [soft, a, d], "á is not known, š is");
        assert_eq!(spell("s\u{30c}a"), [soft, a], "written as two signs");
        assert_eq!(spell("1sxa"), [one, s, a], "x is not known at all");
        assert_eq!(
            spell("|"),
            [] as [usize; 0],
            "the sign for a gap is no letter"
        );
    }

    #[test]
    fn a_word_begins_only_behind_the_gap_after_the_one_before() {
        let steps = [(" s", 0.9), ("a", 0.6), (" ", 0.9), ("a", 0.5), (" ", 0.9)];
        let said: Vec<f32> = steps
            .iter()
            .flat_map(|(its, sure)| heard(its, *sure))
            .collect();
        let found = |words: &[&str]| {
            let sung = alphabet().find(&said, 12, &[line(words, 0.0, 1.0)]);
            sung.expect("it fits").remove(0).words
        };
        assert_eq!(found(&["s", "a"]), [0.02, 0.08]);
        assert_eq!(found(&["sa"]), [0.02]);
    }

    #[test]
    fn the_words_begin_where_their_letters_are_heard() {
        let said = heard("...  aa.b. .do.  sa.. ", 0.9);
        let lines = [line(&["áb", "do"], 0.0, 0.3), line(&["sa"], 0.2, 1.0)];
        let sung = alphabet().find(&said, 12, &lines).expect("they fit");
        let words: Vec<_> = sung.iter().map(|one| one.words.clone()).collect();
        assert_eq!(words, [vec![0.1, 0.24], vec![0.34]]);
        for one in sung {
            assert!((one.sure - 0.9).abs() < 1e-6, "{}", one.sure);
        }
    }

    #[test]
    fn a_line_is_looked_for_only_in_its_seconds() {
        let said = heard(".ab...........ab....", 0.9);
        let find = |from, to| {
            let sung = alphabet().find(&said, 12, &[line(&["ab"], from, to)]);
            sung.expect("it fits")[0].words[0]
        };
        assert_eq!(find(-1.0, 0.2), 0.02);
        assert_eq!(find(0.2, 9.0), 0.28);
        assert_eq!(find(0.02, 0.06), 0.02);
        assert_eq!(find(0.28, 0.32), 0.28);
    }

    #[test]
    fn the_words_of_a_line_stay_together() {
        // An "s" that is heard a little better three seconds before the one at the "a". Neither is
        // clear: to pass over a clear one is worth more than three seconds.
        let find = |early, late, lines: &[Line]| {
            let far = ".".repeat(150);
            let steps = [(" ", 0.9), ("s", early), (&far, 0.9)];
            let steps = steps.into_iter().chain([("s", late), (" a .", 0.9)]);
            let said: Vec<f32> = steps.flat_map(|(its, sure)| heard(its, sure)).collect();
            let sung = alphabet().find(&said, 12, lines).expect("they fit");
            let words = sung.into_iter().flat_map(|one| one.words);
            words.collect::<Vec<_>>()
        };
        let due = |words, due| Line {
            due,
            ..line(words, 0.0, 9.0)
        };
        let one = [due(&["s", "a", "–"], 3.0)];
        assert_eq!(find(0.6, 0.5, &one), [3.04, 3.08, 3.08]);
        let there = find(0.999, 0.0005, &one);
        assert_eq!(there, [0.02, 3.08, 3.08], "it is only there");
        // Between two lines there may be any time, until the next one is expected.
        let two = [due(&["s", "–"], 3.0), due(&["a"], 3.0)];
        assert_eq!(find(0.6, 0.5, &two), [0.02, 0.02, 3.08]);
    }

    #[test]
    fn a_line_that_is_sung_twice_is_taken_where_it_is_expected() {
        let far = ".".repeat(200);
        let steps = [(" sa ", 0.8), (&far, 0.9), (" sa ", 0.9)];
        let said: Vec<f32> = steps
            .iter()
            .flat_map(|(its, sure)| heard(its, *sure))
            .collect();
        let find = |due| {
            let line = Line {
                due,
                ..line(&["sa"], 0.0, 9.0)
            };
            let sung = alphabet().find(&said, 12, &[line]).expect("it fits");
            sung[0].words[0]
        };
        assert_eq!(find(0.0), 0.02);
        assert_eq!(find(-1.0), 0.02);
        assert_eq!(find(4.0), 4.1);
    }

    #[test]
    fn what_is_not_heard_has_its_place_and_is_not_sure() {
        let said = heard("..ab....do........", 0.9);
        let lines = [line(&["ab", "do"], 0.0, 1.0), line(&["sem"], 0.0, 1.0)];
        let sung = alphabet().find(&said, 12, &lines).expect("they fit");
        assert_eq!(sung[0].words, [0.04, 0.16]);
        assert!((sung[0].sure - 0.9).abs() < 1e-6, "{sung:?}");
        assert!(sung[1].words[0] > 0.18 && sung[1].sure < 0.1, "{sung:?}");
        let half = [line(&["ab", "sem"], 0.0, 0.16)];
        let half = alphabet().find(&said, 12, &half).expect("it fits");
        let some = (2.0 * 0.9 + 3.0 * 0.1 / 11.0) / 5.0;
        assert!((half[0].sure - some).abs() < 1e-6, "{half:?}");
    }

    #[test]
    fn a_word_without_letters_goes_with_the_one_beside_it() {
        let said = heard("..ab. do..", 0.9);
        let find = |words: &[&str]| {
            let sung = alphabet().find(&said, 12, &[line(words, 0.01, 1.0)]);
            sung.expect("it fits").remove(0)
        };
        let words = |words| find(words).words;
        assert_eq!(
            words(&["–", "ab", "–", "–", "do", "–"]),
            [0.04, 0.04, 0.12, 0.12, 0.12, 0.12]
        );
        let nothing = find(&["–", "…"]);
        assert_eq!((nothing.words, nothing.sure), (vec![0.01, 0.01], 0.0));
    }

    #[test]
    fn a_line_without_words_and_a_song_without_lines_are_no_trouble() {
        let said = heard("..ab..", 0.9);
        let find = |lines: &[Line]| alphabet().find(&said, 12, lines);
        let nothing = Sung {
            words: Vec::new(),
            sure: 0.0,
        };
        assert_eq!(find(&[line(&[], 0.0, 1.0)]), Some(vec![nothing]));
        assert_eq!(find(&[]), Some(Vec::new()));
    }

    #[test]
    fn lines_that_do_not_fit_are_not_found() {
        let said = heard("..ab..", 0.9);
        let find = |lines: &[Line]| alphabet().find(&said, 12, lines);
        assert_eq!(
            find(&[line(&["ab"], 0.0, 0.02)]),
            None,
            "two letters in one step"
        );
        assert_eq!(
            find(&[line(&["ab"], 5.0, 6.0)]),
            None,
            "after the recording"
        );
        let late = [line(&["ab"], 0.08, 0.12), line(&["do"], 0.0, 0.08)];
        assert_eq!(find(&late), None, "one before the other");
        assert_eq!(alphabet().find(&[], 12, &[line(&["ab"], 0.0, 1.0)]), None);
    }

    #[test]
    fn a_file_that_is_no_alphabet_says_so() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let open = |name: &str| match Alphabet::open(&folder.join(name)) {
            Err(problem) => problem.to_string(),
            Ok(_) => panic!("{name} is no alphabet"),
        };
        assert!(open("nothing.json").contains("nothing.json: "));
        assert!(open("make.py").contains("make.py: invalid type"));
    }
}
