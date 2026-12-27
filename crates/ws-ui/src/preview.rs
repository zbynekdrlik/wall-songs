//! What a type of animation looks like, for the operator who chooses one. It is worked out by the
//! same [`Moves`] as the picture on the wall and written as CSS. Light, sparks and disturbances
//! are only hinted at: the wall has a graphics card for them, a tablet mostly does not.

use ws_model::moves::LEAVE_SECONDS;
use ws_model::{Colour, Frame, Look, Moment, Moves, Paint, Sound, Theme, Type};

/// What moves in the preview.
pub const TEXT: [&str; 2] = ["Radujme", "sa!"];

/// It starts again after this many seconds.
pub const EVERY: f64 = 4.0;
/// The text is on for this long, then it leaves as when the next slide comes.
const ON: f64 = 3.4;
/// Beats a minute of the drum in it.
const BPM: f64 = 120.0;
/// The height of a capital letter in the usual fonts; all the lengths are measured in it.
const CAPITAL: f32 = 0.7;
/// How far the viewer is, in the same measure as in the engine.
const VIEWER: f32 = 5.5;

pub struct Preview {
    moves: Moves,
    colour: Colour,
    accent: Colour,
    glow: Colour,
}

impl Preview {
    /// `None` when the type cannot be shown; the service has refused such a theme already.
    pub fn new(theme: &Theme, kind: &Type) -> Option<Preview> {
        let frame = Frame {
            words: TEXT.len(),
            letters: TEXT.iter().map(|word| word.chars().count()).sum(),
            bpm: BPM,
            seconds: None,
            sung: None,
        };
        Some(Preview {
            moves: theme.moves(kind, &frame).ok()?,
            colour: theme.style.colour,
            accent: theme.style.accent,
            glow: theme.style.glow,
        })
    }

    pub fn whole(&self, now: f64) -> String {
        moment(now).map_or(NOTHING.into(), |moment| {
            let left = 1.0 - moment.leaving.unwrap_or(0.0) as f32;
            geometry(&self.moves.whole(&moment), left)
        })
    }

    pub fn word(&self, word: usize, now: f64) -> String {
        moment(now).map_or(String::new(), |moment| {
            geometry(&self.moves.word(word, &moment), 1.0)
        })
    }

    /// The letters are counted through the whole text.
    pub fn letter(&self, word: usize, letter: usize, now: f64) -> String {
        moment(now).map_or(String::new(), |moment| {
            let look = self.moves.letter(letter, &moment);
            let paint = self.moves.whole(&moment).paint;
            let paint = paint.with(self.moves.word(word, &moment).paint);
            geometry(&look, 1.0) + &self.paint(&paint.with(look.paint))
        })
    }

    /// The colours, which all the levels together make.
    fn paint(&self, paint: &Paint) -> String {
        let accent = paint.accent.clamp(0.0, 1.0);
        let mix = |from: u8, to: u8| f32::from(from) + (f32::from(to) - f32::from(from)) * accent;
        let (from, to) = (self.colour, self.accent);
        let [r, g, b] = [(from.r, to.r), (from.g, to.g), (from.b, to.b)].map(|(a, b)| mix(a, b));
        let mut css = format!("color:rgb({r:.0} {g:.0} {b:.0}/{:.2});", paint.fill);
        let mut shadows = Vec::new();
        if paint.glow > 0.01 {
            let Colour { r, g, b } = self.glow;
            for (wide, strong) in [(0.1, 0.9), (0.45, 0.6)] {
                let strong = (paint.glow * strong).min(1.0);
                shadows.push(format!("0 0 {wide}em rgb({r} {g} {b}/{strong:.2})"));
            }
        }
        if paint.split.abs() > 0.01 {
            let far = paint.split * CAPITAL;
            shadows.push(format!("{far:.3}em 0 rgb(255 0 80/.6)"));
            shadows.push(format!("{:.3}em 0 rgb(0 220 255/.6)", -far));
        }
        if !shadows.is_empty() {
            css += &format!("text-shadow:{};", shadows.join(","));
        }
        css
    }
}

const NOTHING: &str = "opacity:0;";

/// Where the text is in its run; `None` in the pause before the next one.
fn moment(now: f64) -> Option<Moment> {
    let seconds = now.rem_euclid(EVERY);
    let leaving = (seconds > ON).then_some((seconds - ON) / LEAVE_SECONDS);
    if leaving.is_some_and(|leaving| leaving >= 1.0) {
        return None;
    }
    let beat = (seconds * BPM / 60.0).fract() as f32;
    let strength = (-4.0 * beat).exp();
    Some(Moment {
        seconds,
        sound: Sound {
            low: strength,
            mid: strength * 0.5,
            high: strength * 0.25,
            level: strength * 0.6,
            ..Sound::SILENCE
        },
        leaving,
    })
}

/// Place, opacity, blur and cover of one part inside the one around it.
fn geometry(look: &Look, opacity: f32) -> String {
    let (place, paint) = (&look.place, &look.paint);
    let mut css = String::new();
    let opacity = opacity * paint.opacity;
    if opacity < 1.0 {
        css += &format!("opacity:{opacity:.3};");
    }
    let [x, y, z] = place.shift.map(|shift| shift * CAPITAL);
    let still = [
        x,
        y,
        z,
        place.tilt,
        place.turn,
        place.roll,
        place.scale - 1.0,
    ];
    if still.iter().any(|value| value.abs() > 0.0005) {
        css += &format!(
            "transform:perspective({VIEWER}em) translate3d({x:.3}em,{:.3}em,{z:.3}em) \
             rotateX({:.1}deg) rotateY({:.1}deg) rotateZ({:.1}deg) scale({:.3});",
            -y, place.tilt, place.turn, place.roll, place.scale
        );
    }
    if paint.blur > 0.005 {
        css += &format!("filter:blur({:.3}em);", paint.blur * CAPITAL / 2.0);
    }
    if place.spacing.abs() > 0.0005 {
        css += &format!("letter-spacing:{:.3}em;", place.spacing * CAPITAL);
    }
    if look.covered.iter().any(|covered| *covered > 0.0) {
        // A side that is not covered leaves room for what reaches out of the letter.
        let side = |covered: f32| match covered > 0.0 {
            true => covered * 100.0,
            false => -50.0,
        };
        let [left, bottom, right, top] = look.covered.map(side);
        css += &format!("clip-path:inset({top:.1}% {right:.1}% {bottom:.1}% {left:.1}%);");
    }
    css
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_model::Place;

    fn theme(types: &str) -> Theme {
        let head = "name = \"t\"\n[style]\nfont = \"x\"\nweight = 800\nsize = 1\ncapitals = false\n\
                    colour = \"#ff0000\"\nglow = \"#010203\"\naccent = \"#0000ff\"\n";
        Theme::from_toml(&format!("{head}{types}")).unwrap()
    }

    fn all(preview: &Preview, now: f64) -> String {
        preview.whole(now) + &preview.word(1, now) + &preview.letter(1, 8, now)
    }

    #[test]
    fn every_shipped_type_comes_stays_and_goes() {
        let theme = theme("");
        assert_eq!(theme.types.len(), 6);
        let mut seen: Vec<String> = Vec::new();
        for kind in &theme.types {
            let preview = Preview::new(&theme, kind).unwrap();
            let name = &kind.name;
            // It moves while it comes, each type in its own way.
            let coming: String = [0.1, 0.2, 0.3].map(|at| all(&preview, at)).concat();
            assert!(!seen.contains(&coming), "{name} looks like another one");
            seen.push(coming);
            // Then it can be read: nothing hides it.
            for now in [2.0, 3.0] {
                let css = all(&preview, now);
                assert!(!css.contains("clip-path"), "{name} at {now}: {css}");
                assert!(!css.contains("blur"), "{name} at {now}: {css}");
                assert!(!css.contains("opacity:0"), "{name} at {now}: {css}");
            }
            assert_eq!(preview.whole(3.7), NOTHING, "{name}");
            // And again from the beginning.
            assert_eq!(all(&preview, EVERY + 0.25), all(&preview, 0.25));
        }
    }

    #[test]
    fn it_leaves_within_the_time_of_a_slide() {
        let theme = theme("[[types]]\nname = \"a\"\nmotion = []");
        let preview = Preview::new(&theme, &theme.types[0]).unwrap();
        assert_eq!(preview.whole(1.0), "");
        assert_eq!(preview.whole(ON + LEAVE_SECONDS / 2.0), "opacity:0.500;");
        assert_eq!(preview.whole(ON + LEAVE_SECONDS * 1.01), NOTHING);
    }

    #[test]
    fn it_leaves_only_after_its_time() {
        assert_eq!(moment(ON).unwrap().leaving, None);
        assert!(moment(ON + 0.01).unwrap().leaving.is_some());
    }

    #[test]
    fn the_words_come_one_after_the_other() {
        let theme = theme("[[types]]\nname = \"a\"\nmotion = \"settle\"");
        let preview = Preview::new(&theme, &theme.types[0]).unwrap();
        assert!(preview.word(1, 0.0).contains("opacity:0"), "not there yet");
        assert_ne!(preview.word(0, 0.1), preview.word(1, 0.1));
        assert_eq!(preview.word(1, 2.0), "");
    }

    #[test]
    fn the_text_hears_a_drum_on_every_beat() {
        let sound = |now| moment(now).unwrap().sound;
        let hit = Sound {
            low: 1.0,
            mid: 0.5,
            high: 0.25,
            level: 0.6,
            ..Sound::SILENCE
        };
        assert_eq!(sound(0.0), hit);
        assert_eq!(sound(60.0 / BPM), hit);
        assert!(sound(30.0 / BPM).low < 0.2, "it dies away");
    }

    #[test]
    fn a_look_is_written_as_css() {
        assert_eq!(geometry(&Look::PLAIN, 1.0), "");
        let look = Look {
            place: Place {
                shift: [1.0, 2.0, -1.0],
                tilt: 10.0,
                turn: 20.0,
                roll: 30.0,
                scale: 2.0,
                spacing: 0.1,
            },
            covered: [0.0, 0.25, 0.0, 0.0],
            ..Look::PLAIN
        };
        // Up is less in CSS, and the angles go the same way there.
        let expected = "opacity:0.500;transform:perspective(5.5em) \
                        translate3d(0.700em,-1.400em,-0.700em) rotateX(10.0deg) rotateY(20.0deg) \
                        rotateZ(30.0deg) scale(2.000);letter-spacing:0.070em;\
                        clip-path:inset(-50.0% -50.0% 25.0% -50.0%);";
        assert_eq!(geometry(&look, 0.5), expected);
    }

    #[test]
    fn what_nobody_can_see_is_not_written() {
        let plain = Look::PLAIN;
        let place = |place| geometry(&Look { place, ..plain }, 1.0);
        let paint = |paint| geometry(&Look { paint, ..plain }, 1.0);
        let turned = |turn| Place {
            turn,
            ..plain.place
        };
        assert_eq!(place(turned(0.0005)), "");
        assert!(place(turned(0.1)).contains("rotateY(0.1deg)"));
        let wide = |spacing| Place {
            spacing,
            ..plain.place
        };
        assert_eq!(place(wide(0.0005)), "");
        assert_eq!(place(wide(-0.1)), "letter-spacing:-0.070em;");
        let blurred = |blur| Paint {
            blur,
            ..plain.paint
        };
        assert_eq!(paint(blurred(0.005)), "");
        assert_eq!(paint(blurred(0.2)), "filter:blur(0.070em);");
        let half = Look {
            paint: Paint {
                opacity: 0.5,
                ..plain.paint
            },
            ..plain
        };
        assert_eq!(geometry(&half, 0.5), "opacity:0.250;");
    }

    #[test]
    fn the_colours_are_those_of_the_theme() {
        let theme = theme("");
        let preview = Preview::new(&theme, &theme.types[0]).unwrap();
        let css = |paint| preview.paint(&paint);
        let plain = Look::PLAIN.paint;
        assert_eq!(css(plain), "color:rgb(255 0 0/1.00);");
        let half = Paint {
            accent: 0.5,
            glow: 1.0,
            ..plain
        };
        let expected = "color:rgb(128 0 128/1.00);text-shadow:0 0 0.1em rgb(1 2 3/0.90),\
                        0 0 0.45em rgb(1 2 3/0.60);";
        assert_eq!(css(half), expected);
        for faint in [
            Paint {
                glow: 0.01,
                ..plain
            },
            Paint {
                split: 0.01,
                ..plain
            },
        ] {
            assert_eq!(css(faint), css(plain));
        }
        let split = Paint {
            split: 0.1,
            ..plain
        };
        assert!(css(split).contains("0.070em 0 rgb(255 0 80/.6),-0.070em 0 rgb(0 220 255/.6)"));
    }
}
