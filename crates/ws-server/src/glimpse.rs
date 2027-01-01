//! What goes to the wall, small and some ten times a second, for a page that somebody looks at.
//!
//! The threads that send the pictures must not wait. They only copy the part that the wall shows,
//! and only while somebody looks; the rest is done for who asks.

use crate::bench::jpeg;
use crate::board::Board;
use axum::body::Bytes;
use ndi_stream::Frame;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tracing::error;
use ws_engine::Still;
use ws_model::Wall;

/// The least time between two copies: of sixty pictures in a second every fifth one.
const EVERY: Duration = Duration::from_millis(80);
/// Somebody who has not asked for so long does not look any more.
const LOOKS: Duration = Duration::from_secs(3);
/// A copy older than this is not what the wall shows now.
const OLD: Duration = Duration::from_millis(500);
/// Width and height of what is sent, at most.
const MOST: [u32; 2] = [960, 360];

/// The newest copy of one stream.
#[derive(Default)]
pub struct Copies(Mutex<Look>);

#[derive(Default)]
struct Look {
    /// When somebody asked last, and what that wall shows.
    asked: Option<(Instant, Wall)>,
    last: Option<(Instant, Arc<Still>)>,
}

impl Copies {
    /// Sees every picture that goes out.
    pub fn pass(&self, now: Instant, frame: &Frame<'_>) {
        // Who asks holds it for a moment only, and the next picture is as good.
        let Ok(mut look) = self.0.try_lock() else {
            return;
        };
        let Some((asked, wall)) = look.asked else {
            return;
        };
        if now.saturating_duration_since(asked) > LOOKS {
            *look = Look::default();
            return;
        }
        let last = look.last.as_ref().map(|(at, _)| *at);
        if last.is_none_or(|at| now.saturating_duration_since(at) >= EVERY) {
            look.last = Some((now, Arc::new(copy(frame, wall))));
        }
    }

    /// The newest one, if there is any yet. From now on there are more.
    fn ask(&self, now: Instant, wall: Wall) -> Option<Arc<Still>> {
        let mut look = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        look.asked = Some((now, wall));
        let (at, still) = look.last.as_ref()?;
        (now.saturating_duration_since(*at) <= OLD).then(|| still.clone())
    }
}

/// The part that the wall shows.
fn copy(frame: &Frame<'_>, wall: Wall) -> Still {
    let ([left, top], [width, height]) = wall.part_of([frame.width, frame.height]);
    let [left, wide] = [left, width].map(|points| points as usize * 4);
    let rows = frame.rgba.chunks(frame.stride);
    let rows = rows.skip(top as usize).take(height as usize);
    let mut rgba = Vec::with_capacity(wide * height as usize);
    rows.for_each(|row| rgba.extend_from_slice(&row[left..left + wide]));
    Still {
        width,
        height,
        rgba,
    }
}

/// The texts, and what is behind them.
type Layers = (Arc<Still>, Option<Arc<Still>>);

/// The picture that was made last. All who look get the same one.
#[derive(Default)]
pub struct Glimpse(Mutex<Option<(Layers, Bytes)>>);

impl Glimpse {
    /// Both on each other, as a JPEG. It takes some milliseconds.
    fn make(&self, layers: Layers) -> Result<Bytes, String> {
        let mut made = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((of, jpeg)) = &*made
            && is_same(of, &layers)
        {
            return Ok(jpeg.clone());
        }
        let (texts, behind) = &layers;
        // They can have two sizes for a moment, after a change of the configuration.
        let behind = behind.as_ref().filter(|behind| size(behind) == size(texts));
        let texts = Still::clone(texts);
        let picture = match behind {
            Some(behind) => texts.over(behind),
            None => texts.on_black(),
        };
        let jpeg = Bytes::from(jpeg(&picture.smaller(small(size(&picture))))?);
        *made = Some((layers, jpeg.clone()));
        Ok(jpeg)
    }
}

fn is_same((texts, behind): &Layers, other: &Layers) -> bool {
    let is_behind = match (behind, &other.1) {
        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
        (one, other) => one.is_none() && other.is_none(),
    };
    is_behind && Arc::ptr_eq(texts, &other.0)
}

fn size(still: &Still) -> [u32; 2] {
    [still.width, still.height]
}

/// How large a picture of this size is sent.
fn small(size: [u32; 2]) -> [u32; 2] {
    let scale = |side: usize| f64::from(MOST[side]) / f64::from(size[side]);
    let scale = scale(0).min(scale(1)).min(1.0);
    size.map(|side| ((f64::from(side) * scale).round() as u32).max(1))
}

/// What goes to the wall now. `None` while nothing does, and at first, when nobody looked before.
pub async fn now(board: Arc<Board>) -> Option<Bytes> {
    let now = Instant::now();
    let wall = board.watch().borrow().wall;
    let behind = board.behind.copies.ask(now, wall);
    let texts = board.texts.copies.ask(now, wall)?;
    let made = tokio::task::spawn_blocking(move || board.glimpse.make((texts, behind)));
    match made.await {
        Ok(Ok(jpeg)) => Some(jpeg),
        Ok(Err(e)) => {
            error!(error = e, "the picture of the wall cannot be made");
            None
        }
        Err(e) => {
            error!(error = %e, "the picture of the wall was not made");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: Wall = Wall {
        width: 2560,
        height: 380,
    };

    /// A picture of eight by eight points with padding, whose rows get brighter downwards.
    fn seen(copies: &Copies, now: Instant, light: u8) {
        let row = |row: u8| {
            let point = [light + row, 0, 0, 255];
            point.repeat(8).into_iter().chain([9; 4])
        };
        let rgba: Vec<u8> = (0..8).flat_map(row).collect();
        let frame = Frame {
            width: 8,
            height: 8,
            stride: 36,
            rgba: &rgba,
            solid: true,
        };
        copies.pass(now, &frame);
    }

    /// The light of the first point.
    fn light(still: Option<Arc<Still>>) -> Option<u8> {
        still.map(|still| still.rgba[0])
    }

    #[test]
    fn only_the_part_of_the_wall_is_copied() {
        let copies = Copies::default();
        let now = Instant::now();
        assert_eq!(copies.ask(now, LOW), None, "nobody looked before");
        seen(&copies, now, 10);
        let still = copies.ask(now, LOW).unwrap();
        assert_eq!((still.width, still.height), (8, 2));
        let row = |light| [light, 0, 0, 255].repeat(8);
        assert_eq!(still.rgba, [row(13), row(14)].concat());
        let high = Wall {
            width: 1080,
            height: 1920,
        };
        let ([left, _], [width, _]) = high.part_of([8, 8]);
        assert_eq!((left, width), (3, 2));
        copies.ask(now, high);
        seen(&copies, now + EVERY, 10);
        let still = copies.ask(now + EVERY, high).unwrap();
        assert_eq!((still.width, still.height), (2, 8));
        assert_eq!(still.rgba[..8], [10, 0, 0, 255].repeat(2));
    }

    #[test]
    fn a_picture_is_copied_now_and_then_and_only_while_somebody_looks() {
        let copies = Copies::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        seen(&copies, at(0), 10);
        assert_eq!(light(copies.ask(at(0), LOW)), None, "nobody looked");
        seen(&copies, at(1), 20);
        seen(&copies, at(80), 30);
        assert_eq!(light(copies.ask(at(80), LOW)), Some(23), "too soon");
        seen(&copies, at(81), 40);
        assert_eq!(light(copies.ask(at(581), LOW)), Some(43));
        assert_eq!(light(copies.ask(at(582), LOW)), None, "no picture came");
        // Three seconds after the last question.
        seen(&copies, at(3_582), 50);
        assert!(copies.0.lock().unwrap().last.is_some());
        seen(&copies, at(3_583), 60);
        let look = copies.0.lock().unwrap();
        assert!(
            look.last.is_none() && look.asked.is_none(),
            "all is forgotten"
        );
    }

    #[test]
    fn a_picture_goes_by_while_somebody_asks() {
        let copies = Copies::default();
        let now = Instant::now();
        copies.ask(now, LOW);
        let look = copies.0.lock().unwrap();
        seen(&copies, now, 10);
        assert!(look.last.is_none());
    }

    #[test]
    fn the_texts_lie_over_what_is_behind_them() {
        let still = |size: [u32; 2], point: [u8; 4]| {
            let [width, height] = size;
            Arc::new(Still {
                width,
                height,
                rgba: point.repeat((width * height) as usize),
            })
        };
        let glimpse = Glimpse::default();
        let middle = |layers: Layers| {
            let jpeg = glimpse.make(layers).unwrap();
            let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(&jpeg[..]));
            let points = decoder.decode().unwrap();
            let (width, height) = decoder.dimensions().unwrap();
            let at = (height / 2 * width + width / 2) * 3;
            (
                [width, height],
                [0, 1, 2].map(|channel| points[at + channel]),
            )
        };
        let near = |one: [u8; 3], other: [u8; 3]| {
            let mut both = one.iter().zip(other);
            assert!(both.all(|(a, b)| a.abs_diff(b) <= 3), "{one:?} {other:?}");
        };
        let half = still([64, 32], [200, 0, 0, 128]);
        let blue = still([64, 32], [0, 0, 200, 255]);
        let (size, colour) = middle((half.clone(), Some(blue.clone())));
        assert_eq!(size, [64, 32], "never larger than it was");
        near(colour, [100, 0, 100]);
        near(middle((half.clone(), None)).1, [100, 0, 0]);
        // One of another size does not fit.
        let other = still([32, 32], [0, 0, 200, 255]);
        near(middle((half.clone(), Some(other))).1, [100, 0, 0]);

        // The same two are not made again.
        let layers = || (half.clone(), Some(blue.clone()));
        let [one, again] = [(); 2].map(|()| glimpse.make(layers()).unwrap());
        assert_eq!(one.as_ptr(), again.as_ptr());
        let changed = glimpse.make((half.clone(), None)).unwrap();
        assert_ne!(one, changed);
        let changed = glimpse.make((blue.clone(), None)).unwrap();
        near(middle((blue, None)).1, [0, 0, 200]);
        assert_ne!(one, changed);
    }

    #[test]
    fn what_is_sent_has_its_limits() {
        assert_eq!(small([1920, 285]), [960, 143]);
        assert_eq!(small([1920, 1080]), [640, 360]);
        assert_eq!(small([540, 1080]), [180, 360]);
        assert_eq!(small([640, 95]), [640, 95]);
        assert_eq!(small([5000, 1]), [960, 1]);
    }
}
