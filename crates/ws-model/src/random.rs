//! Disorder that is the same every time: a number made from what it is for, without any state.

/// A number from -1 to 1. Every other argument gives another, unrelated one.
pub fn noise(seed: u32, part: usize, what: u32, step: i64) -> f32 {
    let mut hash = 0;
    for input in [u64::from(seed), part as u64, u64::from(what), step as u64] {
        hash = mix(hash ^ input);
    }
    // The upper 24 bits fit into an f32 exactly.
    (hash >> 40) as f32 / (1 << 23) as f32 - 1.0
}

/// One step of the generator SplitMix64: a small change of the input changes half of the bits.
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_published_generator() {
        // The first number of SplitMix64 with the seed 0.
        assert_eq!(mix(0), 0xe220_a839_7b1d_cdaf);
    }

    #[test]
    fn the_same_question_has_the_same_answer_and_another_one_another() {
        let first = noise(1, 2, 3, 4);
        assert_eq!(first, noise(1, 2, 3, 4));
        for other in [
            noise(2, 2, 3, 4),
            noise(1, 3, 3, 4),
            noise(1, 2, 4, 4),
            noise(1, 2, 3, 5),
            noise(1, 2, 3, -4),
        ] {
            assert_ne!(first, other);
        }
    }

    #[test]
    fn the_numbers_fill_the_whole_range_evenly() {
        let numbers: Vec<f32> = (0..4000).map(|i| noise(0, i, 0, 0)).collect();
        assert!(numbers.iter().all(|n| (-1.0..1.0).contains(n)));
        for quarter in 0..4 {
            let from = -1.0 + quarter as f32 * 0.5;
            let inside = numbers.iter().filter(|n| (from..from + 0.5).contains(*n));
            assert!((900..1100).contains(&inside.count()), "from {from}");
        }
    }
}
