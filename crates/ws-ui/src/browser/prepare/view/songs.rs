//! The page `/prepare`.

use super::Head;
use crate::event::{colour, remarks, sentence};
use crate::prepare::songs::{Row, lists};
use crate::prepare::words::Trouble;
use crate::{Asked, TurnOn};
use leptos::prelude::*;
use ws_api::prepare::Songs;

/// `known`: how ready the songs are.
fn list(name: &'static str, rows: Vec<Row>, known: bool) -> impl IntoView {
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
        match row.opens {
            true => {
                let to = format!("/prepare/{}", row.number);
                view! { <li><a class=format!("song {class}") href=to>{inside}</a></li> }.into_any()
            }
            false => {
                view! { <li><div class=format!("song {class}")>{inside}</div></li> }.into_any()
            }
        }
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
                    {list("others", all, false)}
                }
                .into_any()
            }
            Ok(songs) => {
                let [event, others] = lists(&songs);
                let remarks = remarks(&songs.event).into_iter();
                let remarks = remarks.map(|text| view! { <p class="remark">{text}</p> });
                let more = (!others.is_empty()).then(|| {
                    view! { <h2>"Ostatné skladby"</h2> {list("others", others, true)} }
                });
                view! {
                    <h2>"Najbližšia akcia"</h2>
                    {remarks.collect_view()}
                    {list("event", event, true)}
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
            {body}
        </main>
    }
}
