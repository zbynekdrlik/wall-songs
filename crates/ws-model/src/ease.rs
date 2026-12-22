//! How a value travels from one key to the next.

use serde::Deserialize;
use simple_easing as curve;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ease {
    #[default]
    Linear,
    /// Starts slowly and hits the key at full speed: a landing.
    In,
    /// Starts fast and settles.
    Out,
    /// Starts and ends slowly.
    Smooth,
    /// Almost all of the way at once, then a long settling.
    Snap,
    /// Goes a little too far and comes back.
    Over,
    /// Goes a little back first, like a jump.
    Windup,
    /// Falls on the key and bounces off it a few times.
    Bounce,
    /// Swings around the key like a spring.
    Spring,
    /// Stays where it was and jumps when the time is over.
    Hold,
}

impl Ease {
    /// The part of the way done at the part `t` of the time. `t` goes from 0 to 1; the way may
    /// leave that range in between.
    pub fn at(self, t: f32) -> f32 {
        match self {
            Ease::Linear => t,
            Ease::In => curve::cubic_in(t),
            Ease::Out => curve::cubic_out(t),
            Ease::Smooth => t * t * (3.0 - 2.0 * t),
            Ease::Snap => curve::expo_out(t),
            Ease::Over => curve::back_out(t),
            Ease::Windup => curve::back_in(t),
            Ease::Bounce => curve::bounce_out(t),
            Ease::Spring => curve::elastic_out(t),
            Ease::Hold => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVING: [Ease; 9] = [
        Ease::Linear,
        Ease::In,
        Ease::Out,
        Ease::Smooth,
        Ease::Snap,
        Ease::Over,
        Ease::Windup,
        Ease::Bounce,
        Ease::Spring,
    ];

    #[test]
    fn every_way_goes_from_zero_to_one() {
        for ease in MOVING {
            assert!(ease.at(0.0).abs() < 1e-5, "{ease:?} {}", ease.at(0.0));
            assert!((ease.at(1.0) - 1.0).abs() < 1e-5, "{ease:?}");
        }
    }

    #[test]
    fn each_way_has_its_own_character() {
        let ways = |ease: Ease| (0..=100).map(move |i| ease.at(i as f32 / 100.0));
        let highest = |ease| ways(ease).fold(f32::MIN, f32::max);
        let lowest = |ease| ways(ease).fold(f32::MAX, f32::min);
        assert_eq!(Ease::Linear.at(0.25), 0.25);
        assert_eq!(Ease::In.at(0.5), 0.125);
        assert_eq!(Ease::Out.at(0.5), 0.875);
        assert_eq!(Ease::Smooth.at(0.25), 0.15625);
        assert!(Ease::Snap.at(0.3) > 0.85 && highest(Ease::Snap) <= 1.0);
        assert!((1.05..1.15).contains(&highest(Ease::Over)));
        assert!((-0.15..-0.05).contains(&lowest(Ease::Windup)));
        assert!((1.1..1.5).contains(&highest(Ease::Spring)));
        // It touches the ground more than once and never goes through it.
        assert!(highest(Ease::Bounce) < 1.0001);
        let bounce: Vec<f32> = ways(Ease::Bounce).collect();
        let turns = bounce.windows(3).filter(|w| w[1] > w[0] && w[1] > w[2]);
        assert_eq!(turns.count(), 3);
        assert_eq!([Ease::Hold.at(0.0), Ease::Hold.at(0.99)], [0.0, 0.0]);
    }
}
