//! Receives a stream like Resolume does and says how it arrives:
//!
//! ```text
//! cargo run --release -p ws-ndi --example watch -- TXT 60 picture.png
//! ```
//!
//! `TXT@10.0.0.5` looks for the stream on that PC too, when it is not in the same network.
//!
//! A pause is told twice: by the time when a picture came here, and by the time that the sender
//! wrote on it. A pause in the second one means pictures that were sent and never came, or that
//! the sender did not send: its own count tells which.
//!
//! It needs the NDI runtime. CI has none (its licence does not allow to publish it), so this is
//! for a machine that has one.

use ndi_stream::grafton_ndi::{
    Finder, FinderOptions, Ndi, Receiver, ReceiverColorFormat, ReceiverOptions,
};
use std::error::Error;
use std::time::{Duration, Instant};

const LONG_GAP_MS: f64 = 50.0;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [name, seconds, rest @ ..] = arguments.as_slice() else {
        return Err("usage: watch STREAM SECONDS [PICTURE.png]".into());
    };
    let seconds: f64 = seconds.parse()?;

    let ndi = Ndi::new()?;
    let (name, address) = match name.split_once('@') {
        Some((name, address)) => (name, Some(address)),
        None => (name.as_str(), None),
    };
    let options = match address {
        Some(address) => FinderOptions::new().extra_ips([address]),
        None => FinderOptions::new(),
    };
    let finder = Finder::new(&ndi, &options)?;
    let mut watch = finder.watch();
    let patience = Instant::now() + Duration::from_secs(20);
    let ending = format!("({name})");
    let source = loop {
        let mut sources = watch.current_sources()?;
        if let Some(at) = sources.iter().position(|s| s.name().ends_with(&ending)) {
            break sources.swap_remove(at);
        }
        if Instant::now() > patience {
            return Err(format!("no stream {name:?}; there is {sources:?}").into());
        }
        watch.wait_for_change(Duration::from_secs(1))?;
    };
    let options = ReceiverOptions::new(source).color_format(ReceiverColorFormat::RgbxRgba);
    let receiver = Receiver::new(&ndi, &options)?;

    let mut gaps_ms: Vec<f64> = Vec::new();
    // The times that the sender wrote on the pictures, in units of 100 ns.
    let mut stamps: Vec<i64> = Vec::new();
    let mut last: Option<Instant> = None;
    let mut start = Instant::now();
    let (mut lowest, mut highest) = (u8::MAX, u8::MIN);
    let mut saved = false;
    while start.elapsed().as_secs_f64() < seconds {
        let Some(picture) = receiver.capture_video_ref(Duration::from_secs(1))? else {
            println!("nothing for a second");
            continue;
        };
        let now = Instant::now();
        match last.replace(now) {
            Some(before) => gaps_ms.push((now - before).as_secs_f64() * 1000.0),
            None if saved => {} // the time of the writing is not a gap of the stream
            None => {
                start = now;
                println!(
                    "{} x {} {:?} at {}/{}",
                    picture.width(),
                    picture.height(),
                    picture.pixel_format(),
                    picture.frame_rate().numerator(),
                    picture.frame_rate().denominator()
                );
            }
        }
        stamps.extend(picture.timestamp().map(|stamp| stamp.ticks()));
        // Looking at every pixel of every picture would be slower than the stream.
        // A row can have more bytes than its pixels: 2580 wide, as Arena sends to the wall.
        let plane = picture.plane(0).ok_or("a picture without data")?;
        let rows = || plane.rows();
        for row in rows().step_by(27) {
            for pixel in row.as_chunks::<4>().0.iter().step_by(7) {
                lowest = lowest.min(pixel[3]);
                highest = highest.max(pixel[3]);
            }
        }
        if let ([path, ..], false) = (rest, saved || start.elapsed().as_secs_f64() < seconds / 2.0)
        {
            let width = picture.width() as usize * 4;
            let rgba: Vec<u8> = rows().flat_map(|row| &row[..width]).copied().collect();
            let file = std::io::BufWriter::new(std::fs::File::create(path)?);
            let mut encoder = png::Encoder::new(file, picture.width(), picture.height());
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header()?.write_image_data(&rgba)?;
            saved = true;
            last = None;
        }
    }

    let stats = receiver.connection_stats()?;
    if gaps_ms.is_empty() {
        return Err("no picture came".into());
    }
    println!(
        "{} pictures, {} dropped on the way",
        stats.video_frames_received(),
        stats.video_frames_dropped()
    );
    tell("between two pictures here", gaps_ms);
    let sent = |pair: &[i64]| (pair[1] - pair[0]) as f64 / 10_000.0;
    let sent_ms: Vec<f64> = stamps.windows(2).map(sent).collect();
    for (pair, gap) in stamps.windows(2).zip(&sent_ms) {
        if *gap > LONG_GAP_MS {
            let at = (pair[1] - stamps[0]) as f64 / 10_000_000.0;
            println!("  {gap:.1} ms without a picture until {at:.2} s");
        }
    }
    tell("between two pictures at the sender", sent_ms);
    println!("alpha {lowest} to {highest}");
    Ok(())
}

fn tell(what: &str, mut gaps_ms: Vec<f64>) {
    if gaps_ms.is_empty() {
        return println!("{what}: nothing is known");
    }
    let long = gaps_ms.iter().filter(|gap| **gap > LONG_GAP_MS).count();
    gaps_ms.sort_by(f64::total_cmp);
    let part = |share: f64| gaps_ms[((gaps_ms.len() - 1) as f64 * share) as usize];
    println!(
        "{what}: p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms, over {LONG_GAP_MS} ms: {long}",
        part(0.5),
        part(0.99),
        part(1.0)
    );
}
