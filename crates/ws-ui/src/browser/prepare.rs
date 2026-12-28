//! The pages for preparation in the browser: what they ask the service, the film on the canvas,
//! and the warning before something that is not saved is lost.

mod course;
mod sound;
mod stretch;
pub mod style;
mod sung;
mod view;

use super::{TRY_AGAIN, sleep, turn_on, turned_on};
use crate::Asked;
use crate::prepare::film::Sheet;
use crate::prepare::ideas::{self, Offer};
use crate::prepare::words::Trouble;
use crate::prepare::work::{Side, Work};
use leptos::ev::beforeunload;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::wasm_bindgen::{JsCast, JsValue};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::time::Duration;
use view::songs::SongsPage;
use view::{Act, Desk, SongPage};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortController, AbortSignal, Blob, CanvasRenderingContext2d, Headers, HtmlCanvasElement,
    ImageBitmap, RequestInit, Response,
};
use ws_api::Scene;
use ws_api::prepare::ideas::{Ideas, SILENT};
use ws_api::prepare::takes::{LACK, Lack};
use ws_api::prepare::{Alone, Begin, ELSEWHERE, Looked, Loops, Question, Song, Spot, Track};

/// So long nobody types or drags before the film is drawn again.
const PAUSE: Duration = Duration::from_millis(300);
/// Somebody else has asked for a film at the same time: this long until the next question.
const TURN: Duration = Duration::from_secs(1);

/// So often is asked for the pictures of the loops that nobody has looked at yet.
const LOOK: Duration = Duration::from_secs(2);

const LOSE: &str = "Máš neuložené zmeny. Naozaj ich chceš zahodiť?";

/// The page `/prepare`. It keeps up with AbleSet, with the files, and with what is turned on.
pub fn songs() {
    let songs = RwSignal::new(None);
    let asking = async move {
        loop {
            let answer = match ask::<()>("GET", "/api/prepare/songs", None, None).await {
                Ok(answer) => read(answer).await,
                Err(e) => Err(e),
            };
            // The same list is not made again: somebody may be about to tap on it.
            let answer = Some(answer);
            if songs.with_untracked(|now| *now != answer) {
                songs.set(answer);
            }
            sleep(TRY_AGAIN).await;
        }
    };
    let asked = RwSignal::new(Asked::default());
    let (busy, trouble) = (RwSignal::new(None), RwSignal::new(None));
    let on = Callback::new(move |()| turn_on(asked));
    let begin = view::songs::Begin {
        act: Callback::new(move |number| spawn_local(begin(number, busy, trouble))),
        busy,
        trouble,
    };
    mount_to_body(move || {
        // Only a page that is there can wait for something.
        spawn_local(asking);
        view! { <SongsPage songs=songs asked=asked on=on begin=begin/> }
    });
}

/// Makes the first version of a song and opens it.
async fn begin(number: u16, busy: RwSignal<Option<u16>>, trouble: RwSignal<Option<Trouble>>) {
    busy.set(Some(number));
    trouble.set(None);
    let from = Some(&Begin::Slides);
    match ask("POST", &address(number, ""), from, None).await {
        // Somebody else was faster: the song is there.
        Ok(_) | Err(Trouble::Stale) => {
            let page = format!("/prepare/{number}");
            if let Err(e) = window().location().assign(&page) {
                trouble.set(Some(Trouble::Refused(format!("{e:?}"))));
            }
        }
        Err(Trouble::Lost) => {
            let why = "služba neodpovedá, skús to ešte raz".into();
            trouble.set(Some(Trouble::Refused(why)));
        }
        Err(why) => trouble.set(Some(why)),
    }
    busy.set(None);
}

/// The page `/prepare/<number>`.
pub fn song(number: u16) {
    let desk = Desk::new(!super::stands_still());
    let unsaved = move || {
        let work = desk.work;
        work.with_untracked(|work| work.as_ref().is_some_and(Work::unsaved))
    };
    let (sure, leave) = guard(unsaved);
    let act = Callback::new(move |act| match act {
        Act::Save => save(desk, number),
        Act::Again => {
            if sure() {
                open(desk, number, false);
            }
        }
        Act::Before => open(desk, number, true),
        Act::Restore(spot) => {
            desk.motion.set(None);
            desk.trouble.set(None);
            desk.edit(|work| match spot {
                Spot::Phrase(track, phrase) => work.restore(track, phrase),
                Spot::Backgrounds => work.restore_backgrounds(),
                Spot::Look => work.restore_look(),
                Spot::Course => work.restore_course(),
                Spot::Parts => work.restore_parts(),
            });
            desk.settle();
        }
        Act::Wish => wish(desk, number),
        // The film that waits for it comes by itself.
        Act::TurnOn => spawn_local(async move {
            if let Some(why) = turned_on().await {
                desk.trouble.set(Some(Trouble::Refused(why)));
            }
        }),
    });
    mount_to_body(move || {
        open(desk, number, false);
        play(desk);
        let film = StoredValue::new_local(None::<ImageBitmap>);
        follow(desk, number, film);
        sound::play(desk, number);
        course::follow(desk, number);
        course::play(desk);
        stretch::follow(desk, number);
        gallery(desk);
        scenes(desk);
        Effect::new(move |_| draw(desk, film));
        view! { <SongPage number=number desk=desk act=act leave=leave/> }
    });
}

/// Asks before something that is not saved is lost: the first one for the page itself, the second
/// one for a link that leads away from it.
fn guard(
    unsaved: impl Fn() -> bool + Copy + Send + Sync + 'static,
) -> (impl Fn() -> bool + Copy + Send + Sync, Callback<(), bool>) {
    let leaving = StoredValue::new(false);
    let sure = move || !unsaved() || window().confirm_with_message(LOSE).unwrap_or(false);
    let leave = Callback::new(move |()| {
        let sure = sure();
        // The browser would ask the same again.
        leaving.set_value(sure && unsaved());
        sure
    });
    window_event_listener(beforeunload, move |event| {
        // A yes counts once: the browser can show this page again as it was.
        let sure = leaving.try_update_value(std::mem::take).unwrap_or(false);
        if unsaved() && !sure {
            event.prevent_default();
            // Older browsers want this.
            event.set_return_value("?");
        }
    });
    (sure, leave)
}

/// Asks for the loops once somebody sees the backgrounds, and again until each of them has a
/// picture.
fn gallery(desk: Desk) {
    let asking = StoredValue::new(false);
    Effect::new(move |_| {
        // While it is off, and before the folders were looked through, there are none.
        let done = |loops: &Option<Loops>| {
            let all = |loops: &Loops| loops.unseen == 0 && !loops.files.is_empty();
            loops.as_ref().is_some_and(all)
        };
        let shows = |side: &Side| matches!(side, Side::Backgrounds | Side::Course);
        let is_there = move || desk.side.with_untracked(shows);
        if !desk.side.with(shows) || asking.get_value() || desk.loops.with_untracked(done) {
            return;
        }
        asking.set_value(true);
        spawn_local(async move {
            while is_there() {
                let answer = match ask::<()>("GET", "/api/prepare/loops", None, None).await {
                    Ok(answer) => read::<Loops>(answer).await,
                    Err(e) => Err(e),
                };
                if let Ok(loops) = answer
                    && desk
                        .loops
                        .with_untracked(|now| now.as_ref() != Some(&loops))
                {
                    desk.loops.set(Some(loops));
                }
                if desk.loops.with_untracked(done) {
                    break;
                }
                sleep(LOOK).await;
            }
            asking.set_value(false);
        });
    });
}

/// Asks for the colour scenes of the lights whenever somebody comes to the backgrounds: the people
/// at the lights may have made a new one.
fn scenes(desk: Desk) {
    let shows = Memo::new(move |_| desk.side.get() == Side::Backgrounds);
    Effect::new(move |_| {
        if !shows.get() {
            return;
        }
        spawn_local(async move {
            let answer = match ask::<()>("GET", "/api/lights/scenes", None, None).await {
                Ok(answer) => read::<Vec<Scene>>(answer).await,
                Err(e) => Err(e),
            };
            if let Ok(scenes) = answer {
                desk.scenes.set(scenes);
            }
        });
    });
}

fn address(number: u16, what: &str) -> String {
    format!("/api/prepare/songs/{number}{what}")
}

/// Reads the song; with `before` the version before the one that is saved.
fn open(desk: Desk, number: u16, before: bool) {
    desk.busy.set(true);
    spawn_local(async move {
        let what = if before { "?before=true" } else { "" };
        let address = address(number, what);
        let song = loop {
            let answer = match ask::<()>("GET", &address, None, None).await {
                Ok(answer) => read::<Song>(answer).await,
                Err(e) => Err(e),
            };
            match answer {
                Ok(song) => break Some(song),
                Err(Trouble::Lost) => {
                    desk.trouble.set(Some(Trouble::Lost));
                    sleep(TRY_AGAIN).await;
                }
                Err(trouble) => {
                    desk.trouble.set(Some(trouble));
                    break None;
                }
            }
        };
        if let Some(song) = song {
            show(
                desk,
                number,
                if before {
                    Work::before(song)
                } else {
                    Work::new(song)
                },
            );
        }
        desk.busy.set(false);
    });
}

fn show(desk: Desk, number: u16, work: Work) {
    let phrases = work.phrases().len();
    let place = desk.place.get_untracked();
    if place >= phrases {
        desk.place.set(0);
    }
    // With other words a phrase is not the one of the recording any more.
    sound::find(desk.sound, number, work.is_before());
    desk.motion.set(None);
    desk.line.step.set(None);
    desk.trouble.set(None);
    desk.drafts.forget();
    desk.work.set(Some(work));
    desk.settle();
}

/// What the film on the page is about.
#[derive(Debug, Clone, PartialEq)]
enum Subject {
    Phrase(Box<Question>),
    /// A background by its number, as it is on the page.
    Behind(u16, Alone),
}

impl Subject {
    /// The same for the same phrase and for the same background, whatever is changed in them.
    fn about(&self) -> (Option<(Track, u16)>, u16) {
        match self {
            Subject::Phrase(question) => (Some((question.track, question.number)), 0),
            Subject::Behind(number, _) => (None, *number),
        }
    }
}

fn save(desk: Desk, number: u16) {
    let Some(draft) = desk
        .work
        .with_untracked(|work| Some(work.as_ref()?.draft()))
    else {
        return;
    };
    desk.busy.set(true);
    spawn_local(async move {
        let answer = match ask("PUT", &address(number, ""), Some(&draft), None).await {
            Ok(answer) => read::<Song>(answer).await,
            Err(e) => Err(e),
        };
        match answer {
            Ok(song) => show(desk, number, Work::new(song)),
            // Nothing is saved, and nothing is lost: the changes are still on the page.
            Err(Trouble::Lost) => {
                let why = "služba neodpovedá, skús to ešte raz".into();
                desk.trouble.set(Some(Trouble::Refused(why)));
            }
            Err(trouble) => desk.trouble.set(Some(trouble)),
        }
        desk.busy.set(false);
    });
}

/// Asks an AI for drafts. The page can be used meanwhile.
fn wish(desk: Desk, number: u16) {
    let drafts = desk.drafts;
    let words = drafts.words.get_untracked();
    let (seen, wide) = untrack(|| (desk.seen(), drafts.is_wide(desk.side.get())));
    let wish = desk
        .work
        .with_untracked(|work| ideas::wish(work.as_ref()?, seen, wide, &words));
    let Some(wish) = wish.filter(|_| !drafts.asking.get_untracked()) else {
        return;
    };
    // The drafts before stay until there are others: the AI may be silent.
    drafts.silent.set(None);
    drafts.asking.set(true);
    spawn_local(async move {
        let answer = match ask("POST", &address(number, "/ideas"), Some(&wish), None).await {
            Ok(answer) => read::<Ideas>(answer).await,
            Err(e) => Err(e),
        };
        let offer = answer.and_then(|ideas| {
            let old = drafts.offer.get_untracked();
            let offer = desk.work.with_untracked(|work| {
                let work = work.as_ref()?;
                Some(Offer::new(work, &wish, ideas)?.after(old, work))
            });
            offer.ok_or(Trouble::Stale)
        });
        match offer {
            Ok(offer) => drafts.offer.set(Some(offer)),
            Err(why) => drafts.silent.set(Some(why)),
        }
        drafts.asking.set(false);
    });
}

/// Looks at the chosen phrase again and draws its film after every change of it. While the song is
/// being saved or opened, and when somebody else has changed it, nothing is asked: the service
/// would refuse the version that is not the newest any more. What it has refused is not asked again.
fn follow(desk: Desk, number: u16, film: StoredValue<Option<ImageBitmap>, LocalStorage>) {
    let question = Memo::new(move |_| {
        let (place, number) = (desk.place.get(), desk.number.get());
        desk.work.with(|work| {
            let work = work.as_ref()?;
            Some(match desk.side.get() {
                Side::Texts | Side::Look => {
                    let mut question = work.question(place, desk.behind.get())?;
                    question.take = desk.sound.take(&question);
                    question.whole = desk.full.get();
                    Subject::Phrase(question.into())
                }
                Side::Backgrounds => {
                    let whole = desk.full.get();
                    let alone = work.alone(number)?;
                    Subject::Behind(number, Alone { whole, ..alone })
                }
                Side::Course => return None,
            })
        })
    });
    let is_found = Memo::new(move |_| desk.sound.takes.with(Option::is_some));
    // Counts the questions, so that an answer to an old one is not taken for the newest.
    let newest = StoredValue::new(0_u32);
    let running = StoredValue::new_local(None::<AbortController>);
    let refused = StoredValue::new(None::<Subject>);
    Effect::new(move |before: Option<Option<Subject>>| {
        let (before, question) = (before.flatten(), question.get());
        let turn = newest.with_value(|turn| turn + 1);
        newest.set_value(turn);
        running.update_value(|running| {
            if let Some(running) = running.take() {
                running.abort();
            }
        });
        if desk.busy.get() {
            return before;
        }
        let known = before.as_ref().map(Subject::about);
        if known != question.as_ref().map(Subject::about) {
            // Another one: the film of the one before says nothing about it.
            desk.sheet.set(None);
            desk.time.set(0.0);
            desk.notes.set(Vec::new());
            desk.sound.forget();
        }
        // Only then it is known where the phrase was played, and the film is drawn once.
        let is_phrase = matches!(question, Some(Subject::Phrase(_)));
        if is_phrase && !is_found.get() {
            desk.waiting.set(true);
            return before;
        }
        let stale = |trouble: &Option<Trouble>| trouble == &Some(Trouble::Stale);
        let known_to_fail =
            question.is_some() && refused.with_value(|refused| refused == &question);
        if desk.trouble.with_untracked(stale) || known_to_fail {
            desk.waiting.set(false);
            return question;
        }
        desk.waiting.set(question.is_some());
        // What was wrong before this change need not be wrong any more.
        if before != question {
            desk.trouble.set(None);
        }
        let Some(asked) = question.clone() else {
            return question;
        };
        let Ok(control) = AbortController::new() else {
            return question;
        };
        let signal = control.signal();
        running.set_value(Some(control));
        let is_newest = move || newest.get_value() == turn;
        let pause = if known.is_some() {
            PAUSE
        } else {
            Duration::ZERO
        };
        set_timeout(
            move || {
                if !is_newest() {
                    return;
                }
                if let Subject::Phrase(question) = &asked {
                    let (question, signal) = (question.clone(), signal.clone());
                    spawn_local(async move {
                        let taken = look(desk, number, &question, &signal, is_newest).await;
                        refused.set_value((!taken).then_some(Subject::Phrase(question)));
                    });
                }
                spawn_local(async move {
                    if let Some((sheet, picture, lack)) =
                        filmed(desk, number, &asked, &signal, is_newest).await
                    {
                        film.update_value(|film| {
                            // It is large: the browser would keep it for a while.
                            if let Some(old) = film.replace(picture) {
                                old.close();
                            }
                        });
                        let about = match &asked {
                            Subject::Phrase(question) => Some(&**question),
                            Subject::Behind(..) => None,
                        };
                        let is_other = sound::shown(desk.sound, number, about, sheet.count, lack);
                        desk.sheet.set(Some(sheet));
                        desk.time.update(|time| {
                            *time = if is_other { 0.0 } else { sheet.again(*time) };
                        });
                    }
                    if is_newest() {
                        desk.waiting.set(false);
                    }
                });
            },
            pause,
        );
        question
    });
}

/// `false` when the version it was asked about is not the newest any more.
async fn look(
    desk: Desk,
    number: u16,
    question: &Question,
    signal: &AbortSignal,
    is_newest: impl Fn() -> bool,
) -> bool {
    let address = address(number, "/look");
    loop {
        let answer = match ask("POST", &address, Some(question), Some(signal)).await {
            Ok(answer) => read::<Looked>(answer).await,
            Err(e) => Err(e),
        };
        if !is_newest() {
            return true;
        }
        match answer {
            Ok(looked) => {
                if desk.trouble.get_untracked() == Some(Trouble::Lost) {
                    desk.trouble.set(None);
                }
                desk.notes.set(looked.notes);
                desk.work.update(|work| {
                    if let Some(work) = work {
                        work.looked(question, looked.shape);
                    }
                });
                return true;
            }
            Err(Trouble::Lost) => {
                // That something was not saved is more than that.
                desk.trouble.update(|trouble| {
                    if !matches!(trouble, Some(Trouble::Refused(_))) {
                        *trouble = Some(Trouble::Lost);
                    }
                });
                sleep(TRY_AGAIN).await;
            }
            Err(Trouble::Stale) => {
                let work = desk.work;
                match work.with_untracked(|work| work.as_ref().is_some_and(Work::unsaved)) {
                    true => desk.trouble.set(Some(Trouble::Stale)),
                    // Nothing is lost here: the song as it is now.
                    false => open(desk, number, false),
                }
                return false;
            }
            Err(trouble) => {
                desk.trouble.set(Some(trouble));
                return true;
            }
        }
    }
}

/// The film of a phrase or of a background, and why it does not have the sound of its place. What
/// is wrong with a phrase is told by [`look`].
async fn filmed(
    desk: Desk,
    number: u16,
    asked: &Subject,
    signal: &AbortSignal,
    is_newest: impl Fn() -> bool,
) -> Option<(Sheet, ImageBitmap, Option<Lack>)> {
    // The first question ends the film of somebody else. To do that again and again would leave
    // both without one.
    let mut address = match asked {
        Subject::Phrase(_) => address(number, "/film"),
        Subject::Behind(..) => "/api/prepare/film".into(),
    };
    let wait = format!("{address}?wait=true");
    loop {
        let answer = match asked {
            Subject::Phrase(question) => ask("POST", &address, Some(question), Some(signal)).await,
            Subject::Behind(_, alone) => ask("POST", &address, Some(alone), Some(signal)).await,
        };
        if !is_newest() {
            return None;
        }
        let pause = match answer {
            // Somebody else has asked for a newer one: this one waits its turn.
            Ok(answer) if answer.status() == 204 => {
                address.clone_from(&wait);
                TURN
            }
            Ok(answer) => {
                let is_over = match desk.trouble.get_untracked() {
                    Some(Trouble::Off) => true,
                    Some(Trouble::Lost) => matches!(asked, Subject::Behind(..)),
                    _ => false,
                };
                if is_over {
                    desk.trouble.set(None);
                }
                let film = picture(&answer).await;
                return match film {
                    Ok(film) if is_newest() => Some(film),
                    Ok((_, old, _)) => {
                        old.close();
                        None
                    }
                    Err(e) => {
                        if is_newest() {
                            let why = format!("obraz sa nedá ukázať ({e:?})");
                            desk.trouble.set(Some(Trouble::Refused(why)));
                        }
                        None
                    }
                };
            }
            Err(Trouble::Lost) => {
                if matches!(asked, Subject::Behind(..)) {
                    desk.trouble.set(Some(Trouble::Lost));
                }
                TRY_AGAIN
            }
            // The film comes as soon as somebody has turned it on.
            Err(Trouble::Off) => {
                desk.trouble.set(Some(Trouble::Off));
                TRY_AGAIN
            }
            Err(Trouble::Stale) => return None,
            Err(trouble) => {
                desk.trouble.set(Some(trouble));
                return None;
            }
        };
        sleep(pause).await;
        if !is_newest() {
            return None;
        }
    }
}

async fn picture(answer: &Response) -> Result<(Sheet, ImageBitmap, Option<Lack>), JsValue> {
    let headers = answer.headers();
    let fact = |name: &str| headers.get(name).ok().flatten()?.parse().ok();
    let sheet = Sheet::new(fact).ok_or("no facts about the film")?;
    let lack = told(answer, LACK);
    let blob: Blob = JsFuture::from(answer.blob()?).await?.dyn_into()?;
    let bitmap = window().create_image_bitmap_with_blob(&blob)?;
    let bitmap = JsFuture::from(bitmap).await?.dyn_into()?;
    Ok((sheet, bitmap, lack))
}

/// Shows the picture of the moment.
fn draw(desk: Desk, film: StoredValue<Option<ImageBitmap>, LocalStorage>) {
    let time = desk.time.get();
    let (Some(canvas), sheet) = (desk.canvas.get(), desk.sheet.get()) else {
        return;
    };
    let Some(sheet) = sheet else {
        let [width, height] = [canvas.width(), canvas.height()].map(f64::from);
        if let Some(context) = brush(&canvas) {
            context.clear_rect(0.0, 0.0, width, height);
        }
        return;
    };
    film.with_value(|film| {
        if let Some(film) = film {
            paint(&canvas, &sheet, time, film);
        }
    });
}

fn brush(canvas: &HtmlCanvasElement) -> Option<CanvasRenderingContext2d> {
    let context = canvas.get_context("2d").ok().flatten()?;
    context.dyn_into().ok()
}

/// Shows the picture of a second of a film.
fn paint(canvas: &HtmlCanvasElement, sheet: &Sheet, second: f64, film: &ImageBitmap) {
    let Some(context) = brush(canvas) else { return };
    if (canvas.width(), canvas.height()) != (sheet.width, sheet.height) {
        canvas.set_width(sheet.width);
        canvas.set_height(sheet.height);
    }
    let (left, top) = sheet.picture(second);
    let [left, top, width, height] = [left, top, sheet.width, sheet.height].map(f64::from);
    let drawn = context.draw_image_with_image_bitmap_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        film, left, top, width, height, 0.0, 0.0, width, height,
    );
    if let Err(e) = drawn {
        leptos::logging::error!("the picture cannot be shown: {e:?}");
    }
}

/// Moves the time as long as the film plays, and the line through the song.
fn play(desk: Desk) {
    let (whole, bpm) = (desk.whole(), desk.bpm());
    let course = move |passed| {
        course::step(
            desk.line,
            passed,
            bpm.get_untracked(),
            whole.get_untracked(),
        );
    };
    step(desk, course, f64::MAX);

    fn step(desk: Desk, course: impl Fn(f64) + Copy + 'static, before: f64) {
        request_animation_frame(move || {
            let now = window().performance().map_or(before, |clock| clock.now());
            // The browser stops this while nobody sees the page.
            let passed = (now - before).clamp(0.0, 100.0) / 1000.0;
            let sheet = desk.sheet.get_untracked();
            if let (Some(sheet), true) = (sheet, desk.playing.get_untracked()) {
                // Who hears it notices when the picture is late, so the sound is the clock.
                let by_sound = sound::time(desk.sound);
                desk.time
                    .update(|time| *time = sheet.again(by_sound.unwrap_or(*time + passed)));
            }
            course(passed);
            step(desk, course, now);
        });
    }
}

async fn ask<T: Serialize>(
    method: &str,
    address: &str,
    body: Option<&T>,
    signal: Option<&AbortSignal>,
) -> Result<Response, Trouble> {
    let refused = |e: JsValue| Trouble::Refused(format!("{e:?}"));
    let init = RequestInit::new();
    init.set_method(method);
    init.set_signal(signal);
    if let Some(body) = body {
        let body = serde_json::to_string(body).map_err(|e| Trouble::Refused(e.to_string()))?;
        init.set_body(&body.into());
        let headers = Headers::new().map_err(refused)?;
        headers
            .set("content-type", "application/json")
            .map_err(refused)?;
        init.set_headers(&headers);
    }
    let answer = window().fetch_with_str_and_init(address, &init);
    let answer = JsFuture::from(answer).await.map_err(|_| Trouble::Lost)?;
    let answer: Response = answer.dyn_into().map_err(refused)?;
    match answer.status() {
        200..300 => Ok(answer),
        404 => Err(Trouble::Missing),
        409 => Err(Trouble::Stale),
        503 => Err(Trouble::Off),
        _ => {
            if let Some(spot) = told(&answer, ELSEWHERE) {
                Err(Trouble::Elsewhere(spot))
            } else if let Some(lack) = told(&answer, LACK) {
                Err(Trouble::Unheard(lack))
            } else if let Some(silent) = told(&answer, SILENT) {
                Err(Trouble::Silent(silent))
            } else {
                Err(Trouble::Refused(text(&answer).await?))
            }
        }
    }
}

/// What the service says in a header.
fn told<T: DeserializeOwned>(answer: &Response, name: &str) -> Option<T> {
    let value = answer.headers().get(name).ok().flatten()?;
    serde_json::from_str(&value).ok()
}

async fn text(answer: &Response) -> Result<String, Trouble> {
    let text = answer.text().map_err(|_| Trouble::Lost)?;
    let text = JsFuture::from(text).await.map_err(|_| Trouble::Lost)?;
    Ok(text.as_string().unwrap_or_default())
}

async fn read<T: DeserializeOwned>(answer: Response) -> Result<T, Trouble> {
    serde_json::from_str(&text(&answer).await?).map_err(|e| Trouble::Refused(e.to_string()))
}
