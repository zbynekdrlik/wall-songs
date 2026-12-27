//! The likeliest way of letters through what the network said.

use std::ops::Range;

/// A letter that must be passed, and the steps in which it may be.
#[derive(Debug, Clone)]
pub struct Token {
    pub letter: usize,
    pub steps: Range<usize>,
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
    // Whether the blank before a token may be left out.
    let can_skip =
        |station: usize| station % 2 == 1 && station > 2 && letter(station) != letter(station - 2);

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
            (before + said[letter(station)], back)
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
