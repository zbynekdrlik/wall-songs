//! What is heard in made-up music. The table in full, with the delays: `cargo run --release -p
//! ws-sound --example measure`.

mod band;

use band::{Mix, RATE, Score, crash, kick, noise, pad, pieces, sine, snare, times};
use std::ops::Range;
use ws_model::{Hits, Sound};
use ws_sound::Ear;

/// Every value of a sound, one after each step.
fn hear(samples: &[f32]) -> Vec<Sound> {
    let mut ear = Ear::new(RATE);
    samples.iter().filter_map(|s| ear.hear(*s)).collect()
}

/// The values at a moment, in seconds.
fn at(sounds: &[Sound], seconds: f64) -> Sound {
    sounds[(seconds * 375.0) as usize - 1]
}

fn mean(sounds: &[Sound], value: impl Fn(&Sound) -> f32) -> f32 {
    sounds.iter().map(value).sum::<f32>() / sounds.len() as f32
}

/// The new hits: when each was noticed, and when it is said to have been.
fn noticed(sounds: &[Sound], drum: impl Fn(&Sound) -> Hits) -> Vec<(f32, f32)> {
    let mut told = Vec::new();
    let mut last = f64::INFINITY;
    for (sound, i) in sounds.iter().zip(1..) {
        let Some(hit) = drum(sound).0[0] else {
            continue;
        };
        if hit.seconds < last {
            let now = f64::from(i) / 375.0;
            told.push((now as f32, (now - hit.seconds) as f32));
        }
        last = hit.seconds;
    }
    told
}

#[test]
fn every_drum_is_heard_and_the_rest_of_the_band_is_not_taken_for_one() {
    for piece in pieces() {
        let sounds = hear(&piece.sound);
        // A crash cymbal together with a bass drum has everything a snare has; strings that begin
        // and the first "s" of a voice after silence are the loudest there is at that moment.
        // Strings go up and down by themselves; under a hi-hat that can look like a ring.
        let (kicks, snares) = match piece.name {
            "the whole band" => (0, 2),
            "the band without a snare, with strings" => (0, 1),
            "slow strings" => (1, 0),
            "strings and a voice" => (1, 1),
            _ => (0, 0),
        };
        for (drum, hits, told, allowed, latest) in [
            (
                "bass drum",
                &piece.kicks,
                noticed(&sounds, |s| s.kick),
                kicks,
                46.0,
            ),
            (
                "snare",
                &piece.snares,
                noticed(&sounds, |s| s.snare),
                snares,
                20.0,
            ),
        ] {
            let score = Score::new(hits, &told);
            let what = format!("{drum} in {}: {score:?}", piece.name);
            assert_eq!(score.missed, 0, "{what}");
            assert!(score.invented.len() <= allowed, "{what}");
            let last = score.noticed.last().copied().unwrap_or_default();
            assert!(last < latest, "{what}");
            let middle = score.noticed.get(hits.len() / 2);
            assert!(middle.is_none_or(|ms| *ms < 25.0), "{what}");
            // Where it was is known better than when it was noticed.
            let off = score.off.get(hits.len() / 2);
            assert!(off.is_none_or(|ms| (-3.0..15.0).contains(ms)), "{what}");
        }
    }
}

#[test]
fn every_tone_moves_its_own_value() {
    for (hertz, expected) in [(60.0, 0), (550.0, 1), (5_000.0, 2)] {
        let mut mix = Mix::silence(3.0);
        mix.add(0.0, 0.3, &sine(hertz, 3.0));
        let sound = at(&hear(&mix.0), 2.5);
        let values = [sound.low, sound.mid, sound.high];
        for (i, value) in values.iter().enumerate() {
            if i == expected {
                assert!(*value > 0.95, "{hertz} Hz: {values:?}");
            } else {
                assert!(*value < 0.1, "{hertz} Hz: {values:?}");
            }
        }
        assert!(sound.level > 0.95, "{hertz} Hz: {}", sound.level);
    }
}

#[test]
fn silence_and_the_noise_of_an_empty_stage_are_nothing() {
    assert!(hear(&[0.0; 96_000]).iter().all(|s| *s == Sound::SILENCE));
    let mut hiss = noise(30.0, 3);
    // 70 dB under full scale.
    hiss.iter_mut().for_each(|s| *s *= 0.000_3);
    let sounds = hear(&hiss);
    assert!(sounds.iter().all(|s| *s == Sound::SILENCE));

    // After music the values go down to nothing, and what is over stays over.
    let mut mix = Mix::silence(6.0);
    mix.add(0.0, 0.5, &kick());
    let sounds = hear(&mix.0);
    let end = at(&sounds, 5.9);
    assert!(end.low < 1e-6 && end.level < 1e-6, "{end:?}");
    let Some(hit) = end.kick.0[0] else {
        panic!("{end:?}");
    };
    assert!((hit.seconds - 5.9).abs() < 0.015, "{hit:?}");
    assert_eq!(end.kick.0[1], None);
}

#[test]
fn a_quiet_song_moves_everything_as_much_as_a_loud_one() {
    let mut pieces = pieces().into_iter();
    let band = pieces.find(|p| p.name == "the whole band").unwrap();
    let loud = hear(&band.sound);
    // 10 dB quieter.
    let quiet: Vec<f32> = band.sound.iter().map(|s| s * 0.316).collect();
    let quiet = hear(&quiet);
    // The first beats set the measure.
    let settled = 2 * 375;
    for (loud, quiet) in loud[settled..].iter().zip(&quiet[settled..]) {
        let pairs = [
            (loud.low, quiet.low),
            (loud.mid, quiet.mid),
            (loud.high, quiet.high),
            (loud.level, quiet.level),
        ];
        for (loud, quiet) in pairs {
            assert!((loud - quiet).abs() < 0.02, "{loud} {quiet}");
        }
    }
    for drum in [|s: &Sound| s.kick, |s: &Sound| s.snare] {
        let settled = |sounds| noticed(sounds, drum)[2..].to_vec();
        assert_eq!(settled(&loud), settled(&quiet));
    }
}

#[test]
fn a_quiet_song_after_a_loud_one_has_its_motion_back_after_twenty_seconds() {
    let mut mix = Mix::silence(40.0);
    mix.each(&times(0.0, 0.5, 20), 0.6, &kick());
    mix.each(&times(10.0, 0.5, 60), 0.06, &kick());
    let sounds = hear(&mix.0);
    let strongest = |from: usize, to: usize| {
        let part = &sounds[from * 375..to * 375];
        part.iter().map(|s| s.low).fold(0.0, f32::max)
    };
    assert_eq!(strongest(5, 6), 1.0);
    assert!(strongest(11, 12) < 0.1, "{}", strongest(11, 12));
    assert!((0.3..0.7).contains(&strongest(20, 21)));
    assert!(strongest(32, 33) > 0.95, "{}", strongest(32, 33));
}

#[test]
fn a_hit_goes_up_at_once_and_down_before_the_next_one() {
    let mut mix = Mix::silence(4.0);
    mix.each(&times(0.5, 0.5, 6), 0.5, &kick());
    let sounds = hear(&mix.0);
    assert!(at(&sounds, 1.99).low < 0.3, "{}", at(&sounds, 1.99).low);
    let after = |ms: f64| at(&sounds, 2.0 + ms / 1000.0).low;
    assert!(after(10.0) > 0.4, "{}", after(10.0));
    assert!(after(20.0) > 0.8, "{}", after(20.0));
    // The next picture still shows most of it.
    assert!(after(60.0) > 0.8, "{}", after(60.0));
}

#[test]
fn the_mood_tells_a_verse_from_a_chorus() {
    // A verse of strings alone, a chorus with drums, the verse again.
    let chord = [220.0, 277.2, 329.6];
    let mut mix = Mix::silence(48.0);
    mix.add(0.0, 0.1, &pad(&chord, 48.0));
    let beats = times(16.0, 0.5, 32);
    mix.each(&beats, 0.5, &kick());
    mix.each(&beats, 0.4, &snare());
    mix.each(&times(16.0, 2.0, 8), 0.4, &crash());
    let sounds = hear(&mix.0);
    let mood = |from: usize| mean(&sounds[from * 375..(from + 4) * 375], |s| s.mood);
    let (verse, chorus, again) = (mood(10), mood(26), mood(40));
    assert!(chorus > 0.85, "{chorus}");
    assert!(verse < 0.65 && again < 0.65, "{verse} {again}");
    // It is slow: the first beat of the chorus does not change it yet.
    let first = at(&sounds, 16.1).mood - at(&sounds, 15.9).mood;
    assert!(first < 0.3, "{first}");
}

#[test]
fn the_mood_hears_what_is_between_the_hits() {
    // The same bass drum all the time. It is the loudest there is, so what the band plays between
    // its hits adds little to the loudness, but it is what makes the chorus.
    let mut mix = Mix::silence(48.0);
    mix.each(&times(0.0, 0.5, 96), 0.7, &kick());
    let chord = [146.8, 220.0, 277.2, 329.6];
    mix.add(0.0, 0.02, &pad(&chord, 48.0));
    mix.add(16.0, 0.2, &pad(&chord, 16.0));
    let sounds = hear(&mix.0);
    let mood = |from: usize| mean(&sounds[from * 375..(from + 4) * 375], |s| s.mood);
    let (verse, chorus, again) = (mood(10), mood(26), mood(40));
    assert!(chorus > 0.8, "{chorus}");
    assert!(verse < 0.5 && again < 0.5, "{verse} {again}");
}

/// The part of the sounds between two moments, in seconds.
fn seconds(sounds: &[Sound], part: Range<usize>) -> &[Sound] {
    &sounds[part.start * 375..part.end * 375]
}

#[test]
fn a_stop_of_the_band_does_not_change_the_mood() {
    let mut mix = Mix::silence(40.0);
    mix.each(&times(0.0, 0.5, 80), 0.5, &kick());
    mix.each(&times(0.5, 1.0, 40), 0.4, &snare());
    mix.add(0.0, 0.25, &pad(&[220.0, 277.2, 329.6, 440.0], 40.0));
    // Two beats without anybody, and then everybody is gone.
    let samples = |s: usize| s * RATE as usize;
    mix.0[samples(20)..samples(21)].fill(0.0);
    mix.0[samples(30)..].fill(0.0);
    let sounds = hear(&mix.0);
    let before = at(&sounds, 20.0).mood;
    let least = seconds(&sounds, 20..25).iter().map(|s| s.mood);
    let least = least.fold(1.0, f32::min);
    assert!(before > 0.85 && least > before - 0.05, "{before} {least}");
    assert!(at(&sounds, 31.9).mood > before - 0.05, "it may go on");
    assert!(at(&sounds, 39.9).mood < 0.05, "it does not");
}

#[test]
fn drums_alone_are_no_calm_part() {
    // Between the drums there is nothing, but they are 10 dB louder than the strings.
    let strings = pad(&[220.0, 277.2, 329.6, 440.0], 16.0);
    let mut mix = Mix::silence(48.0);
    mix.add(0.0, 0.15, &strings);
    mix.each(&times(16.0, 0.5, 32), 0.6, &kick());
    mix.each(&times(16.5, 1.0, 16), 0.5, &snare());
    mix.add(32.0, 0.15, &strings);
    let sounds = hear(&mix.0);
    let mood = |part| mean(seconds(&sounds, part), |s| s.mood);
    let (strings, drums, again) = (mood(10..14), mood(26..30), mood(42..46));
    assert!(drums > 0.85, "{drums}");
    assert!(strings < 0.75 && again < 0.75, "{strings} {again}");
}

#[test]
fn a_song_that_begins_softly_begins_calmly() {
    // Deep strings that come and go, 30 dB under the band that follows.
    let mut mix = Mix::silence(20.0);
    mix.each(
        &times(0.0, 1.0, 12),
        0.009,
        &pad(&[82.4, 110.0, 164.8], 0.5),
    );
    mix.each(&times(12.0, 0.5, 16), 0.5, &kick());
    mix.each(&times(12.5, 1.0, 8), 0.4, &snare());
    let sounds = hear(&mix.0);
    let before = &sounds[..12 * 375 - 1];
    let most = |value: fn(&Sound) -> f32| before.iter().map(value).fold(0.0, f32::max);
    let values: [fn(&Sound) -> f32; 5] =
        [|s| s.low, |s| s.mid, |s| s.high, |s| s.level, |s| s.mood];
    let most = values.map(most);
    assert!(most.iter().all(|value| *value < 0.35), "{most:?}");
    let last = before.last().unwrap();
    assert_eq!((last.kick, last.snare), (Hits::default(), Hits::default()));
    // The band is there at once.
    let first = at(&sounds, 12.05);
    assert!(first.low > 0.9 && first.level > 0.9, "{first:?}");
    assert_eq!(first.kick.0[0].map(|hit| hit.strength), Some(1.0));
}

#[test]
fn hits_are_counted_from_the_newest_and_grow_older() {
    let mut mix = Mix::silence(4.0);
    for (at, gain) in [(0.5, 0.5), (1.0, 0.5), (1.5, 0.35), (2.0, 0.5), (2.5, 0.5)] {
        mix.add(at, gain, &kick());
    }
    let sounds = hear(&mix.0);
    let hits = |seconds| at(&sounds, seconds).kick.0;
    let [Some(third), Some(second), Some(first), None] = hits(1.7) else {
        panic!("{:?}", hits(1.7));
    };
    assert!((third.seconds - 0.2).abs() < 0.015, "{third:?}");
    assert!((second.seconds - 0.7).abs() < 0.015, "{second:?}");
    assert!((first.seconds - 1.2).abs() < 0.015, "{first:?}");
    assert_eq!((first.strength, second.strength), (1.0, 1.0));
    // 3 dB quieter.
    assert!((third.strength - 0.7).abs() < 0.05, "{third:?}");
    let ages = hits(3.0).map(|hit| hit.unwrap().seconds);
    for (age, expected) in ages.iter().zip([0.5, 1.0, 1.5, 2.0]) {
        assert!((age - expected).abs() < 0.015, "{ages:?}");
    }
}

#[test]
fn soft_drums_have_soft_hits() {
    // The bass drum alone, softer and softer: the limit is a little under the quietest music.
    let strength = |gain: f32| {
        let mut mix = Mix::silence(4.0);
        mix.each(&times(0.5, 0.5, 6), gain, &kick());
        let hit = at(&hear(&mix.0), 3.9).kick.0[0];
        hit.map(|hit| hit.strength)
    };
    assert_eq!(strength(0.05), Some(1.0));
    let soft = strength(0.02).unwrap();
    assert!((0.45..0.5).contains(&soft), "{soft}");
    assert_eq!(strength(0.01), None, "no drum any more");
}

#[test]
fn another_rate_of_samples_hears_the_same() {
    let mut mix = Mix::silence(4.0);
    mix.each(&times(0.5, 0.5, 6), 0.5, &kick());
    mix.each(&times(0.75, 0.5, 6), 0.4, &snare());
    let usual = hear(&mix.0);
    // Every sample twice is the same sound at 96 kHz, but for what is above all hearing.
    let mut ear = Ear::new(96_000);
    let twice = mix.0.iter().flat_map(|s| [*s, *s]);
    let twice: Vec<Sound> = twice.filter_map(|s| ear.hear(s)).collect();
    assert_eq!(twice.len(), usual.len());
    assert_eq!(ear.step(), 1.0 / 375.0);
    for (usual, twice) in usual.iter().zip(&twice) {
        assert!((usual.low - twice.low).abs() < 0.02);
        assert!((usual.high - twice.high).abs() < 0.05);
    }
    let count = |sounds: &[Sound]| {
        let kicks = noticed(sounds, |s| s.kick).len();
        (kicks, noticed(sounds, |s| s.snare).len())
    };
    assert_eq!(count(&usual), (6, 6));
    assert_eq!(count(&twice), (6, 6));
}
