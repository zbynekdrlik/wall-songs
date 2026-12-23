//! The page `/prepare`.

use super::Head;
use crate::event::{colour, remarks, sentence};
use crate::prepare::songs::{Row, lists};
use crate::prepare::words::Trouble;
use leptos::prelude::*;
use ws_api::prepare::Songs;

fn list(name: &'static str, rows: Vec<Row>) -> impl IntoView {
    let rows = rows.into_iter().map(|row| {
        let class = colour(&row.readiness);
        let inside = view! {
            <span class="number">{format!("{:03}", row.number)}</span>
            <div>
                <strong>{row.title}</strong>
                <p>{sentence(&row.readiness)}</p>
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

/// `songs` is `None` until the service has answered.
#[component]
pub fn SongsPage(#[prop(into)] songs: Signal<Option<Result<Songs, Trouble>>>) -> impl IntoView {
    let body = move || {
        songs.get().map(|songs| match songs {
            Err(trouble) => view! {
                <section class="state bad" role="alert" data-testid="trouble">
                    <p>{trouble.text()}</p>
                </section>
            }
            .into_any(),
            Ok(songs) => {
                let [event, others] = lists(&songs);
                let remarks = remarks(&songs.event).into_iter();
                let remarks = remarks.map(|text| view! { <p class="remark">{text}</p> });
                let more = (!others.is_empty()).then(|| {
                    view! { <h2>"Ostatné skladby"</h2> {list("others", others)} }
                });
                view! {
                    <h2>"Najbližšia akcia"</h2>
                    {remarks.collect_view()}
                    {list("event", event)}
                    {more}
                }
                .into_any()
            }
        })
    };
    view! {
        <Head title="Príprava skladieb"/>
        <main class="all-songs">{body}</main>
    }
}
