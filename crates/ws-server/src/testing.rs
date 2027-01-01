//! What several tests need.

use std::path::{Path, PathBuf};

/// A folder of its own; it is removed at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("ws-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    pub fn write_sound(&self, name: &str, samples: &[f32]) -> PathBuf {
        let path = self.0.join(name);
        sound(&path, samples);
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

/// A loop of 25 pictures a second, each of one colour: red, green and blue of 5, 6 and 5 bits.
pub fn film(path: &Path, size: [u32; 2], colours: &[u16]) {
    use film_source::write::{Loop, alike, plain};
    let pictures = colours.iter().map(|colour| alike(size, *colour));
    let film = Loop {
        size,
        rate: 25,
        pictures: pictures
            .map(|words| plain(film_source::Kind::Bc1, &words))
            .collect(),
    };
    film.save(path).unwrap();
}

/// One side of 48 000 samples a second.
pub fn sound(path: &Path, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut file = hound::WavWriter::create(path, spec).unwrap();
    for sample in samples {
        file.write_sample(*sample).unwrap();
    }
    file.finalize().unwrap();
}

/// Silence, and from `from` to `to` seconds a loud deep tone.
pub fn tone(from: f64, to: f64) -> Vec<f32> {
    let samples = 0..(to * 48_000.0) as u32;
    let sample = |i| {
        let seconds = f64::from(i) / 48_000.0;
        let wave = (seconds * 60.0 * std::f64::consts::TAU).sin() as f32;
        if seconds < from { 0.0 } else { 0.5 * wave }
    };
    samples.map(sample).collect()
}

/// Something is hit at these seconds and hisses for a moment, over a hum: a band to the ear.
pub fn struck(seconds: usize, moments: &[f64]) -> Vec<f32> {
    let hum = |i| 0.05 * (f64::from(i) * 0.014).sin();
    let mut sound: Vec<f64> = (0..seconds as u32 * 48_000).map(hum).collect();
    for moment in moments {
        let from = (moment * 48_000.0) as usize;
        for (i, sample) in sound[from..].iter_mut().take(4_800).enumerate() {
            let i = i as f64;
            *sample += 0.4 * (-i / 800.0).exp() * (i * i * 0.7).sin();
        }
    }
    sound.into_iter().map(|sample| sample as f32).collect()
}

/// When the drums of a made-up song hit: never twice after the same pause.
pub fn drums() -> Vec<f64> {
    let hit = |n: u32| 2.2 + f64::from(n) * 0.4 + f64::from(n * n % 7) * 0.03;
    (0..36).map(hit).collect()
}

/// The same for music that has nothing to do with it.
pub fn other() -> Vec<f64> {
    let hit = |n: u32| 2.0 + f64::from(n) * 0.47 + f64::from(n * 5 % 11) * 0.023;
    (0..36).map(hit).collect()
}

/// Waits for something that another thread does, but not for ever.
pub fn soon<T>(mut look: impl FnMut() -> Option<T>) -> T {
    for _ in 0..2000 {
        if let Some(found) = look() {
            return found;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("it did not come in ten seconds");
}
