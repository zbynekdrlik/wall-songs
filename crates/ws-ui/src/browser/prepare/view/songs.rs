//! The page `/prepare`.

use super::Head;
use crate::event::{colour, remarks, sentence};
use crate::prepare::songs::{Row, lists};
use crate::prepare::words::Trouble;
use crate::{Asked, TurnOn};
use leptos::prelude::*;
use ws_api::prepare::Songs;

/// What the page does for the list besides showing it.
#[derive(Clone, Copy)]
pub struct Begin {
    /// Makes the first version of this song.
    pub act: Callback<u16>,
    /// The song that is being begun.
    pub busy: RwSignal<Option<u16>>,
    /// Why the last one was not.
    pub trouble: RwSignal<Option<Trouble>>,
}

/// `known`: how ready the songs are.
fn list(name: &'static str, rows: Vec<Row>, known: bool, begin: Begin) -> impl IntoView {
    let rows = rows.into_iter().map(|row| {
        let class = if known { colour(&row.readiness) } else { "off" };
        let ready = known.then(|| view! { <p>{sentence(&row.readiness)}</p> });
        let inside = view! {
            <span class="number">{format!("{:03}", row.number)}</span>
            <div>
                <strong>{row.title}</strong>
                {ready}
            </div>
        };
        let number = row.number;
        let begins = (known && row.begins).then(|| {
            let is_busy = move || begin.busy.get().is_some();
            let name = move || match begin.busy.get() == Some(number) {
                true => "Pripravuje sa…",
                false => "Pripraviť zo slajdov",
            };
            view! {
                <button
                    class="begin"
                    data-testid="begin"
                    disabled=is_busy
                    on:click=move |_| begin.act.run(number)
                >
                    {name}
                </button>
            }
        });
        let song = match row.opens {
            true => {
                let to = format!("/prepare/{number}");
                view! { <a class=format!("song {class}") href=to>{inside}</a> }.into_any()
            }
            false => view! { <div class=format!("song {class}")>{inside}</div> }.into_any(),
        };
        view! { <li>{song} {begins}</li> }
    });
    view! { <ol class="songs" data-testid=name>{rows.collect_view()}</ol> }
}

/// `songs` is `None` until the service has answered. `on` turns wall-songs on and tells about it
/// in `asked`.
#[component]
pub fn SongsPage(
    #[prop(into)] songs: Signal<Option<Result<Songs, Trouble>>>,
    asked: RwSignal<Asked>,
    on: Callback<()>,
    begin: Begin,
) -> impl IntoView {
    let body = move || {
        songs.get().map(|songs| match songs {
            Err(trouble) => view! {
                <section class="state bad" role="alert" data-testid="trouble">
                    <p>{trouble.text()}</p>
                </section>
            }
            .into_any(),
            Ok(songs) if songs.off => {
                let [_, all] = lists(&songs);
                view! {
                    <section class="state off" data-testid="off">
                        <strong>"Vypnuté"</strong>
                        <p>
                            "Čo sa bude hrať a ako sú skladby pripravené, sa zistí po zapnutí. \
                             Zapne sa tým aj obraz pre stenu."
                        </p>
                        <TurnOn asked=asked on=on/>
                    </section>
                    <h2>"Skladby"</h2>
                    {list("others", all, false, begin)}
                }
                .into_any()
            }
            Ok(songs) => {
                let [event, others] = lists(&songs);
                let remarks = remarks(&songs.event).into_iter();
                let remarks = remarks.map(|text| view! { <p class="remark">{text}</p> });
                let more = (!others.is_empty()).then(|| {
                    view! { <h2>"Ostatné skladby"</h2> {list("others", others, true, begin)} }
                });
                view! {
                    <h2>"Najbližšia akcia"</h2>
                    {remarks.collect_view()}
                    {list("event", event, true, begin)}
                    {more}
                }
                .into_any()
            }
        })
    };
    view! {
        <Head title="Príprava skladieb"/>
        <main class="all-songs">
            <a class="way" href="/prepare/style">
                <strong>"Štýl akcie"</strong>
                <span>"Písmo a farby pre všetky skladby naraz"</span>
            </a>
            {move || {
                let why = begin.trouble.get()?.text();
                Some(view! { <p class="state bad" role="alert" data-testid="not-begun">{why}</p> })
            }}
            {body}
        </main>
    }
}
