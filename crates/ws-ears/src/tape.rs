//! The real sound of the songs in a file, while somebody wants it, and beside it the sound that
//! drives the motions: with both, the picture of that time can be drawn again.
//!
//! A thread of its own writes. When it is too slow, pieces are lost, and their place in the file is
//! silence: everything after them stays where it belongs.

use crate::feed::{Feed, NOBODY, Piece, Pieces, feed};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::fs::File;
use std::io::BufWriter;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use tracing::{error, info, warn};
use ws_wire::clock;
use ws_wire::file::stamp;

/// Pieces between the two threads: a second and more of sound, for a disk that has to think.
const PIECES: usize = 1_000;
/// How soon the end of a recording is noticed when no sound comes.
const LOOK: Duration = Duration::from_millis(200);
/// So many bytes of the disk stay free: it belongs to others as well.
const LEAVE: u64 = 20_000_000_000;
/// The seconds of sound after which the disk is looked at, and the file is made readable as far as
/// it goes.
const CHECK: u64 = 10;
/// How far the clock of the computer may go away from the one that is never set. In an hour the two
/// drift apart by half as much.
const SET: Duration = Duration::from_millis(100);
/// The seconds of one file. A file of this kind cannot have more than 4 GB, which are two hours of
/// two channels; the next one goes on without a hole.
const LONGEST: u64 = 3_600;

/// The channels of the device that go into one file, and how the names of such files end.
#[derive(Clone)]
pub struct Part {
    pub channels: Range<usize>,
    pub ending: &'static str,
}

/// Where recordings go and who wants one. It outlives the device, which may start again and again.
#[derive(Clone)]
pub struct Tape {
    folder: PathBuf,
    /// All that a recording has. Whoever asks is told the file of the first one.
    parts: Vec<Part>,
    rate: u32,
    /// How much of the disk is free, in bytes.
    free: fn(&Path) -> std::io::Result<u64>,
    /// The clock that the notes have as well. It can be set at any moment.
    today: fn() -> SystemTime,
    /// Until when somebody wants the sound, in seconds since 1970.
    wanted: Arc<AtomicU64>,
    told: Arc<Mutex<(Option<String>, Option<String>)>>,
}

impl Tape {
    pub fn new(folder: PathBuf, parts: Vec<Part>, rate: u32) -> Tape {
        Tape {
            folder,
            parts,
            rate,
            free: |folder| fs4::available_space(folder),
            today: SystemTime::now,
            wanted: Arc::default(),
            told: Arc::default(),
        }
    }

    /// Starts the thread that writes what the feed takes. It ends when the feed is gone.
    pub fn feed(&self) -> std::io::Result<Feed> {
        let (feed, pieces) = feed(self.wanted.clone(), 0..self.channels(), PIECES);
        let mut writer = Writer {
            tape: self.clone(),
            open: None,
            given_up: None,
        };
        let run = move || writer.run(&pieces);
        std::thread::Builder::new().name("tape".into()).spawn(run)?;
        Ok(feed)
    }

    /// Those of the device up to the last one that is in a file.
    fn channels(&self) -> usize {
        let ends = self.parts.iter().map(|part| part.channels.end);
        ends.max().unwrap_or(0)
    }

    /// The wish of [`Tape::want`], in seconds since 1970.
    pub fn until(&self) -> Option<u64> {
        Some(self.wanted.load(Ordering::Relaxed)).filter(|wish| *wish != NOBODY)
    }

    /// Until when somebody wants the sound, if anybody does now.
    pub fn want(&self, until: Option<SystemTime>) {
        let since = until.and_then(|until| until.duration_since(SystemTime::UNIX_EPOCH).ok());
        let wish = since.map_or(NOBODY, |since| since.as_secs());
        self.wanted.store(wish, Ordering::Relaxed);
    }

    /// The file that is written now, and why there is none although somebody wants it.
    pub fn told(&self) -> (Option<String>, Option<String>) {
        let told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        told.clone()
    }

    fn tell(&self, file: Option<String>, error: Option<String>) {
        *self.told.lock().unwrap_or_else(PoisonError::into_inner) = (file, error);
    }

    fn seconds(&self, seconds: u64) -> u64 {
        seconds * u64::from(self.rate)
    }

    /// The date at which [`clock`] was at 0. It is always the same until somebody sets the clock of
    /// the computer.
    fn zero(&self) -> SystemTime {
        date((self.today)(), -clock::now())
    }

    fn room(&self) -> Result<(), String> {
        let free = (self.free)(&self.folder);
        let free = free.map_err(|e| format!("{}: {e}", self.folder.display()))?;
        if free < LEAVE {
            let [free, leave] = [free, LEAVE].map(|bytes| bytes / 1_000_000_000);
            return Err(format!(
                "only {free} GB of the disk are free, {leave} have to stay"
            ));
        }
        Ok(())
    }
}

/// So many nanoseconds after that date, or before it.
fn date(from: SystemTime, nanos: i64) -> SystemTime {
    match u64::try_from(nanos) {
        Ok(after) => from + Duration::from_nanos(after),
        Err(_) => from - Duration::from_nanos(nanos.unsigned_abs()),
    }
}

/// How long it is from one of them to the other.
fn apart(one: SystemTime, other: SystemTime) -> Duration {
    let way = one.duration_since(other);
    way.unwrap_or_else(|the_other_way| the_other_way.duration())
}

struct Open {
    name: String,
    /// The date at which [`clock`] was at 0, as the computer said when the file began.
    zero: SystemTime,
    /// One for each part.
    files: Vec<WavWriter<BufWriter<File>>>,
    /// The number of the sample that comes next.
    next: u64,
    /// The number after which the file is looked after, and the one after which it is full.
    look: u64,
    end: u64,
    lost: u64,
}

struct Writer {
    tape: Tape,
    open: Option<Open>,
    /// The wish that could not be fulfilled. It is not tried again until there is another one.
    given_up: Option<u64>,
}

impl Writer {
    fn run(&mut self, pieces: &Pieces) {
        loop {
            match pieces.next(LOOK) {
                Ok(piece) => {
                    self.take(&piece);
                    pieces.give_back(piece);
                }
                Err(RecvTimeoutError::Timeout) => {
                    if self.tape.wanted.load(Ordering::Relaxed) == NOBODY {
                        self.close();
                        self.given_up = None;
                        self.tape.tell(None, None);
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return self.close(),
            }
        }
    }

    fn take(&mut self, piece: &Piece) {
        let wish = self.tape.wanted.load(Ordering::Relaxed);
        if self
            .given_up
            .is_some_and(|given_up| given_up == wish || wish == NOBODY)
        {
            return;
        }
        if let Err(why) = self.write(piece) {
            error!(why, "the sound is not recorded");
            self.close();
            self.given_up = Some(wish);
            self.tape.tell(None, Some(why));
        }
    }

    fn write(&mut self, piece: &Piece) -> Result<(), String> {
        if self
            .open
            .as_ref()
            .is_some_and(|open| piece.number >= open.end)
        {
            self.close();
        }
        let mut open = match self.open.take() {
            Some(open) => open,
            None => self.open(piece)?,
        };
        let channels = self.tape.channels();
        let missing = piece.number.saturating_sub(open.next);
        if missing != 0 {
            open.lost += missing;
            warn!(
                samples = missing,
                file = open.name,
                "sound is lost, there is silence instead"
            );
        }
        let silence = vec![0; channels];
        let silence = (0..missing).map(|_| &silence[..]);
        let mut frames = silence.chain(piece.samples.chunks_exact(channels));
        let written = frames.try_for_each(|frame| {
            let mut parts = self.tape.parts.iter().zip(&mut open.files);
            parts.try_for_each(|(part, file)| {
                let mut samples = frame[part.channels.clone()].iter();
                samples.try_for_each(|sample| file.write_sample(*sample))
            })
        });
        open.next = piece.number + (piece.samples.len() / channels) as u64;
        let is_look = open.next >= open.look;
        let looked = written.map_err(|e| e.to_string()).and_then(|()| {
            if !is_look {
                return Ok(());
            }
            open.look = open.next + self.tape.seconds(CHECK);
            // From here on the file can be read as far as this, whatever happens.
            let flushed = open.files.iter_mut().try_for_each(WavWriter::flush);
            flushed.map_err(|e| e.to_string())?;
            self.tape.room()
        });
        // The notes have the new time from now on, so the sound needs it as well.
        let is_set = is_look && !(..SET).contains(&apart(open.zero, self.tape.zero()));
        self.open = Some(open);
        if is_set && looked.is_ok() {
            info!("the clock of the computer was set, so another file begins");
            self.close();
        }
        looked
    }

    fn open(&self, piece: &Piece) -> Result<Open, String> {
        let told = |e: std::io::Error| format!("{}: {e}", self.tape.folder.display());
        std::fs::create_dir_all(&self.tape.folder).map_err(told)?;
        self.tape.room()?;
        let zero = self.tape.zero();
        let moment = stamp(date(zero, piece.at).into());
        let files = self.tape.parts.iter().map(|part| {
            let name = format!("{moment}{}", part.ending);
            let spec = WavSpec {
                channels: part.channels.len() as u16,
                sample_rate: self.tape.rate,
                bits_per_sample: 24,
                sample_format: SampleFormat::Int,
            };
            let file = WavWriter::create(self.tape.folder.join(&name), spec);
            file.map_err(|e| format!("{name}: {e}"))
        });
        let files = files.collect::<Result<_, _>>()?;
        let name = format!("{moment}{}", self.tape.parts[0].ending);
        info!(file = name, "the sound is recorded");
        self.tape.tell(Some(name.clone()), None);
        Ok(Open {
            name,
            zero,
            files,
            next: piece.number,
            look: piece.number + self.tape.seconds(CHECK),
            end: piece.number + self.tape.seconds(LONGEST),
            lost: 0,
        })
    }

    fn close(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        let samples = open.files[0].duration();
        let (file, lost) = (open.name, open.lost);
        match open.files.into_iter().try_for_each(WavWriter::finalize) {
            Ok(()) => info!(file, samples, lost, "the recording is over"),
            Err(e) => error!(file, error = %e, "the recording is not whole"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dlink::Block;
    use std::time::Instant;

    const RATE: u32 = 48_000;
    const MOTIONS: &str = ".motions.wav";
    const FRAMES: usize = 480;

    /// A folder of its own for recordings. It goes away at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let name = format!("ws-tape-{name}-{}", std::process::id());
            Folder(std::env::temp_dir().join(name))
        }

        /// The files with the real sound. Each has one beside it with the sound of the motions.
        fn names(&self) -> Vec<String> {
            let mut names = self.all();
            names.retain(|name| !name.ends_with(MOTIONS));
            let all = names
                .iter()
                .flat_map(|name| [name.replace(".wav", MOTIONS), name.clone()]);
            assert_eq!(self.all(), all.collect::<Vec<_>>());
            names
        }

        fn all(&self) -> Vec<String> {
            let files = std::fs::read_dir(&self.0).into_iter().flatten();
            let mut names: Vec<String> = files
                .map(|file| file.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        /// The samples of a file, of both channels in turn.
        fn read(&self, name: &str) -> Vec<i32> {
            let file = hound::WavReader::open(self.0.join(name)).unwrap();
            let spec = file.spec();
            assert_eq!((spec.channels, spec.bits_per_sample), (2, 24));
            file.into_samples().map(Result::unwrap).collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The first channel of three drives the motions.
    fn parts() -> Vec<Part> {
        let part = |channels, ending| Part { channels, ending };
        vec![part(1..3, ".wav"), part(0..1, MOTIONS)]
    }

    /// Three channels of a block: the first is always the same, and every sample of the others
    /// says which one it is.
    fn block(number: usize) -> Vec<f64> {
        let sample = |i| ((number * FRAMES + i) as f64 + 1.0) / 1e6;
        let channel = |sign: f64| (0..FRAMES).map(move |i| sign * sample(i));
        let loud = std::iter::repeat_n(0.5, FRAMES);
        loud.chain(channel(1.0)).chain(channel(-1.0)).collect()
    }

    fn play(feed: &mut Feed, numbers: Range<usize>) {
        for number in numbers {
            let (input, mut out) = (block(number), []);
            feed.take(clock::now(), &Block::new(FRAMES, &input, &mut out));
            // As fast as the writer can take it, not as fast as this can be made.
            std::thread::sleep(Duration::from_micros(100));
        }
    }

    /// What a file has when these blocks are in it.
    fn samples(numbers: Range<usize>) -> Vec<i32> {
        let blocks = numbers.flat_map(|number| {
            let block = block(number);
            (0..FRAMES).flat_map(move |i| [block[FRAMES + i], block[2 * FRAMES + i]])
        });
        let sample = |sample: f64| (sample * f64::from(0x007f_ffff)).round() as i32;
        blocks.map(sample).collect()
    }

    fn later(seconds: u64) -> Option<SystemTime> {
        Some(SystemTime::now() + Duration::from_secs(seconds))
    }

    #[test]
    fn what_is_played_while_somebody_wants_it_is_in_the_file() {
        let folder = Folder::new("wanted");
        let tape = Tape::new(folder.0.clone(), parts(), RATE);
        let mut feed = tape.feed().unwrap();
        play(&mut feed, 0..5);
        assert_eq!((tape.told(), tape.until()), ((None, None), None));
        tape.want(SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(7)));
        assert_eq!(tape.until(), Some(7));
        tape.want(later(60));
        let before = SystemTime::now();
        // Played three seconds before it came here.
        let (input, mut out) = (block(5), []);
        let first = Block::new(FRAMES, &input, &mut out);
        feed.take(clock::now() - 3_000_000_000, &first);
        play(&mut feed, 6..20);
        until("it says which file", || tape.told().0.is_some());
        // Another moment for the end changes nothing in what runs.
        tape.want(later(90));
        play(&mut feed, 20..25);
        tape.want(None);
        play(&mut feed, 25..30);
        until("it is over", || tape.told().0.is_none());
        let names = folder.names();
        assert_eq!(names.len(), 1, "{names:?}");
        assert_eq!(folder.read(&names[0]), samples(5..25));
        // As long as the other one: what stands in one place was played at one moment.
        let motions = folder.0.join(names[0].replace(".wav", MOTIONS));
        let motions = hound::WavReader::open(motions).unwrap();
        assert_eq!(
            (motions.spec().channels, motions.spec().sample_rate),
            (1, RATE)
        );
        let motions: Vec<i32> = motions.into_samples().map(Result::unwrap).collect();
        assert_eq!(motions, [4_194_304; 20 * FRAMES]);
        let at = |ago| {
            format!(
                "{}.wav",
                stamp((before - Duration::from_millis(ago)).into())
            )
        };
        // The name is the moment of the first sample.
        assert!((at(3_000)..at(2_000)).contains(&names[0]), "{names:?}");

        tape.want(later(60));
        play(&mut feed, 30..31);
        until("the next one", || tape.told().0.is_some());
        drop(feed);
        // Until it is closed, there may not even be the head of the file.
        until("it is closed", || {
            let names = folder.names();
            let last = hound::WavReader::open(folder.0.join(names.last().unwrap()));
            names.len() == 2 && last.is_ok_and(|file| file.duration() == FRAMES as u32)
        });
    }

    #[test]
    fn a_piece_that_finds_no_empty_one_is_lost_and_the_next_says_so() {
        // One and not more, for all channels.
        let (mut feed, pieces) = feed(Arc::new(AtomicU64::new(1)), 0..3, 1);
        play(&mut feed, 0..3);
        let next = || pieces.next(Duration::ZERO).unwrap();
        let piece = next();
        assert_eq!((piece.number, piece.samples.len()), (0, 3 * FRAMES));
        pieces.give_back(piece);
        play(&mut feed, 3..4);
        let piece = next();
        assert_eq!(piece.number, 3 * FRAMES as u64);
        let recorded = piece.samples.chunks(3).flat_map(|frame| &frame[1..]);
        assert_eq!(recorded.copied().collect::<Vec<_>>(), samples(3..4));
    }

    #[test]
    fn lost_sound_is_silence_and_a_long_recording_has_more_files() {
        // So few samples in a second that an hour of them is a small file.
        const RATE: u32 = 100;
        let folder = Folder::new("lost");
        let mut writer = Writer {
            tape: Tape::new(folder.0.clone(), parts(), RATE),
            open: None,
            given_up: None,
        };
        writer.tape.want(later(60));
        let mut take = |number: u64, sample| {
            writer.take(&Piece {
                number,
                at: clock::now(),
                samples: vec![sample; 3],
            });
        };
        let begin = 1_000;
        take(begin, 1);
        take(begin + 1, 2);
        take(begin + 5, 3);
        take(begin + 7, 3);
        let names = folder.names();
        let end = begin + 3_600 * u64::from(RATE);
        // What came before the end belongs to the first file, and nothing is missing between them.
        take(end - 1, 4);
        std::thread::sleep(Duration::from_millis(2));
        take(end, 5);
        take(end + 1, 6);
        assert_eq!(writer.open.as_ref().unwrap().lost, 0, "none of this file");
        let mut again = |number| {
            writer.take(&Piece {
                number,
                at: clock::now(),
                samples: vec![6; 3],
            });
            writer.open.as_ref().unwrap().lost
        };
        assert_eq!(
            [end + 2, end + 5, end + 6, end + 8].map(&mut again),
            [0, 2, 2, 3]
        );
        writer.close();
        let both = folder.names();
        assert_eq!((names.len(), both.len()), (1, 2), "{both:?}");
        let first = folder.read(&both[0]);
        assert_eq!(first.len(), 2 * 3_600 * RATE as usize);
        let lost = [1, 1, 2, 2, 0, 0, 0, 0, 0, 0, 3, 3, 0, 0, 3, 3, 0, 0];
        assert_eq!(first[..18], lost);
        assert_eq!(first[first.len() - 4..], [0, 0, 4, 4]);
        let second = [5, 5, 6, 6, 6, 6, 0, 0, 0, 0, 6, 6, 6, 6, 0, 0, 6, 6];
        assert_eq!(folder.read(&both[1]), second);
    }

    #[test]
    fn a_new_file_begins_when_the_clock_of_the_computer_is_set() {
        const RATE: u32 = 100;
        static SET: AtomicU64 = AtomicU64::new(0);
        let folder = Folder::new("set");
        let mut writer = Writer {
            tape: Tape {
                today: || SystemTime::now() + Duration::from_millis(SET.load(Ordering::Relaxed)),
                ..Tape::new(folder.0.clone(), parts(), RATE)
            },
            open: None,
            given_up: None,
        };
        writer.tape.want(later(60));
        let mut take = |numbers: Range<u64>| {
            for number in numbers {
                writer.take(&Piece {
                    number,
                    at: clock::now(),
                    samples: vec![7; 3],
                });
            }
        };
        let every = CHECK * u64::from(RATE);
        // So much two clocks drift apart in an hour, and it is nothing to begin anew for.
        take(0..5);
        SET.store(50, Ordering::Relaxed);
        take(5..every + 5);
        assert_eq!(folder.names().len(), 1);
        SET.store(5_050, Ordering::Relaxed);
        let before = SystemTime::now();
        take(every + 5..3 * every);
        writer.close();
        let names = folder.names();
        assert_eq!(names.len(), 2, "{names:?}");
        let late = |ms| format!("{}.wav", stamp((before + Duration::from_millis(ms)).into()));
        assert!((late(5_000)..late(35_000)).contains(&names[1]), "{names:?}");
        let long: Vec<usize> = names.iter().map(|name| folder.read(name).len()).collect();
        assert_eq!(long.iter().sum::<usize>(), 2 * 3 * every as usize);
        assert_eq!(
            long[0],
            2 * 2 * every as usize,
            "it is seen at the next look"
        );
    }

    #[test]
    fn a_sound_from_before_the_computer_was_on_has_its_moment_too() {
        let folder = Folder::new("early");
        let mut writer = Writer {
            tape: Tape::new(folder.0.clone(), parts(), 100),
            open: None,
            given_up: None,
        };
        writer.tape.want(later(60));
        let on = SystemTime::now() - Duration::from_nanos(clock::now() as u64);
        writer.take(&Piece {
            number: 0,
            at: -3_600_000_000_000,
            samples: vec![7; 3],
        });
        writer.close();
        let from = |s| format!("{}.wav", stamp((on - Duration::from_secs(s)).into()));
        let names = folder.names();
        assert!((from(3_601)..from(3_599)).contains(&names[0]), "{names:?}");
    }

    #[test]
    fn without_room_on_the_disk_it_gives_up_until_it_is_asked_again() {
        let folder = Folder::new("room");
        let mut writer = Writer {
            tape: Tape {
                free: |_| Ok(LEAVE - 1),
                ..Tape::new(folder.0.clone(), parts(), RATE)
            },
            open: None,
            given_up: None,
        };
        let piece = |number| Piece {
            number,
            at: clock::now(),
            samples: vec![7; 3],
        };
        writer.tape.want(later(60));
        writer.take(&piece(0));
        let (file, error) = writer.tape.told();
        assert_eq!(file, None);
        let why = "only 19 GB of the disk are free, 20 have to stay";
        assert_eq!(error.as_deref(), Some(why));
        assert!(folder.names().is_empty());
        writer.tape.free = |_| Ok(LEAVE);
        writer.take(&piece(1));
        assert!(folder.names().is_empty(), "nobody has asked again");
        writer.tape.want(later(120));
        writer.take(&piece(2));
        let told = writer.tape.told();
        assert_eq!((told.0.as_ref(), told.1), (folder.names().first(), None));

        let every = CHECK * u64::from(RATE);
        writer.take(&piece(2 + every - 1));
        // It gets full while something is recorded: what is there can be read.
        writer.tape.free = |_| Ok(0);
        let look = 2 + 2 * every;
        writer.take(&piece(look - 2));
        assert!(
            writer.tape.told().0.is_some(),
            "it is not looked at so soon"
        );
        writer.take(&piece(look - 1));
        assert!(writer.tape.told().1.unwrap().starts_with("only 0 GB"));
        let names = folder.names();
        assert_eq!(folder.read(&names[0]).len(), 2 * 2 * every as usize);
    }

    #[test]
    fn a_folder_that_cannot_be_is_told() {
        let folder = Folder::new("folder");
        std::fs::write(&folder.0, "a file").unwrap();
        let tape = Tape::new(folder.0.clone(), parts(), RATE);
        let mut feed = tape.feed().unwrap();
        tape.want(later(60));
        play(&mut feed, 0..2);
        until("it says why", || tape.told().1.is_some());
        tape.want(None);
        until("nobody wants it any more", || tape.told().1.is_none());
        drop(feed);
        std::fs::remove_file(&folder.0).unwrap();
    }
}
