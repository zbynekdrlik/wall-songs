//! The likeliest way of letters through what the network said.

use crate::{STEP, sound::RATE};
use std::ops::Range;

/// What a second costs, as a logarithm like all that the network says. With 1 there were still
/// texts of the band with words torn apart, with 3 none; sixteen public songs with notes that were
/// up to three seconds wrong were timed as well as without it.
const SECOND: f32 = 3.0;

/// A letter that must be passed, and the steps in which it may be.
#[derive(Debug, Clone)]
pub struct Token {
    pub letter: usize,
    pub steps: Range<usize>,
    /// From this step on it costs to wait for it.
    pub since: usize,
}

/// The steps in which each token is heard, when all come one after another. In every step there is
/// a letter or the blank, which may stand between any two letters and must between two of the
/// same. `None` when there is no such way.
pub fn through(
    said: &[f32],
    wide: usize,
    blank: usize,
    tokens: &[Token],
) -> Option<Vec<Range<usize>>> {
    // The stations of the way: blank, first token, blank, second token, …, blank.
    let count = 2 * tokens.len() + 1;
    let token = |station: usize| (station % 2 == 1).then(|| &tokens[station / 2]);
    let letter = |station| token(station).map_or(blank, |token| token.letter);
    let is_open = |station, step| token(station).is_none_or(|token| token.steps.contains(&step));
    // At a blank it is the token after it that is waited for.
    let cost = |station: usize, step| match tokens.get(station / 2) {
        Some(token) if token.since <= step => SECOND * STEP as f32 / RATE as f32,
        _ => 0.0,
    };
    // Whether the blank before a token may be left out.
    let can_skip = |station: usize| {
        let before = station.checked_sub(2).filter(|_| station % 2 == 1);
        before.is_some_and(|before| letter(station) != letter(before))
    };

    // How likely the best way to each station is, after the steps so far. Before the first step
    // it stands at the first station, and it may begin at the second.
    let mut best = vec![f32::NEG_INFINITY; count];
    // From how many stations back it came, in every step.
    let mut came = Vec::with_capacity(said.len() / wide * count);
    for (step, said) in said.chunks_exact(wide).enumerate() {
        let to = |station: usize| {
            if !is_open(station, step) {
                return (f32::NEG_INFINITY, 0);
            }
            let from = |back: usize| match station.checked_sub(back) {
                Some(from) if step > 0 => best[from],
                Some(0) => 0.0,
                _ => f32::NEG_INFINITY,
            };
            let ways = [(from(0), 0), (from(1), 1)];
            let skip = can_skip(station).then(|| (from(2), 2));
            let ways = ways.into_iter().chain(skip);
            let (before, back) = ways
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .expect("there are at least two");
            (before + said[letter(station)] - cost(station, step), back)
        };
        let next: Vec<(f32, u8)> = (0..count).map(to).collect();
        came.extend(next.iter().map(|(_, back)| *back));
        best = next.into_iter().map(|(likely, _)| likely).collect();
    }

    // It ends at the last token or at the blank after it.
    let ends = (count.saturating_sub(2)..count).max_by(|a, b| best[*a].total_cmp(&best[*b]));
    let mut station = ends.filter(|end| best[*end] > f32::NEG_INFINITY)?;
    let mut heard = vec![0..0; tokens.len()];
    for (step, came) in came.chunks_exact(count).enumerate().rev() {
        if station % 2 == 1 {
            let its = &mut heard[station / 2];
            *its = step..its.end.max(step + 1);
        }
        station -= usize::from(came[station]);
    }
    Some(heard)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was said: for each step the letters that were heard in it, `_` for the blank.
    fn said(steps: &[&[(char, f32)]]) -> Vec<f32> {
        let mut said = Vec::new();
        for step in steps {
            for letter in ['_', 'a', 'b'] {
                let its = step.iter().find(|(its, _)| *its == letter);
                said.push(its.map_or(0.01_f32, |(_, much)| *much).ln());
            }
        }
        said
    }

    fn tokens(letters: &[usize]) -> Vec<Token> {
        let token = |letter: &usize| Token {
            letter: *letter,
            steps: 0..usize::MAX,
            since: usize::MAX,
        };
        letters.iter().map(token).collect()
    }

    const A: &[(char, f32)] = &[('a', 0.9)];
    const B: &[(char, f32)] = &[('b', 0.9)];
    const NONE: &[(char, f32)] = &[('_', 0.9)];

    #[test]
    fn every_letter_is_passed_up_to_the_last_one() {
        let heard = through(&said(&[A, A, B]), 3, 0, &tokens(&[1, 2]));
        assert_eq!(heard, Some(vec![0..2, 2..3]));
        let heard = through(&said(&[NONE, A, NONE, B, NONE]), 3, 0, &tokens(&[1, 2]));
        assert_eq!(heard, Some(vec![1..2, 3..4]));
        // Also when it was hardly heard.
        let heard = through(&said(&[A, A, A]), 3, 0, &tokens(&[1, 2]));
        assert_eq!(heard, Some(vec![0..2, 2..3]));
        assert_eq!(through(&said(&[A]), 3, 0, &tokens(&[1, 2])), None);
    }

    #[test]
    fn the_same_letter_twice_has_a_blank_between() {
        let twice = tokens(&[1, 1]);
        assert_eq!(through(&said(&[A, A]), 3, 0, &twice), None);
        let heard = through(&said(&[A, A, A, A]), 3, 0, &twice).unwrap();
        assert!(heard[0].end < heard[1].start, "{heard:?}");
        assert_eq!((heard[0].start, heard[1].end), (0, 4));
    }

    #[test]
    fn a_letter_waits_for_its_time() {
        let mut both = tokens(&[1, 2]);
        both[1].steps = 2..3;
        let early = &[('b', 0.9), ('_', 0.05)];
        let steps: &[&[_]] = &[A, early, &[('b', 0.2), ('_', 0.7)], B];
        let heard = through(&said(steps), 3, 0, &both);
        assert_eq!(heard, Some(vec![0..1, 2..3]));
    }
}
