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

fn sound(path: &Path, samples: &[f32]) {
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
