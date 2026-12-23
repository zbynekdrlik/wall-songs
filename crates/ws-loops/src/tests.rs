//! The packing against a small packer that uses every step of the codec, and files that are
//! damaged in every place.

use crate::unpack::{bc1, bc3};
use crate::write::{Loop, alike, plain, with_head};
use crate::{Film, Kind, Picture, Player, movie};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Packs as the codec does, and counts which steps it took.
#[derive(Default)]
struct Packer {
    bytes: Vec<u8>,
    steps: (usize, u32),
    /// New, the block before, a near one, a far one.
    words: [u32; 4],
    /// The same for the transparency: whole blocks, a run, one from far, new.
    alphas: [u32; 4],
}

impl Packer {
    fn step(&mut self, step: u32) {
        if self.steps.1.is_multiple_of(16) {
            self.steps = (self.bytes.len(), 0);
            self.bytes.extend([0; 4]);
        }
        let (at, count) = self.steps;
        self.bytes[at + count as usize / 4] |= (step as u8) << (count % 4 * 2);
        self.steps.1 += 1;
    }

    fn back(&mut self, blocks: Option<usize>) {
        let step = match blocks {
            None => 0,
            Some(1) => 1,
            Some(2..=0x101) => 2,
            Some(_) => 3,
        };
        self.step(step);
        self.words[step as usize] += 1;
        match (step, blocks) {
            (2, Some(blocks)) => self.bytes.push((blocks - 2) as u8),
            (3, Some(blocks)) => self.bytes.extend(((blocks - 0x102) as u16).to_le_bytes()),
            _ => {}
        }
    }

    fn length(&mut self, mut length: usize) {
        self.bytes.push(length.min(255) as u8);
        if length >= 255 {
            length -= 255;
            while length >= 0xffff {
                self.bytes.extend([0xff; 2]);
                length -= 0xffff;
            }
            self.bytes.extend((length as u16).to_le_bytes());
        }
    }

    /// Two words at `at`, looked up in blocks of `block` words.
    fn pair(&mut self, words: &[u32], at: usize, block: usize) {
        let find = |at: usize, count: usize| {
            let same = |back: &usize| words[at..at + count] == words[at - back * block..][..count];
            (1..=at / block).take(1000).find(same)
        };
        let both = find(at, 2);
        self.back(both);
        if both.is_some() {
            return;
        }
        for at in [at, at + 1] {
            let one = find(at, 1);
            self.back(one);
            if one.is_none() {
                self.bytes.extend(words[at].to_le_bytes());
            }
        }
    }

    fn bc1(words: &[u32]) -> Packer {
        let mut packer = Packer::default();
        packer.first(&words[..2]);
        for at in (2..words.len()).step_by(2) {
            packer.pair(words, at, 2);
        }
        packer
    }

    fn first(&mut self, words: &[u32]) {
        let bytes = words.iter().flat_map(|word| word.to_le_bytes());
        self.bytes.extend(bytes);
    }

    fn bc3(words: &[u32]) -> Packer {
        let mut packer = Packer::default();
        packer.first(&words[..4]);
        let blocks: Vec<&[u32]> = words.chunks(4).collect();
        let run = |from: usize, count: usize| {
            let same = |at: &usize| blocks[*at][..count] == blocks[at - 1][..count];
            (from..blocks.len()).take_while(same).count()
        };
        let mut at = 1;
        while at < blocks.len() {
            let (whole, half) = (run(at, 4), run(at, 2));
            if whole > 0 {
                packer.step(0);
                packer.alphas[0] += 1;
                packer.length(whole - 1);
                at += whole;
            } else if half > 0 {
                packer.step(1);
                packer.alphas[1] += 1;
                packer.length(half - 1);
                for at in at..at + half {
                    packer.pair(words, at * 4 + 2, 4);
                }
                at += half;
            } else {
                let mut earlier = (0..at - 1).rev().take(1000);
                match earlier.find(|from| blocks[*from][..2] == blocks[at][..2]) {
                    Some(from) => {
                        packer.step(2);
                        packer.alphas[2] += 1;
                        let back = (at - from - 2) as u16;
                        packer.bytes.extend(back.to_le_bytes());
                    }
                    None => {
                        packer.step(3);
                        packer.alphas[3] += 1;
                        packer.first(&blocks[at][..2]);
                    }
                }
                packer.pair(words, at * 4 + 2, 4);
                at += 1;
            }
        }
        packer
    }
}

/// Numbers without an order, always the same ones.
struct Dice(u32);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as usize % below
    }
}

/// Blocks in which every way of being like an earlier one comes up.
fn mixed(blocks: usize, block: usize, seed: u32) -> Vec<u32> {
    let mut dice = Dice(seed);
    let mut words: Vec<u32> = Vec::new();
    while words.len() < blocks * block {
        let known = words.len() / block;
        let far = |dice: &mut Dice| known - 1 - dice.next(known);
        let from = match dice.next(5) {
            _ if known < 2 => None,
            0 => Some(known - 1),
            1 => Some(known - 1 - dice.next(known.min(200))),
            2 => Some(far(&mut dice)),
            _ => None,
        };
        for pair in 0..block / 2 {
            let from = from.filter(|_| dice.next(4) > 0);
            for word in 0..2 {
                let old = from.filter(|_| dice.next(5) > 0);
                let old = old.map(|from| words[from * block + pair * 2 + word]);
                words.push(old.unwrap_or(dice.next(1 << 24) as u32));
            }
        }
    }
    words
}

#[test]
fn a_packed_picture_comes_back_as_it_was() {
    let words = mixed(1200, 2, 1);
    let packed = Packer::bc1(&words);
    assert!(
        packed.words.iter().all(|count| *count > 20),
        "{:?}",
        packed.words
    );
    let mut back = vec![0; words.len()];
    assert_eq!(bc1(&packed.bytes, &mut back), Ok(()));
    assert!(back == words);
}

#[test]
fn a_packed_picture_with_transparency_comes_back_as_it_was() {
    let mut words = mixed(1200, 4, 2);
    // Runs whose length needs one byte, two more bytes, and four more.
    for (seed, run) in [(3, 254), (4, 255), (5, 256), (6, 255 + 0xffff), (7, 70_000)] {
        let block = words[words.len() - 4..].to_vec();
        words.extend(block.repeat(run));
        words.extend(mixed(3, 4, seed));
        let half = words[words.len() - 4..][..2].to_vec();
        let mut dice = Dice(seed);
        for _ in 0..run.min(300) {
            let other = [0; 2].map(|_: u32| dice.next(1 << 24) as u32);
            words.extend([&half[..], &other].concat());
        }
        words.extend(mixed(3, 4, seed + 10));
    }
    let packed = Packer::bc3(&words);
    let counts = [packed.words, packed.alphas];
    assert!(
        counts.as_flattened().iter().all(|count| *count > 5),
        "{counts:?}"
    );
    let mut back = vec![0; words.len()];
    assert_eq!(bc3(&packed.bytes, &mut back), Ok(()));
    assert!(back == words);
}

#[test]
fn a_damaged_picture_is_told_and_nothing_else_happens() {
    let mut back = vec![0; 90 * 4];
    let (one, two) = (mixed(180, 2, 1), mixed(90, 4, 2));
    let packed = [Packer::bc1(&one).bytes, Packer::bc3(&two).bytes];
    for (bytes, unpack) in packed.iter().zip([bc1, bc3]) {
        assert!(unpack(bytes, &mut back).is_ok());
        for end in 0..bytes.len() {
            assert!(unpack(&bytes[..end], &mut back).is_err(), "cut at {end}");
        }
        for at in 0..bytes.len() {
            for change in [1, 0x55, 0xff] {
                let mut bytes = bytes.clone();
                bytes[at] ^= change;
                let _ = unpack(&bytes, &mut back);
            }
        }
    }
    // A word that is like one before the first.
    let steps = |steps: u32, more: &[u8]| [&[7; 8], &steps.to_le_bytes()[..], more].concat();
    assert!(bc1(&steps(1, &[]), &mut back[..4]).is_ok());
    assert!(bc1(&steps(2, &[0]), &mut back[..4]).is_err());
    assert!(bc1(&steps(3, &[0, 0]), &mut back[..4]).is_err());
}

/// A file that is gone at the end of the test.
struct Temporary(PathBuf);

impl Temporary {
    fn new(name: &str, bytes: &[u8]) -> Temporary {
        let name = format!("ws-loops-{}-{name}.mov", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        Temporary(path)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Five small pictures of 24 x 20 points, stored as 32 x 32, every other one packed.
fn small() -> (Loop, Vec<Vec<u32>>) {
    let words: Vec<_> = (0..5).map(|seed| mixed(64, 2, seed)).collect();
    let pictures = words.iter().enumerate().map(|(i, words)| match i % 2 {
        0 => with_head(Kind::Bc1, false, &Packer::bc1(words).bytes),
        _ => plain(Kind::Bc1, words),
    });
    let film = Loop {
        size: [24, 20],
        rate: 25,
        pictures: pictures.collect(),
    };
    (film, words)
}

#[test]
fn every_picture_of_a_file_is_read_and_then_it_begins_again() {
    let (film, words) = small();
    let file = Temporary::new("small", &film.bytes());
    let mut film = Film::open(&file.0).unwrap();
    let facts = film.facts();
    assert_eq!((facts.size, facts.stored()), ([24, 20], [32, 32]));
    assert_eq!(
        (facts.kind, facts.count, facts.seconds),
        (Kind::Bc1, 5, 0.2)
    );
    let mut picture = Picture::default();
    for number in [0, 1, 2, 3, 4, 5, 8, 0, 5_000_000_001] {
        film.read(number, &mut picture).unwrap();
        assert!(picture.words == words[number as usize % 5], "{number}");
    }
    let numbers = [-1.0, 0.0, 0.039, 0.041, 0.199, 0.201, 40.001].map(|at| facts.number(at));
    assert_eq!(numbers, [0, 0, 0, 1, 4, 5, 1000]);
}

#[test]
fn a_file_that_is_no_loop_for_here_is_told_with_its_name() {
    let (film, _) = small();
    let why = |name: &str, bytes: &[u8]| {
        let file = Temporary::new(name, bytes);
        let why = Film::open(&file.0).unwrap_err();
        assert!(why.contains(&format!("{name}.mov: ")), "{why}");
        why
    };
    let bytes = film.bytes();
    assert!(why("cut", &bytes[..bytes.len() - 1]).ends_with("was not copied whole"));
    assert!(why("empty", b"").ends_with("was not copied whole"));
    let replaced = |from: &[u8], to: &[u8]| {
        let mut bytes = bytes.clone();
        let at = bytes.windows(from.len()).rposition(|one| one == from);
        bytes[at.unwrap()..][..to.len()].copy_from_slice(to);
        bytes
    };
    let other = why("codec", &replaced(b"DXD3", b"avc1"));
    assert!(
        other.ends_with("no video in the DXV3 codec in it"),
        "{other}"
    );
    let mut wide = film.clone();
    wide.size = [8193, 16];
    assert!(why("wide", &wide.bytes()).ends_with("8193 x 16 points are too many"));
    let mut foreign = film;
    foreign.pictures[0][..4].copy_from_slice(b"6CGY");
    assert!(why("packing", &foreign.bytes()).ends_with("nobody here knows"));
    let missing = Film::open(&std::env::temp_dir().join("ws-loops-none.mov"));
    assert!(missing.unwrap_err().contains("ws-loops-none.mov: "));
}

#[test]
fn a_damaged_head_never_ends_the_program() {
    let bytes = small().0.bytes();
    let end = bytes.len() as u64;
    let head = bytes.windows(4).rposition(|name| name == b"moov").unwrap() - 4;
    assert!(movie::read(&mut Cursor::new(&bytes)).is_ok());
    for at in (0..28).chain(head..bytes.len()) {
        assert!(
            movie::read(&mut Cursor::new(&bytes[..at])).is_err(),
            "cut at {at}"
        );
        for change in [1, 0x40, 0x80, 0xff] {
            let mut bytes = bytes.clone();
            bytes[at] ^= change;
            if let Ok(movie) = movie::read(&mut Cursor::new(bytes)) {
                let mut places = movie.places.iter();
                assert!(places.all(|(at, length)| at + *length as u64 <= end));
            }
        }
    }
}

#[test]
fn a_photo_is_a_loop_of_one_picture() {
    let points = [[255, 0, 0, 255], [0, 128, 0, 64], [1, 2, 3, 0]];
    let folder = std::env::temp_dir();
    let path = folder.join(format!("ws-loops-{}-photo.PNG", std::process::id()));
    let photo = image::RgbaImage::from_raw(3, 1, points.concat()).unwrap();
    photo
        .save_with_format(&path, image::ImageFormat::Png)
        .unwrap();
    let file = Temporary(path);
    let mut film = Film::open(&file.0).unwrap();
    let facts = film.facts();
    assert_eq!((facts.size, facts.stored()), ([3, 1], [3, 1]));
    assert_eq!((facts.kind, facts.number(1e9)), (Kind::Plain, 0));
    let mut picture = Picture::default();
    film.read(7, &mut picture).unwrap();
    assert_eq!(picture.words, points.map(u32::from_le_bytes));
    std::fs::write(&file.0, "no photo").unwrap();
    let why = Film::open(&file.0).unwrap_err();
    assert!(why.contains("photo.PNG: "), "{why}");
}

fn until(what: &str, mut reached: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !reached() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// A loop of 100 pictures, ten in a second, each of a colour of its own.
fn hundred() -> Loop {
    let size = [16, 16];
    let picture = |number| plain(Kind::Bc1, &alike(size, number));
    Loop {
        size,
        rate: 10,
        pictures: (0..100).map(picture).collect(),
    }
}

fn number(player: &Player) -> Option<u32> {
    player.picture().map(|picture| picture.words[0] >> 16)
}

#[test]
fn a_loop_plays_by_the_time_and_goes_round() {
    let file = Temporary::new("plays", &hundred().bytes());
    let mut player = Player::open(&file.0).unwrap();
    until("it is never ready", || player.is_ready());
    assert_eq!(player.facts().unwrap().count, 100);
    assert_eq!(number(&player), None, "it has not started");
    assert!(player.go(0.0));
    assert_eq!(number(&player), Some(0));
    assert!(!player.go(0.05), "it is the same picture");
    for step in 1..=230 {
        // Nothing is late when the thread has the time to read.
        until("no picture comes", || {
            player.is_ready() && player.has_next()
        });
        assert!(player.go(f64::from(step) / 10.0 + 0.01));
        assert_eq!(number(&player), Some(step % 100));
    }
    assert_eq!((player.missed(), player.trouble()), (0, None));
}

#[test]
fn what_is_late_is_left_out_and_the_picture_stays_meanwhile() {
    let file = Temporary::new("late", &hundred().bytes());
    let mut player = Player::open(&file.0).unwrap();
    until("it is never ready", || player.has_next());
    player.go(0.0);
    // A jump over far more than what is read ahead.
    player.go(5.01);
    assert!(number(&player).unwrap() < 50);
    assert_eq!(player.missed(), 1);
    until("it never comes there", || {
        player.go(5.02);
        number(&player) == Some(50)
    });
    assert_eq!(player.missed(), 1, "one picture is counted once");
}

#[test]
fn a_damaged_picture_leaves_the_one_before_it() {
    let mut film = hundred();
    film.pictures[1] = with_head(Kind::Bc1, false, &[1, 2, 3]);
    let file = Temporary::new("damaged", &film.bytes());
    let mut player = Player::open(&file.0).unwrap();
    until("the trouble is not told", || {
        player.go(0.15);
        player.trouble().is_some()
    });
    assert!(player.trouble().unwrap().ends_with("picture 1 is damaged"));
    assert_ne!(number(&player), Some(1));
    until("it does not go on", || {
        player.go(0.25);
        number(&player) == Some(2)
    });
}

#[test]
fn a_loop_that_is_not_there_is_told() {
    let mut player = Player::open(&std::env::temp_dir().join("ws-loops-nowhere.mov")).unwrap();
    until("the trouble is not told", || {
        assert!(!player.go(1.0));
        player.trouble().is_some()
    });
    assert!(player.trouble().unwrap().contains("ws-loops-nowhere.mov"));
    assert!(!player.is_ready() && player.facts().is_none());
}
