//! Records several streams at once as small pictures, so that what two programs show at the same
//! moment can be laid side by side:
//!
//! ```text
//! cargo run --release -p ws-ndi --example both -- 60 250 FOLDER TXT BG "Arena - Resolume TXT"
//! ```
//!
//! That is 60 seconds, a picture of each every 250 ms, a third as wide and as high. The files are
//! `STREAM/MILLISECONDS.png`, with the milliseconds since the start, the same for all of them.
//!
//! It needs the NDI runtime, as `watch` does.

use ndi_stream::grafton_ndi::{
    Finder, FinderOptions, Ndi, Receiver, ReceiverColorFormat, ReceiverOptions,
};
use std::error::Error;
use std::path::Path;
use std::time::{Duration, Instant};

/// Only every third row and column.
const SMALLER: usize = 3;

type Outcome<T> = Result<T, Box<dyn Error + Send + Sync>>;

fn main() -> Outcome<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [seconds, every, folder, names @ ..] = arguments.as_slice() else {
        return Err("usage: both SECONDS MILLISECONDS FOLDER STREAM...".into());
    };
    let (seconds, every): (u64, u64) = (seconds.parse()?, every.parse()?);
    let ndi = Ndi::new()?;
    let receivers = names
        .iter()
        .map(|name| Ok((name, find(&ndi, name)?)))
        .collect::<Outcome<Vec<_>>>()?;
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds);
    std::thread::scope(|scope| {
        let all: Vec<_> = receivers
            .iter()
            .map(|(name, receiver)| {
                let into = Path::new(folder).join(name);
                scope.spawn(move || record(receiver, &into, start, end, every))
            })
            .collect();
        for one in all {
            one.join().map_err(|_| "a recording has crashed")??;
        }
        Ok(())
    })
}

fn find(ndi: &Ndi, name: &str) -> Outcome<Receiver> {
    let finder = Finder::new(ndi, &FinderOptions::new())?;
    let mut watch = finder.watch();
    let patience = Instant::now() + Duration::from_secs(20);
    let ending = format!("({name})");
    loop {
        let mut sources = watch.current_sources()?;
        if let Some(at) = sources.iter().position(|s| s.name().ends_with(&ending)) {
            let source = sources.swap_remove(at);
            let options = ReceiverOptions::new(source).color_format(ReceiverColorFormat::RgbxRgba);
            return Ok(Receiver::new(ndi, &options)?);
        }
        if Instant::now() > patience {
            return Err(format!("no stream {name:?}; there is {sources:?}").into());
        }
        watch.wait_for_change(Duration::from_secs(1))?;
    }
}

fn record(
    receiver: &Receiver,
    into: &Path,
    start: Instant,
    end: Instant,
    every: u64,
) -> Outcome<()> {
    std::fs::create_dir_all(into)?;
    let (mut next, mut count) = (0, 0);
    while Instant::now() < end {
        let Some(picture) = receiver.capture_video_ref(Duration::from_secs(1))? else {
            println!("{}: nothing for a second", into.display());
            continue;
        };
        let at = start.elapsed().as_millis() as u64;
        if at < next {
            continue;
        }
        next = at - at % every + every;
        let width = picture.width() as usize;
        // A row can have more bytes than its pixels: 2580 wide, as Arena sends to the wall.
        let plane = picture.plane(0).ok_or("a picture without data")?;
        let rgba: Vec<u8> = plane
            .rows()
            .step_by(SMALLER)
            .flat_map(|row| row[..width * 4].as_chunks::<4>().0.iter().step_by(SMALLER))
            .flatten()
            .copied()
            .collect();
        let width = width.div_ceil(SMALLER);
        let file = std::fs::File::create(into.join(format!("{at:07}.png")))?;
        let mut encoder = png::Encoder::new(
            std::io::BufWriter::new(file),
            width as u32,
            (rgba.len() / width / 4) as u32,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header()?.write_image_data(&rgba)?;
        count += 1;
    }
    println!("{}: {count} pictures", into.display());
    Ok(())
}
