//! Whether two recordings of one time are of the same music: what the hall heard, and the drums.
//!
//! A hit of a drum makes the high tones louder within a few milliseconds. Where the band is heard
//! they get louder at the same moments in both recordings; in other music they do it when they
//! want. Only the high tones are compared, because the bass and the voices hide the deep ones.

use crate::filter::{Filter, between, decibels};
use crate::pieces::{Cut, join};

/// Under this the two do not go together. In 22 recordings of the band it was 0.26 at least, in 16
/// of other music 0.05 at most.
pub const ALIKE: f64 = 0.12;
/// The high tones, in hertz.
const HIGH: [f64; 2] = [3_000.0, 12_000.0];
/// Seconds from one look at the strength to the next.
const STEP: f64 = 0.005;
/// So many steps the hall can be ahead of the drums, and behind them: they went through other
/// devices.
const AHEAD: usize = 12;
const BEHIND: usize = 32;
/// Weaker than this is silence, as a mean square.
const SILENCE: f64 = 1e-7;
/// So many decibels in two steps are a hit. Noise does not get that much louder.
const HIT: f64 = 4.0;
/// From fewer steps with a hit nobody can tell.
const FEW: usize = 8;

/// How well what the hall heard goes with the drums in some pieces of a song, from 0 to 1. `None`
/// when there are no drums in them.
pub fn alike(pieces: &[[Vec<Cut>; 2]]) -> Result<Option<f64>, String> {
    let (mut together, mut hits) = ([0.0; AHEAD + 1 + BEHIND], 0);
    let mut squares = [0.0; 2];
    for [hall, drums] in pieces {
        let (hall, drums) = (rises(hall)?, rises(drums)?);
        let drums: Vec<f64> = drums.iter().map(|rise| (rise - HIT).max(0.0)).collect();
        let struck = drums.iter().filter(|rise| **rise > 0.0).count();
        // Where no drum is hit the hall says nothing.
        if struck == 0 {
            continue;
        }
        hits += struck;
        let [hall, drums] = [hall, drums].map(around_nothing);
        for (sum, list) in squares.iter_mut().zip([&hall, &drums]) {
            *sum += list.iter().map(|rise| rise * rise).sum::<f64>();
        }
        for (place, sum) in together.iter_mut().enumerate() {
            let hall = hall.iter().skip(place.saturating_sub(AHEAD));
            let drums = drums.iter().skip(AHEAD.saturating_sub(place));
            *sum += hall.zip(drums).map(|(hall, drum)| hall * drum).sum::<f64>();
        }
    }
    if hits < FEW {
        return Ok(None);
    }
    let most = together.into_iter().fold(0.0, f64::max);
    let whole: f64 = squares.map(f64::sqrt).iter().product();
    // A hall without a sound goes with nothing.
    Ok(Some(if whole > 0.0 { most / whole } else { 0.0 }))
}

/// By how many decibels the high tones got louder in two steps, at every step.
fn rises(cuts: &[Cut]) -> Result<Vec<f64>, String> {
    let mut sound = join(cuts)?;
    let rate = f64::from(sound.rate);
    if rate <= 2.0 * HIGH[1] {
        return Err(format!("{rate} samples a second have no high tones"));
    }
    let each = (rate * STEP) as usize * sound.channels;
    let mut filters = between(HIGH[0], HIGH[1], rate);
    let mut loud = Vec::new();
    loop {
        let (mut square, mut heard, mut sum) = (0.0, 0, 0.0);
        for sample in sound.samples.by_ref().take(each) {
            sum += f64::from(sample.map_err(|e| e.to_string())?);
            heard += 1;
            if heard % sound.channels == 0 {
                let mean = sum / sound.channels as f64;
                let high = filters.iter_mut().fold(mean, |s, f: &mut Filter| f.pass(s));
                square += high * high;
                sum = 0.0;
            }
        }
        if heard < each {
            break;
        }
        let mean = square / (each / sound.channels) as f64;
        loud.push(decibels(mean.max(SILENCE).sqrt()));
    }
    let rises = loud.windows(3).map(|three| (three[2] - three[0]).max(0.0));
    Ok(rises.collect())
}

/// The list with its mean taken away.
fn around_nothing(mut list: Vec<f64>) -> Vec<f64> {
    let mean = list.iter().sum::<f64>() / list.len().max(1) as f64;
    list.iter_mut().for_each(|value| *value -= mean);
    list
}
