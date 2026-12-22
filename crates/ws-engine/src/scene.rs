//! A picture before it is drawn: every letter of a phrase with its place in space and its paint
//! at one moment, its shadow, and the sparks on its edge.

use crate::field::MARGIN;
use crate::layout::{Ends, Laid};
use crate::space::{Sheet, corners, frame, in_picture};
use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Vec2};
use ws_model::random::noise;
use ws_model::{Look, Moment, Moves, Paint, Sound};

/// How long the shutter of the camera is open, in seconds: one picture of the stream. What moves
/// is blurred along its way, as on a film.
pub const SHUTTER: f64 = 1.0 / 60.0;
/// A spark is as bright as this much of `sparkles` is left above its own place among them.
const SPARK_FADE: f32 = 0.1;
/// Samples of a letter that is blurred, at most.
const TAPS: f32 = 16.0;
/// Up to this many field pixels a blur is a soft edge; a wider one needs more samples.
const SOFT_EDGE: f32 = 10.0;
/// One more sample for every so many units of the way during one picture.
const TAP_WAY: f32 = 3.0;
/// The longest trail of a letter that turned over, in canvas units.
const TRAIL: f32 = 100.0;
/// The largest pixel of a picture this is made for, in canvas units: the soft edge of a letter.
const PIXEL: f32 = 3.0;
/// Half of the width of the line along the edge, in heights of a capital letter.
const LINE: f32 = 0.014;
/// The soft end of a cover, in field pixels to both sides. The shader knows it too.
pub const COVER_EDGE: f32 = 8.0;

/// The end of what is not covered, in field pixels: beyond every glyph, and near enough that the
/// soft end is still a number of its own beside it.
const OPEN: f32 = 1e5;

/// The shadow of a letter on the wall: how far down and to the right and how soft, in heights of
/// a capital letter, and how much both grow with the height of the letter above the wall. At the
/// last height it is gone.
const SHADOW: f32 = 0.035;
const SHADOW_BLUR: f32 = 0.05;
const SHADOW_LIFT: f32 = 0.12;
const SHADOW_GONE: f32 = 2.0;

/// Sparks one glyph can have at the same time.
pub const SPARKS: usize = 5;

/// One glyph of a picture, as the shader reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Glyph {
    /// The part of the canvas the letter can touch, and its light: left, bottom, right, top.
    pub area: Ends,
    pub lit: Ends,
    /// From the canvas to its distance field, at this moment and when the shutter opened.
    pub now: [[f32; 4]; 3],
    pub before: [[f32; 4]; 3],
    /// The middle of the field in the texture and half of its size in pixels.
    pub cell: [f32; 4],
    /// What is not covered: left, bottom, right, top, in field pixels from the middle.
    pub window: Ends,
    /// Linear colours, each with its strength.
    pub fill: [f32; 4],
    pub outline: [f32; 4],
    pub glow: [f32; 4],
    /// Opacity, blur and half of the outline in field pixels, samples.
    pub view: [f32; 4],
    /// Distance between the colours, size of the tear, its number, how much of the strips is cut.
    pub torn: [f32; 4],
    /// How far the middle is above the line the letter stands on, in field pixels, and 1 when a
    /// cover or strips hide a part of it.
    pub above: [f32; 4],
}

/// A small star.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Spark {
    pub centre: [f32; 2],
    pub size: f32,
    pub strength: f32,
    /// Linear, and the angle of the star in turns.
    pub colour: [f32; 4],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    /// Drawn in this order: the light of the letters is between the shadows and the letters.
    pub shadows: Vec<Glyph>,
    pub glyphs: Vec<Glyph>,
    pub sparks: Vec<Spark>,
    /// Drawn on black instead of on nothing: it covers what is under the picture.
    pub black: bool,
}

impl Scene {
    /// Nothing but black.
    pub fn black() -> Scene {
        Scene {
            black: true,
            ..Scene::default()
        }
    }
}

/// The colours of one phrase, linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colours {
    pub letters: [f32; 3],
    pub accent: [f32; 3],
    pub glow: [f32; 3],
    pub outline: [f32; 3],
    pub shadow: [f32; 3],
    pub shadow_strength: f32,
}

/// What the lanes say about every part of a phrase at one moment.
struct Pose {
    whole: Look,
    words: Vec<Look>,
    letters: Vec<Look>,
}

impl Pose {
    fn at(laid: &Laid, moves: &Moves, moment: &Moment) -> Pose {
        Pose {
            whole: moves.whole(moment),
            words: (0..laid.words.len())
                .map(|word| moves.word(word, moment))
                .collect(),
            letters: (0..laid.letters.len())
                .map(|letter| moves.letter(letter, moment))
                .collect(),
        }
    }

    /// The coordinates of every letter: each level moves around its own middle and carries the
    /// levels inside it along.
    fn frames(&self, laid: &Laid) -> Vec<Affine3A> {
        let capital = laid.capital;
        let middle = Vec2::from(laid.centre);
        let wide = self.whole.place.spacing * capital;
        let whole = frame(middle, 0.0, &self.whole.place, capital);
        let words: Vec<Affine3A> = laid
            .words
            .iter()
            .zip(&self.words)
            .map(|(word, look)| {
                let at = Vec2::from(word.centre) - middle;
                whole * frame(at, wide * word.step, &look.place, capital)
            })
            .collect();
        laid.letters
            .iter()
            .zip(&self.letters)
            .map(|(letter, look)| {
                let word = letter.word;
                let at = Vec2::from(letter.centre) - Vec2::from(laid.words[word].centre);
                let wide = wide + self.words[word].place.spacing * capital;
                words[word] * frame(at, wide * letter.step, &look.place, capital)
            })
            .collect()
    }

    /// What is not covered of a letter: left, bottom, right, top on the canvas, before anything
    /// moves. `None` when all of it is covered.
    fn window(&self, laid: &Laid, letter: usize) -> Option<Ends> {
        let own = &laid.letters[letter];
        let edge = COVER_EDGE * laid.unit;
        let levels = [
            (&self.whole, laid.ends),
            (&self.words[own.word], laid.words[own.word].ends),
            (&self.letters[letter], own.ends),
        ];
        let mut window = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
        for (look, ends) in levels {
            for side in 0..2 {
                // From where the first bit would disappear to where the last one has.
                let (low, high) = (ends[side] - edge, ends[side + 2] + edge);
                let (from, to) = (look.covered[side], look.covered[side + 2]);
                if from + to >= 1.0 {
                    return None;
                }
                if from > 0.0 {
                    window[side] = window[side].max(low + (high - low) * from);
                }
                if to > 0.0 {
                    window[side + 2] = window[side + 2].min(high - (high - low) * to);
                }
            }
        }
        Some(window)
    }
}

impl Scene {
    /// Adds a phrase as it is at the moment, blurred along its way since `before`, the sound of
    /// one [`SHUTTER`] ago. `strength` weakens all of it, its light, its shadow and its sparks
    /// too.
    pub fn add(
        &mut self,
        laid: &Laid,
        moves: &Moves,
        colours: &Colours,
        moment: &Moment,
        before: &Sound,
        strength: f32,
    ) {
        let strength = strength.clamp(0.0, 1.0);
        let now = Pose::at(laid, moves, moment);
        let opened = Moment {
            seconds: (moment.seconds - SHUTTER).max(0.0),
            sound: *before,
            ..moment.earlier(SHUTTER)
        };
        let frames = now.frames(laid);
        let frames_before = Pose::at(laid, moves, &opened).frames(laid);

        let mut letters = Vec::new();
        for (number, glyph) in laid.glyphs.iter().enumerate() {
            let letter = &laid.letters[glyph.letter];
            let paint = (now.whole.paint)
                .with(now.words[letter.word].paint)
                .with(now.letters[glyph.letter].paint);
            let centre = Vec2::from(glyph.centre) - Vec2::from(letter.centre);
            let sheet = |frames: &[Affine3A]| Sheet::new(frames[glyph.letter], centre, laid.unit);
            let piece = Piece {
                half: Vec2::from(glyph.spot.size) / 2.0,
                now: sheet(&frames),
                before: sheet(&frames_before),
            };
            let opacity = paint.opacity * strength * piece.now.visible(piece.half);
            if opacity <= 0.0 {
                continue;
            }
            let Some(window) = now.window(laid, glyph.letter) else {
                continue;
            };
            let window = [0, 1, 2, 3].map(|side: usize| {
                let end = (window[side] - glyph.centre[side % 2]) / laid.unit;
                end.clamp(-OPEN, OPEN)
            });
            let capital = laid.capital / laid.unit;
            let accent = paint.accent.clamp(0.0, 1.0);
            let covered = f32::from(u8::from(
                window != [-OPEN, -OPEN, OPEN, OPEN] || paint.strips > 0.0,
            ));
            let with = |[r, g, b]: [f32; 3], strength: f32| [r, g, b, strength];
            let mix =
                |i: usize| colours.letters[i] + (colours.accent[i] - colours.letters[i]) * accent;
            let plain = Glyph {
                area: [0.0; 4],
                lit: [0.0; 4],
                now: [[0.0; 4]; 3],
                before: [[0.0; 4]; 3],
                cell: [
                    glyph.spot.uv[0],
                    glyph.spot.uv[1],
                    piece.half.x,
                    piece.half.y,
                ],
                window,
                fill: with([mix(0), mix(1), mix(2)], paint.fill),
                outline: with(colours.outline, paint.outline.min(1.0)),
                glow: with(colours.glow, paint.glow),
                view: [opacity, 0.0, LINE * capital, 1.0],
                torn: [
                    paint.split * laid.capital,
                    paint.glitch.far * laid.capital,
                    paint.glitch.step,
                    paint.strips.min(1.0),
                ],
                above: [glyph.above / laid.unit, covered, 0.0, 0.0],
            };
            if let Some(shadow) = shadow(&plain, &piece, colours, &paint, laid) {
                self.shadows.push(shadow);
            }
            let amount = |ago| moves.sparkles(letter.word, glyph.letter, &moment.earlier(ago));
            let sparks = sparks(number, &glyph.spot.rim, moment.seconds, amount);
            self.sparks.extend(sparks.map(|spark| Spark {
                centre: piece.now.see(Vec2::from(spark.centre)).into(),
                size: spark.size * laid.capital,
                strength: spark.strength * opacity,
                // Almost white, with a touch of the light of the phrase.
                colour: [0, 1, 2, 3].map(|i: usize| match colours.glow.get(i) {
                    Some(channel) => 0.7 + 0.3 * channel,
                    None => spark.colour[3],
                }),
            }));
            if let Some(letter) = piece.on_canvas(plain, paint.blur * capital) {
                letters.push((piece.now.height(), letter));
            }
        }
        // The nearest one is drawn last. Letters at the same distance stay in their order.
        letters.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.glyphs
            .extend(letters.into_iter().map(|(_, letter)| letter));
    }

    pub(crate) fn glows(&self) -> bool {
        self.glyphs.iter().any(|glyph| glyph.glow[3] > 0.0)
    }
}

/// A glyph in space.
struct Piece {
    half: Vec2,
    now: Sheet,
    before: Sheet,
}

impl Piece {
    /// Finishes a glyph that is blurred this many field pixels wide. `None` when nothing of it
    /// is in the picture.
    fn on_canvas(&self, mut glyph: Glyph, blur: f32) -> Option<Glyph> {
        let half = self.half;
        // A letter that turned over, or that could not be seen, leaves only the trail of its middle.
        let turn = self.before.size(half) / self.now.size(half);
        let before = if self.before.visible(half) > 0.0 && (0.5..2.0).contains(&turn) {
            self.before
        } else {
            let way = self.before.see(Vec2::ZERO) - self.now.see(Vec2::ZERO);
            self.now.moved(way.clamp_length_max(TRAIL))
        };
        let way = corners(half)
            .map(|corner| self.now.see(corner).distance(before.see(corner)))
            .into_iter()
            .fold(0.0, f32::max);
        // A soft edge is one sample; what is only a little wider needs all of them.
        let wide = (blur - SOFT_EDGE) * TAPS;

        let [split, torn, ..] = glyph.torn;
        let aside = Vec2::new(split.abs() + torn, 0.0);
        let touched = |half: Vec2, more: f32| -> Ends {
            let seen = corners(half).map(|corner| self.now.see(corner));
            let opened = corners(half).map(|corner| before.see(corner));
            let all = || seen.iter().chain(&opened).copied();
            let low = all().fold(Vec2::MAX, Vec2::min) - aside - more;
            let high = all().fold(Vec2::MIN, Vec2::max) + aside + more;
            [low.x, low.y, high.x, high.y]
        };
        // The ink with its line and all that the shader makes soft around it.
        let ink = half - MARGIN + glyph.view[2] + 1.5 * blur + 1.0;
        glyph.area = touched(ink, PIXEL + way / TAPS);
        glyph.lit = touched(half, 0.0);
        if !in_picture(glyph.lit) {
            return None;
        }
        glyph.now = self.now.back()?;
        glyph.before = before.back()?;
        glyph.view[1] = blur;
        glyph.view[3] = (way / TAP_WAY).max(wide).ceil().clamp(1.0, TAPS);
        Some(glyph)
    }
}

/// The shadow falls to the lower right; that of a letter in front of the wall further and softer.
fn shadow(
    glyph: &Glyph,
    piece: &Piece,
    colours: &Colours,
    paint: &Paint,
    laid: &Laid,
) -> Option<Glyph> {
    let lift = piece.now.height().max(0.0) / laid.capital;
    let strength = colours.shadow_strength * paint.shadow * (1.0 - lift / SHADOW_GONE);
    if strength <= 0.0 {
        return None;
    }
    let far = (SHADOW + SHADOW_LIFT * lift) * laid.capital;
    let by = Vec2::new(far, -far);
    let cast = Piece {
        half: piece.half,
        now: piece.now.moved(by),
        before: piece.before.moved(by),
    };
    let blur = (SHADOW_BLUR + SHADOW_LIFT * lift + paint.blur) * laid.capital / laid.unit;
    let [r, g, b] = colours.shadow;
    let mut shadow = Glyph {
        fill: [r, g, b, glyph.fill[3]],
        outline: [r, g, b, glyph.outline[3]],
        glow: [0.0; 4],
        ..*glyph
    };
    shadow.view[0] *= strength.min(1.0);
    shadow.torn[0] = 0.0;
    cast.on_canvas(shadow, blur)
}

/// The sparks of one glyph, seen from the middle of its field; sizes in heights of a capital
/// letter. Every place lights up again and again, each time somewhere else on the edge. `amount`
/// tells how many there were to be so many seconds ago: a spark that was lit then lives to its
/// end.
fn sparks(
    glyph: usize,
    rim: &[[f32; 2]],
    seconds: f64,
    amount: impl Fn(f64) -> f32,
) -> impl Iterator<Item = Spark> {
    (0..SPARKS).filter_map(move |place| {
        let number = |what, step| (noise(place as u32, glyph, what, step) + 1.0) / 2.0;
        let life = f64::from(0.45 + 0.5 * number(20, 0));
        let turns = seconds / life + f64::from(number(21, 0));
        let (step, part) = (turns.floor() as i64, turns.fract() as f32);
        let amount = amount(turns.fract() * life);
        // How loud it was is not known, so where a spark follows that, it fades with it.
        let over = amount * (1.0 + SPARK_FADE) - number(22, step);
        let lit = (over / SPARK_FADE).clamp(0.0, 1.0);
        if lit <= 0.0 {
            return None;
        }
        let point = rim.get((number(23, step) * rim.len() as f32) as usize)?;
        let strength = (part * std::f32::consts::PI).sin();
        Some(Spark {
            centre: *point,
            size: (0.16 + 0.28 * number(24, step)) * (0.5 + 0.5 * strength),
            strength: strength * strength * lit * amount.min(1.0),
            colour: [1.0, 1.0, 1.0, 0.12 * (part - 0.5)],
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Fonts};
    use ws_model::{Hit, Playing, Song, Theme};

    /// A capital is 230 units high at this size.
    const CAPITAL: f32 = 230.0;

    fn content(phrase: &str) -> Content {
        let theme = Theme::from_toml(
            "name = \"t\"\n[style]\nfont = \"Anton\"\nweight = 400\nsize = 1\ncapitals = true\n\
             colour = \"#ffffff\"\nglow = \"#ff0000\"\naccent = \"#00ff00\"\noutline = \"#0000ff\"\n\
             shadow = 0.5\nshadow_colour = \"#000000\"",
        );
        let song = format!("number = 1\ntitle = \"x\"\nbpm = 60\n[[main]]\nnumber = 1\n{phrase}");
        let song = Song::from_toml(&song).unwrap();
        Content::prepare(song, &theme.unwrap(), &Fonts::built_in()).unwrap()
    }

    fn at(content: &Content, seconds: f64) -> Scene {
        let playing = Playing::new(0, seconds);
        content.scene(&[Some(playing), None], &Sound::SILENCE)
    }

    /// The text HI SA with one property set to one value.
    fn set(level: &str, property: &str, to: f32) -> Scene {
        let lane = format!("set = \"{property}\"\nkeys = [{{ second = 0, to = {to} }}]");
        at(
            &content(&format!("text = \"HI SA\"\n[[main.{level}]]\n{lane}")),
            1.0,
        )
    }

    fn middle(glyph: &Glyph) -> [f32; 2] {
        let [left, bottom, right, top] = glyph.area;
        [(left + right) / 2.0, (bottom + top) / 2.0]
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.1
    }

    /// A length in heights of a capital, in pixels of the field.
    fn to_field(capitals: f32) -> f32 {
        capitals * Fonts::built_in().fallback().capital() * crate::field::EM
    }

    #[test]
    fn a_text_that_stands_still_is_sharp_whole_and_has_its_shadow() {
        let scene = at(&content("text = \"HI SA\""), 1.0);
        assert_eq!((scene.glyphs.len(), scene.shadows.len()), (4, 4));
        assert!(scene.sparks.is_empty() && !scene.glows());
        for (letter, shadow) in scene.glyphs.iter().zip(&scene.shadows) {
            assert_eq!(letter.now, letter.before);
            assert_eq!(letter.fill, [1.0; 4]);
            assert_eq!(letter.outline, [0.0, 0.0, 1.0, 0.0]);
            assert_eq!(letter.glow, [1.0, 0.0, 0.0, 0.0]);
            let [opacity, blur, line, samples] = letter.view;
            assert_eq!((opacity, blur, samples), (1.0, 0.0, 1.0));
            assert!((1.0..4.0).contains(&line), "{line}");
            assert_eq!(letter.torn, [0.0; 4]);
            assert_eq!(letter.window, [-OPEN, -OPEN, OPEN, OPEN]);
            assert_eq!(letter.above[1], 0.0, "nothing hides it");
            let above = letter.above[0] - to_field(0.5);
            assert!(above.abs() < 3.0, "the middle of a capital: {above}");
            // Black, half as strong, a little lower and to the right, and soft.
            assert_eq!(shadow.fill, [0.0, 0.0, 0.0, 1.0]);
            assert_eq!((shadow.view[0], shadow.glow), (0.5, [0.0; 4]));
            let ([x, y], [sx, sy]) = (middle(letter), middle(shadow));
            assert!(near(sx - x, SHADOW * CAPITAL) && near(y - sy, SHADOW * CAPITAL));
            assert!((3.0..10.0).contains(&shadow.view[1]), "{}", shadow.view[1]);
        }
    }

    #[test]
    fn the_shadow_of_a_letter_in_the_air_is_further_softer_and_weaker() {
        let far = |scene: &Scene| middle(&scene.shadows[1])[0] - middle(&scene.glyphs[1])[0];
        let (down, up) = (set("whole", "z", 0.0), set("whole", "z", 1.0));
        assert!(near(far(&up) - far(&down), SHADOW_LIFT * CAPITAL));
        assert!(near(up.shadows[0].view[0], 0.25));
        assert!(set("whole", "z", 2.1).shadows.is_empty());
        assert!(up.shadows[0].view[1] > down.shadows[0].view[1] + 10.0);
        // It is as blurred as its letter besides, and has the same line.
        let blurred = set("whole", "blur", 0.1).shadows[0].view[1];
        assert!(near(blurred - down.shadows[0].view[1], to_field(0.1)));
        let line = set("whole", "outline", 0.5).shadows[0].outline;
        assert_eq!(line, [0.0, 0.0, 0.0, 0.5]);
        // Behind the wall it is not a negative one.
        let behind = set("whole", "z", -2.0);
        assert_eq!(behind.shadows[0].view[0], 0.5);
        assert!(set("whole", "shadow", 0.0).shadows.is_empty());
        assert_eq!(set("whole", "shadow", 9.0).shadows[0].view[0], 1.0);
    }

    #[test]
    fn the_paint_of_a_letter_comes_from_its_lanes() {
        let letter = |property, to| set("letters", property, to).glyphs[2];
        assert_eq!(letter("accent", 0.25).fill, [0.75, 1.0, 0.75, 1.0]);
        assert_eq!(letter("accent", 7.0).fill, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(letter("fill", 0.5).fill[3], 0.5);
        assert_eq!(letter("outline", 0.5).outline, [0.0, 0.0, 1.0, 0.5]);
        assert_eq!(letter("outline", 3.0).outline[3], 1.0);
        assert_eq!(letter("glow", 2.0).glow, [1.0, 0.0, 0.0, 2.0]);
        assert!(near(letter("split", 0.1).torn[0], 0.1 * CAPITAL));
        assert!(near(letter("glitch", 0.2).torn[1], 0.2 * CAPITAL));
        assert_eq!(letter("strips", 0.4).torn[3], 0.4);
        assert_eq!(letter("strips", 0.4).above[1], 1.0);
        assert_eq!(letter("reveal", 0.4).above[1], 1.0);
        assert!(near(letter("blur", 0.1).view[1], to_field(0.1)));
        // A narrow blur is one soft edge, a wide one is made of many samples.
        assert_eq!(letter("blur", 0.05).view[3], 1.0);
        assert_eq!(letter("blur", 0.2).view[3], TAPS);
    }

    #[test]
    fn what_changes_the_look_makes_room_for_itself() {
        let letter = set("whole", "x", 0.0).glyphs[0];
        let plain = letter.area;
        // The ink, the line on its edge, one pixel of the field and some of the picture.
        let ink = letter.cell[2] - MARGIN + letter.view[2] + 1.0;
        let wide = 2.0 * (ink * CAPITAL / to_field(1.0) + PIXEL);
        assert!(near(plain[2] - plain[0], wide), "{plain:?}, {wide}");
        let room = |property, to| {
            let area = set("whole", property, to).glyphs[0].area;
            [0, 1, 2, 3].map(|side: usize| (area[side] - plain[side]).abs())
        };
        let same = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| near(*a, b));
        let (split, tear) = (room("split", 0.1), room("glitch", 0.3));
        assert!(same(split, [23.0, 0.0, 23.0, 0.0]), "{split:?}");
        assert!(same(tear, [69.0, 0.0, 69.0, 0.0]), "{tear:?}");
        assert!(same(room("split", -0.1), split));
        let blur = room("blur", 0.1);
        assert!(same(blur, [34.5; 4]), "{blur:?}");
        // The light reaches further than the letter, by the reach of its field.
        let letter = set("whole", "glow", 1.0).glyphs[0];
        for (area, lit) in letter.area.iter().zip(letter.lit) {
            assert!((40.0..60.0).contains(&(area - lit).abs()), "{area} {lit}");
        }
    }

    #[test]
    fn what_moves_is_blurred_along_its_way() {
        let moving = content(
            "text = \"HI\"\n[[main.whole]]\nset = \"x\"\n\
             keys = [{ second = 1, to = 0 }, { second = 2, to = 6 }]",
        );
        // Six capitals a second are 23 units in one picture, and one sample for every three.
        let glyph = at(&moving, 1.5).glyphs[0];
        assert_ne!(glyph.now, glyph.before);
        assert_eq!(glyph.view[3], 8.0);
        let still = at(&moving, 0.9).glyphs[0];
        assert_eq!((still.now, still.view[3]), (still.before, 1.0));
        // The place it comes from belongs to what it can touch, and the soft ends of the trail.
        assert!(near(
            glyph.area[2] - glyph.area[0] - (still.area[2] - still.area[0]),
            23.0 * (1.0 + 2.0 / TAPS)
        ));
        // The first picture of a phrase has no time before it.
        let first = at(&moving, 0.0).glyphs[0];
        assert_eq!(first.now, first.before);
        // However fast it is, the work is limited.
        let fast = content(
            "text = \"HI\"\n[[main.whole]]\nset = \"x\"\n\
             keys = [{ second = 1, to = -3 }, { second = 1.05, to = 3 }]",
        );
        assert_eq!(at(&fast, 1.025).glyphs[0].view[3], TAPS);
    }

    /// How large a letter is and where its middle is, on the canvas, from the way back to its
    /// field.
    fn seen(back: [[f32; 4]; 3]) -> (f32, f32) {
        (back[2][2] / back[0][0], -back[2][0] / back[0][0])
    }

    #[test]
    fn a_letter_that_changes_too_much_at_once_leaves_only_the_trail_of_its_middle() {
        // The shutter was opened before the jump.
        let jump = |property: &str, from: f32, to: f32| {
            let keys = format!("[{{ second = 1, to = {from} }}, {{ second = 1, to = {to} }}]");
            let lane = format!("[[main.whole]]\nset = \"{property}\"\nkeys = {keys}");
            let glyph = at(&content(&format!("text = \"HI\"\n{lane}")), 1.005).glyphs[0];
            (seen(glyph.now), seen(glyph.before))
        };
        // Less than twice the area: the letter as it was.
        let (now, before) = jump("scale", 1.0, 1.3);
        assert!((now.0 / before.0 - 1.3).abs() < 1e-3, "{now:?} {before:?}");
        assert!((now.1 / before.1 - 1.3).abs() < 1e-3, "{now:?} {before:?}");
        // More, in both directions: as large as now, on the way of its middle.
        for to in [1.5, 0.6] {
            let (now, before) = jump("scale", 1.0, to);
            assert!((now.0 / before.0 - 1.0).abs() < 1e-3, "{now:?} {before:?}");
            assert!(now.1 < -10.0, "beside the middle: {now:?}");
            assert!((now.1 / before.1 - to).abs() < 1e-3, "{now:?} {before:?}");
        }
        // What was too near to be seen has no size to come from either.
        let away = |distance: f32| (1.0 - distance) * crate::space::CAMERA / CAPITAL;
        let (now, before) = jump("z", away(0.075), away(0.1));
        assert!((now.0 / before.0 - 1.0).abs() < 1e-3, "{now:?} {before:?}");
        let (now, before) = jump("z", away(0.1), away(0.12));
        assert!(
            (now.0 / before.0 - 0.1 / 0.12).abs() < 1e-3,
            "{now:?} {before:?}"
        );
    }

    #[test]
    fn spacing_opens_the_text_from_its_middle() {
        let xs = |level, to| {
            let scene = set(level, "spacing", to);
            scene
                .glyphs
                .iter()
                .map(|l| middle(l)[0])
                .collect::<Vec<_>>()
        };
        let plain = xs("whole", 0.0);
        let moved = |level| -> Vec<f32> {
            let wide = xs(level, 0.1);
            let steps = wide.iter().zip(&plain).map(|(a, b)| (a - b) / 23.0);
            steps.map(|step| (step * 100.0).round() / 100.0).collect()
        };
        // H I _ S A
        assert_eq!(moved("whole"), [-2.0, -1.0, 1.0, 2.0]);
        assert_eq!(moved("words"), [-0.5, 0.5, -0.5, 0.5]);
    }

    #[test]
    fn a_cover_goes_over_the_part_it_was_set_for() {
        // The right end of what is seen, on the canvas; without a cover it is far away.
        let ends = |level, to| {
            let scene = set(level, "reveal", to);
            let laid = |l: &Glyph| {
                let unit = CAPITAL / (Fonts::built_in().fallback().capital() * crate::field::EM);
                middle(l)[0] + l.window[2] * unit
            };
            scene.glyphs.iter().map(laid).collect::<Vec<_>>()
        };
        let whole = ends("whole", 0.5);
        assert!(whole.iter().all(|end| near(*end, whole[0])), "{whole:?}");
        assert!(
            whole[0].abs() < 15.0,
            "the middle of the text: {}",
            whole[0]
        );
        let words = ends("words", 0.5);
        assert!(near(words[0], words[1]) && near(words[2], words[3]));
        assert!(words[0] < -50.0 && words[2] > 50.0, "{words:?}");
        let letters = ends("letters", 0.5);
        assert!(letters.windows(2).all(|pair| pair[0] < pair[1] - 20.0));
        // Almost closed it hides the last bit, also its soft end. Closed there is nothing left to
        // draw, and open it covers nothing.
        for letter in &set("letters", "reveal", 1e-4).glyphs {
            let ink = letter.cell[2] - MARGIN;
            assert!(letter.window[2] <= -ink - COVER_EDGE + 0.1);
        }
        // From there to almost open it goes over the room of the letter and its own soft ends.
        let end = |to| set("letters", "reveal", to).glyphs[0].window[2];
        let room = Fonts::built_in().fallback().shape("H").1 * crate::field::EM;
        let way = end(1.0 - 1e-6) - end(1e-6);
        assert!((way - room - 2.0 * COVER_EDGE).abs() < 0.1, "{way}, {room}");
        assert_eq!(set("letters", "reveal", 0.0), Scene::default());
        assert_eq!(set("letters", "reveal", 1.0).glyphs[0].window[2], OPEN);
    }

    #[test]
    fn the_nearest_letter_is_drawn_last() {
        let scene = at(
            &content(
                "text = \"HISA\"\n[[main.letters]]\nset = \"z\"\nonly = 2\n\
                 keys = [{ second = 0, to = 1 }]\n[[main.letters]]\nset = \"z\"\nonly = 3\n\
                 keys = [{ second = 0, to = -1 }]",
            ),
            1.0,
        );
        let order: Vec<f32> = scene.glyphs.iter().map(|l| middle(l)[0]).collect();
        // S is behind the wall, H and A are on it, I is in front of it.
        assert!(order[1] < order[3] && order[3] < order[0] && order[0] < order[2]);
    }

    #[test]
    fn what_is_out_of_the_picture_is_not_drawn() {
        assert_eq!(set("whole", "x", 12.0), Scene::default());
        assert_eq!(set("whole", "z", 9.0), Scene::default());
        let edge = set("whole", "turn", 90.0);
        assert!(edge.glyphs.iter().all(|letter| letter.view[0] < 0.01));
        // The shadow of a letter above the picture can still be in it.
        assert_eq!(set("whole", "turn", 180.0).glyphs.len(), 4);
    }

    #[test]
    fn sparks_are_on_the_edge_of_their_letter_and_live_a_short_time() {
        let sparkling = content(
            "text = \"HI\"\n[[main.letters]]\nset = \"sparkles\"\nonly = 1\n\
             keys = [{ second = 0, to = 1 }]",
        );
        assert_eq!(at(&sparkling, 3.21), at(&sparkling, 3.21));
        let mut most = 0;
        let mut places = std::collections::HashSet::new();
        for step in 0..300 {
            let scene = at(&sparkling, f64::from(step) / 60.0);
            most = most.max(scene.sparks.len());
            let [left, bottom, right, top] = scene.glyphs[0].area;
            for spark in &scene.sparks {
                let [x, y] = spark.centre;
                assert!((left..right).contains(&x) && (bottom..top).contains(&y));
                assert!((0.0..=1.0).contains(&spark.strength));
                assert!((18.0..102.0).contains(&spark.size), "{}", spark.size);
                assert_eq!(spark.colour[..3], [1.0, 0.7, 0.7]);
                places.insert(spark.centre.map(f32::to_bits));
            }
        }
        assert_eq!(most, SPARKS);
        assert!((20..=100).contains(&places.len()), "{}", places.len());
        // They fade with their letter.
        let weak = Playing {
            strength: 0.5,
            ..Playing::new(0, 3.21)
        };
        let weak = sparkling.scene(&[Some(weak), None], &Sound::SILENCE).sparks;
        let full = at(&sparkling, 3.21).sparks;
        assert!(!full.is_empty() && weak.len() == full.len());
        for (weak, full) in weak.iter().zip(&full) {
            assert!((weak.strength - full.strength * 0.5).abs() < 1e-6);
        }
        // Fewer when there is less of them.
        let count = |amount: f32| -> usize {
            (0..100)
                .map(|step| sparks(0, &[[0.0; 2]], f64::from(step) * 0.7, |_| amount).count())
                .sum()
        };
        assert_eq!((count(0.0), count(1.0)), (0, 500));
        assert!((100..200).contains(&count(0.3)), "{}", count(0.3));
        assert_eq!(
            sparks(0, &[], 1.0, |_| 1.0).count(),
            0,
            "a letter without an edge"
        );
    }

    #[test]
    fn a_spark_of_a_hit_outlives_it() {
        let sparkling = content(
            "text = \"HI\"\n[[main.letters]]\nset = \"sparkles\"\non = \"kick\"\n\
             keys = [{ second = 0, to = 1 }, { second = 0.2, to = 1 }, { second = 0.2, to = 0 }]",
        );
        // The hit comes two seconds after the phrase.
        let sparks = |since: f64| {
            let mut sound = Sound::SILENCE;
            sound.kick.0[0] = (since >= 0.0).then_some(Hit {
                seconds: since,
                strength: 1.0,
            });
            let stage = [Some(Playing::new(0, 2.0 + since)), None];
            sparkling.scene(&stage, &sound).sparks
        };
        assert!(sparks(-0.01).is_empty());
        let lit = sparks(0.2 - 1e-6);
        assert!(lit.len() >= 2, "{}", lit.len());
        // They go softly, each at its own end, and no new one comes.
        let mut last = lit;
        for step in 1..100 {
            let now = sparks(0.2 + f64::from(step) / 100.0);
            for spark in &now {
                let before = last.iter().find(|s| s.centre == spark.centre);
                assert!(before.is_some(), "a new one after the hit");
            }
            for spark in &last {
                let gone = now.iter().all(|s| s.centre != spark.centre);
                assert!(!gone || spark.strength < 0.02, "{}", spark.strength);
            }
            last = now;
        }
        assert!(last.is_empty());
    }

    #[test]
    fn what_the_sound_moves_is_blurred_too() {
        let moving = content(
            "text = \"HI\"\n[[main.whole]]\nset = \"x\"\non = \"kick\"\n\
             keys = [{ second = 0, to = 1 }, { second = 1, to = 0 }]\n\
             [[main.whole]]\nset = \"y\"\nsound = \"low\"\nquiet = 0\nloud = 1",
        );
        let stage = [Some(Playing::new(0, 1.0)), None];
        let kicked = |seconds: f64, low| {
            let strength = 1.0;
            let mut sound = Sound {
                low,
                ..Sound::SILENCE
            };
            sound.kick.0[0] = Some(Hit { seconds, strength });
            sound
        };
        let way = |scene: Scene| {
            let glyph = scene.glyphs[0];
            let unit = CAPITAL / (Fonts::built_in().fallback().capital() * crate::field::EM);
            // The way back from the middle of the canvas, to a letter that lies on the wall.
            let [now, before] = [glyph.now, glyph.before].map(|back| back[2]);
            [0, 1].map(|axis: usize| ((before[axis] - now[axis]) * unit).round())
        };
        // At the hit the text jumps by a capital, later it goes back by a sixtieth a picture.
        assert_eq!(way(moving.scene(&stage, &kicked(0.01, 0.5))), [228.0, 0.0]);
        assert_eq!(way(moving.scene(&stage, &kicked(0.5, 0.5))), [-4.0, 0.0]);
        // How loud it was before only the caller can know.
        let (now, before) = (kicked(0.5, 0.5), kicked(0.5 - SHUTTER, 0.4));
        let known = moving.scene_after(&stage, &now, &before);
        assert_eq!(way(known), [-4.0, 23.0]);
    }

    #[test]
    fn a_spark_comes_and_goes_softly() {
        // One place on the edge, followed through its life.
        let strengths: Vec<f32> = (0..400)
            .map(|step| {
                let all = sparks(3, &[[0.0; 2]], f64::from(step) / 200.0, |_| 1.0);
                all.map(|spark| spark.strength).next().unwrap()
            })
            .collect();
        let jump = strengths.windows(2).map(|pair| (pair[0] - pair[1]).abs());
        assert!(jump.fold(0.0, f32::max) < 0.05);
        assert!(strengths.iter().any(|s| *s > 0.98) && strengths.iter().any(|s| *s < 0.02));
        let [all_of_them, half_of_them] = [1.0, 0.5].map(|amount: f32| {
            let lane = format!("set = \"sparkles\"\nkeys = [{{ second = 0, to = {amount} }}]");
            content(&format!("text = \"I\"\n[[main.letters]]\n{lane}"))
        });
        let shown = |of: &Content, step: i32| at(of, f64::from(step) / 20.0).sparks;
        let mut brightest = 0.0f32;
        for step in 0..40 {
            let full = shown(&all_of_them, step);
            // It turns a little, and stands straight when it is brightest.
            for spark in &full {
                let turn = spark.colour[3].abs();
                assert!(turn < 0.061 && (spark.strength < 0.98 || turn < 0.01));
                assert!(spark.strength > 0.02 || turn > 0.05, "{spark:?}");
            }
            // With half of the sparks those that are left are half as bright, too.
            for spark in shown(&half_of_them, step) {
                let same = full.iter().find(|s| s.size == spark.size).unwrap();
                let part = spark.strength / same.strength;
                assert!(part < 0.5 + 1e-3, "{part}");
                brightest = brightest.max(part);
            }
        }
        assert!((brightest - 0.5).abs() < 1e-3, "{brightest}");
    }
}
