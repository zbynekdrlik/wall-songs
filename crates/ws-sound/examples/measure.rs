//! How well the drums are heard in made-up music: `cargo run --release -p ws-sound --example
//! measure`. With a WAV file as the argument: its hits and how its values are spread.

#[path = "../tests/band/mod.rs"]
mod band;

use band::{RATE, Score, pieces};
use std::time::Instant;
use ws_model::{Hits, Sound};
use ws_sound::{Ear, Recorded};

fn main() -> Result<(), String> {
    match std::env::args().nth(1) {
        Some(file) => file_of_sound(&file),
        None => {
            made_up();
            Ok(())
        }
    }
}

fn made_up() {
    println!("| Music | Drum | Hits | Missed | Invented, at s | Noticed after ms: middle, last |");
    println!("|---|---|---|---|---|---|");
    let mut heard = 0.0;
    let mut took = 0.0;
    for piece in pieces() {
        let start = Instant::now();
        let mut ear = Ear::new(RATE);
        let sounds: Vec<Sound> = piece.sound.iter().filter_map(|s| ear.hear(*s)).collect();
        took += start.elapsed().as_secs_f64();
        heard += piece.sound.len() as f64 / f64::from(RATE);
        for (drum, hits, told) in [
            ("bass drum", &piece.kicks, noticed(&sounds, |s| s.kick)),
            ("snare", &piece.snares, noticed(&sounds, |s| s.snare)),
        ] {
            let score = Score::new(hits, &told);
            let times = &score.noticed;
            let middle = times.get(times.len() / 2).copied().unwrap_or_default();
            println!(
                "| {} | {drum} | {} | {} | {:?} | {middle:.0}, {:.0} |",
                piece.name,
                hits.len(),
                score.missed,
                score.invented,
                times.last().copied().unwrap_or_default(),
            );
        }
    }
    println!("\n{:.2} ms for a second of sound", took / heard * 1000.0);
}

/// The new hits: when each was noticed, and when it is said to have been.
fn noticed(sounds: &[Sound], drum: impl Fn(&Sound) -> Hits) -> Vec<(f32, f32)> {
    let step = Ear::new(RATE).step();
    let mut told = Vec::new();
    let mut last = f64::INFINITY;
    for (i, sound) in sounds.iter().enumerate() {
        let Some(hit) = drum(sound).0[0] else {
            continue;
        };
        if hit.seconds < last {
            let now = (i + 1) as f64 * step;
            told.push((now as f32, (now - hit.seconds) as f32));
        }
        last = hit.seconds;
    }
    told
}

fn file_of_sound(file: &str) -> Result<(), String> {
    let start = Instant::now();
    let sound = Recorded::read(file.as_ref())?;
    let length = sound.seconds();
    println!(
        "{length:.1} s of sound, read and heard in {:.2} s",
        start.elapsed().as_secs_f64()
    );
    let sounds: Vec<Sound> = (0..(length * 60.0) as usize)
        .map(|picture| sound.at(picture as f64 / 60.0))
        .collect();
    // Every hit is a hit of some picture: one that is newer than all those before it.
    for (name, drum) in [
        ("bass drum", (|s| s.kick) as fn(&Sound) -> Hits),
        ("snare", |s| s.snare),
    ] {
        let mut hits: Vec<f64> = Vec::new();
        for (picture, sound) in sounds.iter().enumerate() {
            if let Some(hit) = drum(sound).0[0] {
                let at = picture as f64 / 60.0 - hit.seconds;
                if hits.last().is_none_or(|last| at > last + 0.02) {
                    hits.push(at);
                }
            }
        }
        println!(
            "{name}: {} hits, {:.1} a minute",
            hits.len(),
            hits.len() as f64 / length * 60.0
        );
        let times: Vec<String> = hits.iter().map(|at| format!("{at:.2}")).collect();
        println!("  {}", times.join(" "));
    }
    println!("\nThe values at 60 pictures a second:");
    println!("       p5   p25  p50  p75  p95");
    for (name, value) in [
        ("low", (|s| s.low) as fn(&Sound) -> f32),
        ("mid", |s| s.mid),
        ("high", |s| s.high),
        ("level", |s| s.level),
        ("mood", |s| s.mood),
    ] {
        let mut all: Vec<f32> = sounds.iter().map(value).collect();
        all.sort_by(f32::total_cmp);
        let at = |share: f64| all[(share * (all.len() - 1) as f64) as usize];
        let [a, b, c, d, e] = [0.05, 0.25, 0.5, 0.75, 0.95].map(at);
        println!("{name:6} {a:.2} {b:.2} {c:.2} {d:.2} {e:.2}");
    }
    Ok(())
}
