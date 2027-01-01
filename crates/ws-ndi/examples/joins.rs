//! Comes to streams again and again, to all of them at the same moment, and says whether the
//! pictures went on each time:
//!
//! ```text
//! cargo run --release -p ws-ndi --example joins -- 400 800 "Arena - TXT" "Arena - BG"
//! ```
//!
//! 400 times, 800 ms each. On 1.1.2027 a receiver of songs-snv got two pictures and then nothing
//! for 41 s (zbynekdrlik/nstack#66), once in 27 tries: one look at a stream does not show that.
//!
//! When several stop in the same try, it was the sender that paused: one of them may be a stream
//! that is taken without the source that points to it (`BG` beside `Arena - BG`).
//!
//! It needs the NDI runtime, as `watch` does. A receiver on the sender's own computer goes another
//! way in the library than one on another computer, so both are tried.

use ndi_stream::grafton_ndi::{
    Finder, FinderOptions, Ndi, Receiver, ReceiverColorFormat, ReceiverOptions, Source,
};
use std::error::Error;
use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};

/// A stream that gave no picture for so long at the end of a try stands still.
const STILL: Duration = Duration::from_millis(300);
/// A source that only points to another one may give a small black picture of its own first.
const OWN_WIDTH: u32 = 16;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [times, each, names @ ..] = arguments.as_slice() else {
        return Err("usage: joins TIMES MILLISECONDS STREAM...".into());
    };
    let times: usize = times.parse()?;
    let each = Duration::from_millis(each.parse()?);
    if names.is_empty() || each < 2 * STILL {
        return Err("at least one stream, and 600 ms".into());
    }

    let ndi = Ndi::new()?;
    let finder = Finder::new(&ndi, &FinderOptions::new())?;
    let sources = names.iter().map(|name| find(&finder, name));
    let sources: Vec<Source> = sources.collect::<Result<_, _>>()?;
    let together = Barrier::new(names.len());
    thread::scope(|scope| {
        let (ndi, together) = (&ndi, &together);
        let trial = |source| scope.spawn(move || join(ndi, &source, times, each, together));
        let all: Vec<_> = sources.into_iter().map(trial).collect();
        for (name, joins) in names.iter().zip(all) {
            match joins.join() {
                Ok(joins) => tell(name, &joins),
                Err(_) => println!("{name}: the trial broke off"),
            }
        }
    });
    Ok(())
}

fn find(finder: &Finder, name: &str) -> Result<Source, Box<dyn Error>> {
    let mut watch = finder.watch();
    let patience = Instant::now() + Duration::from_secs(20);
    let ending = format!("({name})");
    loop {
        let sources = watch.current_sources()?;
        if let Some(one) = sources.iter().find(|s| s.name().ends_with(&ending)) {
            return Ok(one.clone());
        }
        if Instant::now() > patience {
            return Err(format!("no stream {name:?}; there is {sources:?}").into());
        }
        watch.wait_for_change(Duration::from_secs(1))?;
    }
}

/// What one try gave.
#[derive(Default)]
struct Join {
    /// From the coming to the first picture of the stream.
    first: Option<Duration>,
    pictures: usize,
    /// The small picture of a source that only points to this one came as well.
    own: bool,
    /// The last picture came long before the end.
    still: bool,
    wrong: Option<String>,
}

fn join(ndi: &Ndi, source: &Source, times: usize, each: Duration, all: &Barrier) -> Vec<Join> {
    let once = |_| {
        all.wait();
        let mut join = Join::default();
        join.wrong = take(ndi, source, each, &mut join).err();
        join
    };
    (0..times).map(once).collect()
}

fn take(ndi: &Ndi, source: &Source, each: Duration, join: &mut Join) -> Result<(), String> {
    let options = ReceiverOptions::new(source.clone()).color_format(ReceiverColorFormat::Fastest);
    let start = Instant::now();
    let receiver = Receiver::new(ndi, &options).map_err(|e| e.to_string())?;
    let mut last = start;
    while start.elapsed() < each {
        let picture = receiver.capture_video_ref(Duration::from_millis(50));
        let Some(picture) = picture.map_err(|e| e.to_string())? else {
            continue;
        };
        last = Instant::now();
        if picture.width() == OWN_WIDTH {
            join.own = true;
            continue;
        }
        join.pictures += 1;
        join.first.get_or_insert(last - start);
    }
    join.still = last.elapsed() > STILL;
    Ok(())
}

fn tell(name: &str, joins: &[Join]) {
    let count = |is: fn(&Join) -> bool| joins.iter().filter(|j| is(j)).count();
    println!(
        "{name}: came {} times, {} stood still, {} got nothing, {} saw the black picture of a source that points here, {} failed",
        joins.len(),
        count(|j| j.still && j.pictures > 0),
        count(|j| j.pictures == 0),
        count(|j| j.own),
        count(|j| j.wrong.is_some()),
    );
    let mut first: Vec<f64> = joins.iter().filter_map(|j| j.first).map(ms).collect();
    first.sort_by(f64::total_cmp);
    if let [.., longest] = first[..] {
        let part = |share: f64| first[((first.len() - 1) as f64 * share) as usize];
        let (half, most) = (part(0.5), part(0.99));
        println!(
            "  the first picture after {half:.0} ms, 99 % within {most:.0} ms, all within {longest:.0} ms"
        );
    }
    for (at, join) in joins.iter().enumerate() {
        if join.still {
            let first = join
                .first
                .map_or("never".into(), |f| format!("{:.0} ms", ms(f)));
            println!(
                "  try {}: {} pictures, the first {first}",
                at + 1,
                join.pictures
            );
        }
        if let Some(why) = &join.wrong {
            println!("  try {}: {why}", at + 1);
        }
    }
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}
