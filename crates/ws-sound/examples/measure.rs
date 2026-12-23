//! How well the band is heard, as tables: in made-up music, or in a recording.
//!
//! ```sh
//! cargo run --release -p ws-sound --example measure
//! cargo run --release -p ws-sound --example measure -- song.wav song.txt
//! ```
//!
//! `song.txt` says what is really in the recording and is made without this program: a line
//! `kick 27.45` or `snare 62.87` for every hit, in seconds, and a line `part 31 56 verse 1` for
//! every part whose values are wanted. Without it the hits that were heard are listed.

#[path = "../tests/band/mod.rs"]
mod band;

use band::{RATE, Score, pieces};
use std::path::Path;
use std::time::Instant;
use ws_model::{Hits, Sound};
use ws_sound::{Ear, Recorded};

/// So far from a real hit, in seconds, one that was heard is still the same.
const NEAR: f64 = 0.045;

fn main() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match &arguments[..] {
        [] => made_up(),
        [sound] => println!("{}", Song::hear(sound)?.heard()),
        [sound, list] => {
            let list = Truth::read(list.as_ref())?;
            println!("{}", Song::hear(sound)?.against(&list));
        }
        _ => return Err("measure [song.wav [song.txt]]".into()),
    }
    Ok(())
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

/// What is really in a recording.
#[derive(Default)]
struct Truth {
    /// The bass drum and the snare.
    hits: [Vec<f64>; 2],
    parts: Vec<(f64, f64, String)>,
}

impl Truth {
    fn read(path: &Path) -> Result<Truth, String> {
        let named = |what: &str| format!("{}: {what}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| named(&e.to_string()))?;
        let mut truth = Truth::default();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let second = |i: usize| {
                let word = words.get(i).ok_or(named(line))?;
                word.parse::<f64>()
                    .map_err(|e| named(&format!("{line}: {e}")))
            };
            match words[0] {
                "kick" => truth.hits[0].push(second(1)?),
                "snare" => truth.hits[1].push(second(1)?),
                "part" => {
                    let name = words[3..].join(" ");
                    truth.parts.push((second(1)?, second(2)?, name));
                }
                _ => return Err(named(line)),
            }
        }
        Ok(truth)
    }
}

/// A recording with the pictures it would have.
struct Song {
    sounds: Vec<Sound>,
    hits: [Vec<f64>; 2],
}

impl Song {
    const PICTURES: f64 = 60.0;

    fn hear(file: &str) -> Result<Song, String> {
        let start = Instant::now();
        let sound = Recorded::read(file.as_ref())?;
        let (length, took) = (sound.seconds(), start.elapsed().as_secs_f64());
        println!("{length:.1} s of sound, read and heard in {took:.2} s\n");
        let pictures = 0..(length * Song::PICTURES) as usize;
        let sounds: Vec<Sound> = pictures
            .map(|picture| sound.at(picture as f64 / Song::PICTURES))
            .collect();
        let kicks = Song::hits(&sounds, |s| s.kick);
        let snares = Song::hits(&sounds, |s| s.snare);
        Ok(Song {
            sounds,
            hits: [kicks, snares],
        })
    }

    /// Every hit is the newest one of some picture.
    fn hits(sounds: &[Sound], drum: impl Fn(&Sound) -> Hits) -> Vec<f64> {
        let mut hits: Vec<f64> = Vec::new();
        for (picture, sound) in sounds.iter().enumerate() {
            if let Some(hit) = drum(sound).0[0] {
                let at = picture as f64 / Song::PICTURES - hit.seconds;
                if hits.last().is_none_or(|last| at > last + 0.02) {
                    hits.push(at);
                }
            }
        }
        hits
    }

    fn heard(&self) -> String {
        let list = |name: &str, hits: &[f64]| {
            let times: Vec<String> = hits.iter().map(|at| format!("{at:.2}")).collect();
            format!("{name}, {}: {}\n", hits.len(), times.join(" "))
        };
        let [kicks, snares] = &self.hits;
        let everything = (0.0, f64::INFINITY, "all of it".into());
        let values = self.values(&[everything]);
        list("bass drum", kicks) + &list("snare", snares) + "\n" + &values
    }

    fn against(&self, truth: &Truth) -> String {
        let mut table = String::from(
            "| Drum | There | Found | Missed | Invented | Invented before the first hit | Off ms: middle |\n\
             |---|---|---|---|---|---|---|\n",
        );
        let all = truth.hits.iter().flatten();
        let first = all.copied().fold(f64::INFINITY, f64::min) - NEAR;
        for (i, name) in ["bass drum", "snare"].iter().enumerate() {
            let (there, heard) = (&truth.hits[i], &self.hits[i]);
            let nearest = |hits: &[f64], at: f64| {
                let off = hits.iter().map(|hit| hit - at);
                off.min_by(|a, b| a.abs().total_cmp(&b.abs()))
                    .filter(|off| off.abs() < NEAR)
            };
            let mut off: Vec<f64> = there.iter().filter_map(|at| nearest(heard, *at)).collect();
            off.sort_by(f64::total_cmp);
            let invented = heard.iter().filter(|at| nearest(there, **at).is_none());
            let (before, invented): (Vec<f64>, Vec<f64>) = invented.partition(|at| **at < first);
            table += &format!(
                "| {name} | {} | {} | {} | {} | {} | {:.0} |\n",
                there.len(),
                off.len(),
                there.len() - off.len(),
                invented.len(),
                before.len(),
                off.get(off.len() / 2).unwrap_or(&f64::NAN) * 1000.0,
            );
        }
        table + "\n" + &self.values(&truth.parts)
    }

    /// How the values are spread in some parts of the recording.
    fn values(&self, parts: &[(f64, f64, String)]) -> String {
        let mut table = String::from(
            "The value that 5, 50 and 95 % of the pictures do not go over:\n\n\
             | Part | low | mid | high | level | mood |\n|---|---|---|---|---|---|\n",
        );
        for (from, to, name) in parts {
            let inside = |(picture, _): &(usize, &Sound)| {
                (*from..*to).contains(&(*picture as f64 / Song::PICTURES))
            };
            let sounds: Vec<&Sound> = self
                .sounds
                .iter()
                .enumerate()
                .filter(inside)
                .map(|(_, sound)| sound)
                .collect();
            if sounds.is_empty() {
                continue;
            }
            let spread = |value: fn(&Sound) -> f32| {
                let mut all: Vec<f32> = sounds.iter().map(|sound| value(sound)).collect();
                all.sort_by(f32::total_cmp);
                let at = |share: f64| all[(share * (all.len() - 1) as f64) as usize];
                format!("{:.2} {:.2} {:.2}", at(0.05), at(0.5), at(0.95))
            };
            let values = [
                spread(|s| s.low),
                spread(|s| s.mid),
                spread(|s| s.high),
                spread(|s| s.level),
                spread(|s| s.mood),
            ];
            table += &format!("| {name} | {} |\n", values.join(" | "));
        }
        table
    }
}
