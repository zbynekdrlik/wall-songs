use super::*;
use candle_core::Device;
use std::f64::consts::TAU;

fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// What `transformers` said to the same sound: see `tests/data/make.py`.
fn answer(name: &str) -> Vec<Vec<f32>> {
    let answers = data().join("answers.safetensors");
    let answers = candle_core::safetensors::load(answers, &Device::Cpu).expect("it is there");
    answers[name].to_vec2().expect("rows of numbers")
}

/// A tone that climbs, with a click every half a second.
fn climbing(seconds: usize) -> Vec<f32> {
    let rate = RATE as usize;
    let sample = |i: usize| {
        let time = i as f64 / f64::from(RATE);
        let tone = 0.3 * (TAU * (110.0 * time + 40.0 * time * time)).sin();
        let click = if i.is_multiple_of(rate / 2) { 0.5 } else { 0.0 };
        (tone + click) as f32
    };
    (0..seconds * rate).map(sample).collect()
}

fn furthest(a: &[Vec<f32>], b: &[Vec<f32>]) -> f32 {
    assert_eq!(a.len(), b.len());
    let pairs = a.iter().flatten().zip(b.iter().flatten());
    pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

fn rows(all: &[f32], wide: usize, every: usize) -> Vec<Vec<f32>> {
    let rows = all.chunks_exact(wide).step_by(every);
    rows.map(<[f32]>::to_vec).collect()
}

#[test]
fn the_sound_is_prepared_as_the_network_has_learned_it() {
    let features = Ear::new().features(&climbing(28));
    assert_eq!(features.len(), 1_399 * sound::WIDE);
    let apart = furthest(&rows(&features, sound::WIDE, 100), &answer("features"));
    assert!(apart < 0.01, "{apart}");
}

#[test]
fn the_network_says_what_the_original_says_over_the_seam_of_two_pieces() {
    let listener = Listener::open(&data()).expect("it is a good folder");
    let mut done = Vec::new();
    let heard = listener.hear(&climbing(29), |part| {
        done.push(part);
        true
    });
    let heard = heard.expect("it works").expect("nobody ended it");
    assert_eq!(done, [0.0, 26.0 / 29.0]);
    assert_eq!((heard.wide, heard.said.len()), (12, 1_449 * 12));
    let apart = furthest(&rows(&heard.said, 12, 25), &answer("letters"));
    assert!(apart < 0.01, "{apart}");
    let line = Line {
        words: vec!["doba".into(), "sa".into()],
        from: 25.0,
        to: 28.0,
        due: 25.0,
    };
    let sung = heard.find(&[line]).expect("it fits");
    let words = &sung[0].words;
    assert!(
        words[0] >= 25.0 && words[0] < words[1] && words[1] < 28.0,
        "{words:?}"
    );
}

#[test]
fn listening_can_be_ended_and_a_sound_can_be_too_short() {
    let listener = Listener::open(&data()).expect("it is a good folder");
    let ended = listener.hear(&climbing(1), |_| false).expect("it works");
    assert!(ended.is_none());
    for samples in [0, 1, 399, 400, 559] {
        let heard = listener.hear(&climbing(1)[..samples], |_| true);
        let heard = heard.expect("it works").expect("nobody ended it");
        assert!(heard.said.is_empty(), "{samples}");
    }
    let heard = listener.hear(&climbing(1)[..560], |_| true);
    let heard = heard.expect("it works").expect("nobody ended it");
    assert_eq!(heard.said.len(), 12);
    assert!(heard.said.iter().all(|one| one.is_finite()));
}
