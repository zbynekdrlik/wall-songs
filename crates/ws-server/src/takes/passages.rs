//! How the band played each passage of a song. The dynamics of what the wall shows are drafted from
//! that.

use super::{Playback, Sounding};
use ws_model::Hits;
use ws_sound::power;

/// The loudness is measured in so many parts of a beat.
const FINE: f64 = 4.0;
/// How often somebody looks whether a drum was hit, in a second.
const LOOKS: f64 = 50.0;
/// Two hits of a drum are further apart than that, in seconds.
const APART: f64 = 1.0 / 32.0;
/// What is quieter than this under the loudest place, in decibels, is as good as silence.
const SILENCE: f64 = -40.0;

/// A passage of a song as it was played.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Played {
    pub from: f64,
    pub to: f64,
    /// How loud its first and its second half were, in decibels under the loudest half of the song.
    pub loud: [f64; 2],
    /// Hits of the bass drum and the snare in a beat. `None` without a sound of the drums.
    pub hits: Option<f64>,
}

/// The passages that begin at these beats, one after the other. `None` where the recording has less
/// than the half of one.
pub fn passages(
    sounding: &Sounding,
    playback: &Playback,
    begins: &[f64],
) -> Result<Vec<Option<Played>>, String> {
    let (from, to) = (sounding.from, sounding.to);
    let parts = ((to - from) * FINE).ceil().max(1.0);
    let power = power(&sounding.cuts, parts as usize)?;
    let mean = |a: f64, b: f64| {
        let place = |beat: f64| ((beat - from) / (to - from) * parts).round();
        let its = &power[place(a) as usize..place(b) as usize];
        its.iter().sum::<f64>() / its.len().max(1) as f64
    };
    let ends = begins.iter().skip(1).copied().chain([to]);
    let its = begins.iter().zip(ends).map(|(begin, end)| {
        // The band can be stopped before the end of a passage.
        let (a, b) = (begin.max(from), end.min(to));
        let is_there = end > *begin && b - a >= (end - begin) / 2.0;
        let middle = f64::midpoint(a, b);
        is_there.then(|| (a, b, [mean(a, middle), mean(middle, b)]))
    });
    let its: Vec<_> = its.collect();
    let all = its.iter().flatten().flat_map(|(.., loud)| *loud);
    let most = all.fold(f64::MIN_POSITIVE, f64::max);
    let under = |power: f64| (10.0 * (power / most).log10()).max(SILENCE);
    let played = |(from, to, loud): (f64, f64, [f64; 2])| Played {
        from,
        to,
        loud: loud.map(under),
        hits: hits(playback, from, to),
    };
    Ok(its.into_iter().map(|one| one.map(played)).collect())
}

/// How often the drums hit in a beat.
fn hits(playback: &Playback, from: f64, to: f64) -> Option<f64> {
    let [begin, end] = [from, to].map(|beat| beat * 60.0 / playback.bpm);
    let looks = ((end - begin) * LOOKS) as u32;
    let looks = (0..looks).map(|look| begin + f64::from(look) / LOOKS);
    // A hit is noticed a moment after it was, so it is known by its own second.
    let noticed = looks.map(|at| {
        let [now, _] = playback.sounds(at)?;
        let drums = [now.kick, now.snare];
        Some(drums.map(|Hits([hit, ..])| hit.map(|hit| at - hit.seconds)))
    });
    let noticed: Vec<[Option<f64>; 2]> = noticed.collect::<Option<_>>()?;
    let of = |drum: usize| after(begin, noticed.iter().filter_map(|now| now[drum]));
    let count: u32 = [0, 1].into_iter().map(of).sum();
    Some(f64::from(count) / (to - from))
}

/// How many hits there are after a moment. Each is told again until the next one.
fn after(moment: f64, told: impl Iterator<Item = f64>) -> u32 {
    let mut last = moment - APART;
    let mut count = 0;
    for hit in told {
        if hit - last > APART {
            last = hit;
            count += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hit_after_the_moment_counts_once() {
        let count = |told: &[f64]| after(1.0, told.iter().copied());
        assert_eq!(count(&[]), 0);
        assert_eq!(count(&[0.5, 1.0]), 0, "it was before");
        assert_eq!(count(&[0.5, 1.01, 1.01, 1.012, 1.5, 1.5]), 2);
        // Closer than that it is the same one, measured again.
        assert_eq!(count(&[2.0, 2.0 + APART, 2.0 + 2.0 * APART]), 2);
    }
}
