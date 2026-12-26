//! The picture of the whole song: the service draws it in stretches from where the line is, with
//! what is changed on the page and not saved, and here they are shown by the line.

use super::view::Desk;
use super::view::course::Line;
use super::{PAUSE, TRY_AGAIN, TURN, address, ask, course, open, paint, picture, sleep};
use crate::prepare::stretch::{At, Piece, Wanted};
use crate::prepare::words::Trouble;
use crate::prepare::work::{Side, Work};
use leptos::prelude::*;
use leptos::task::spawn_local;
use std::time::Duration;
use web_sys::{AbortController, ImageBitmap};
use ws_api::prepare::{Draft, Stretch};

/// So often is looked whether the line needs more pictures.
const LOOK: Duration = Duration::from_millis(40);
/// Seconds that the first answer may take, and what is counted with at most: on a slow line the
/// next pictures would be put farther and farther ahead.
const FIRST: f64 = 0.6;
const LONGEST: f64 = 2.5;

/// What the pictures depend on beside the place.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    draft: Draft,
    /// The time that the song was played, when it was.
    zero: Option<u64>,
}

/// The pictures that are here, and the question that waits for more of them.
#[derive(Clone, Copy)]
struct Reel {
    pieces: StoredValue<Vec<(Piece, ImageBitmap)>, LocalStorage>,
    running: StoredValue<Option<(Wanted, AbortController)>, LocalStorage>,
}

impl Reel {
    fn new() -> Reel {
        Reel {
            pieces: StoredValue::new_local(Vec::new()),
            running: StoredValue::new_local(None),
        }
    }

    fn known(self) -> Vec<Piece> {
        self.pieces
            .with_value(|pieces| pieces.iter().map(|(piece, _)| *piece).collect())
    }

    /// The other ones go. They are large: the browser would keep them for a while.
    fn keep(self, needed: impl Fn(&Piece) -> bool) {
        self.pieces.update_value(|pieces| {
            pieces.retain(|(piece, picture)| {
                let is_needed = needed(piece);
                if !is_needed {
                    picture.close();
                }
                is_needed
            });
        });
    }

    /// Nobody waits any more for what `is_over`.
    fn stop(self, is_over: impl Fn(&Wanted) -> bool) {
        self.running.update_value(|running| {
            if let Some((_, control)) = running.take_if(|(wanted, _)| is_over(wanted)) {
                control.abort();
            }
        });
    }
}

/// Draws the song as long as somebody has its timeline open.
pub fn follow(desk: Desk, number: u16) {
    let (line, reel) = (desk.line, Reel::new());
    let asked = Memo::new(move |_| {
        if desk.side.get() != Side::Course || desk.busy.get() {
            return None;
        }
        let of = |work: &Work| {
            line.known.with(|known| {
                let known = known.as_ref()?;
                let has_course = !work.course(known).is_empty();
                (has_course && !work.song().by_slides).then(|| Asked {
                    draft: work.draft(),
                    zero: known.heard.as_ref().map(|heard| heard.zero),
                })
            })
        };
        desk.work.with(|work| of(work.as_ref()?))
    });
    let (bpm, end) = (desk.bpm(), desk.whole());
    let at = move || {
        untrack(|| {
            let (beat, playing) = (line.beat.get(), line.playing.get());
            At {
                beat: line.look.get().filter(|_| !playing).unwrap_or(beat),
                bpm: bpm.get(),
                end: end.get(),
                playing,
            }
        })
    };
    // Somebody may be still typing or dragging: when the last change came.
    let changed = StoredValue::new(f64::NEG_INFINITY);
    Effect::new(move |before: Option<bool>| {
        let is_drawn = asked.with(Option::is_some);
        reel.stop(|_| true);
        reel.keep(|_| false);
        line.drawn.set(is_drawn);
        line.late.set(is_drawn);
        if before == Some(true) {
            changed.set_value(clock());
        }
        is_drawn
    });
    // Pictures of the place before are of no use. While a finger moves the line, each one that
    // comes shows roughly where it is.
    Effect::new(move |_| {
        line.jumps.track();
        let playing = line.playing.get();
        if playing {
            line.look.set(None);
        }
        reel.stop(|wanted| playing || wanted.count > 1);
    });
    Effect::new(move |_| {
        line.beat.track();
        line.look.track();
        line.canvas.track();
        show(line, reel, at());
    });

    spawn_local(async move {
        let (mut takes, mut refused) = (FIRST, None);
        loop {
            let is_quiet = clock() - changed.get_value() >= PAUSE.as_secs_f64();
            let asked = asked.get_untracked().filter(|_| is_quiet);
            let asked = asked.filter(|asked| refused.as_ref() != Some(asked));
            let wanted = asked.and_then(|asked| {
                let wanted = at().wants(&reel.known(), takes)?;
                Some((asked, wanted, AbortController::new().ok()?))
            });
            let Some((asked, wanted, control)) = wanted else {
                sleep(LOOK).await;
                continue;
            };
            let signal = control.signal();
            reel.running.set_value(Some((wanted, control)));
            let begin = clock();
            let question = Stretch {
                draft: asked.draft.clone(),
                beat: wanted.beat,
                count: wanted.count,
                zero: asked.zero,
            };
            let address = address(number, "/stretch");
            let answer = ask("POST", &address, Some(&question), Some(&signal)).await;
            if signal.aborted() {
                continue;
            }
            let trouble = match answer {
                // Somebody looks at a film, and that one comes first.
                Ok(answer) if answer.status() == 204 => {
                    sleep(TURN).await;
                    continue;
                }
                Ok(answer) => match picture(&answer).await {
                    Ok((_, picture, _)) if signal.aborted() => {
                        picture.close();
                        continue;
                    }
                    Ok((sheet, picture, _)) => {
                        let beat = wanted.beat;
                        reel.keep(|piece| at().needs(piece));
                        reel.pieces
                            .update_value(|pieces| pieces.push((Piece { beat, sheet }, picture)));
                        show(line, reel, at());
                        if wanted.count > 1 {
                            takes = (clock() - begin).min(LONGEST);
                        }
                        if desk.trouble.get_untracked() == Some(Trouble::Off) {
                            desk.trouble.set(None);
                        }
                        continue;
                    }
                    Err(e) => Trouble::Refused(format!("obraz sa nedá ukázať ({e:?})")),
                },
                Err(trouble) => trouble,
            };
            match trouble {
                Trouble::Lost => sleep(TRY_AGAIN).await,
                Trouble::Off => {
                    desk.trouble.set(Some(Trouble::Off));
                    sleep(TRY_AGAIN).await;
                }
                // The band has played the song again since this page was opened.
                Trouble::Unheard(_) => {
                    refused = Some(asked);
                    course::find(desk, number);
                }
                Trouble::Stale if !desk.work.with_untracked(unsaved) => {
                    refused = Some(asked);
                    open(desk, number, false);
                }
                trouble => {
                    refused = Some(asked);
                    desk.trouble.set(Some(trouble));
                }
            }
        }
    });
}

fn unsaved(work: &Option<Work>) -> bool {
    work.as_ref().is_some_and(Work::unsaved)
}

/// Shows the picture of the line. Without one the last picture stays, and it is said.
fn show(line: Line, reel: Reel, at: At) {
    let Some(canvas) = line.canvas.get_untracked() else {
        return;
    };
    let is_late = reel.pieces.with_value(|pieces| {
        let mut found = pieces.iter().rev();
        let found = found.find_map(|(piece, all)| Some((piece, all, at.second(piece)?)));
        let shown = match (found, pieces.last()) {
            (Some(found), _) => Some(found),
            (None, Some((piece, picture))) if !at.playing => Some((piece, picture, 0.0)),
            _ => None,
        };
        if let Some((piece, picture, second)) = shown {
            paint(&canvas, &piece.sheet, second, picture);
        }
        found.is_none()
    });
    if line.drawn.get_untracked() && line.late.get_untracked() != is_late {
        line.late.set(is_late);
    }
}

/// Seconds since the page was opened.
fn clock() -> f64 {
    window().performance().map_or(0.0, |clock| clock.now()) / 1000.0
}
