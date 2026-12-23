//! The page `/prepare`: which song to work on. Those of the nearest event come first.

use super::view::Head;
use super::words::Trouble;
use crate::event::{colour, remarks, sentence};
use leptos::prelude::*;
use std::collections::BTreeSet;
use ws_api::Readiness;
use ws_api::prepare::Songs;

/// One song in a list.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    number: u16,
    title: String,
    readiness: Readiness,
    /// Its file can be read, so it can be opened.
    opens: bool,
}

/// The songs of the event in its order, and the others.
fn lists(songs: &Songs) -> [Vec<Row>; 2] {
    let file = |number: u16| songs.files.iter().find(|file| file.number == number);
    let opens = |number, readiness: &Readiness| {
        let whole = file(number).is_some_and(|file| file.title.is_some());
        whole && !matches!(readiness, Readiness::Broken { .. })
    };
    let event = songs.event.songs.iter().map(|song| Row {
        number: song.number,
        title: song.title.clone(),
        readiness: song.readiness.clone(),
        opens: opens(song.number, &song.readiness),
    });
    let event: Vec<Row> = event.collect();
    let in_event: BTreeSet<u16> = event.iter().map(|row| row.number).collect();
    let others = songs.files.iter();
    let others = others.filter(|file| !in_event.contains(&file.number));
    let others = others.map(|file| Row {
        number: file.number,
        title: file.title.clone().unwrap_or_default(),
        readiness: file.readiness.clone(),
        opens: opens(file.number, &file.readiness),
    });
    let others = others.collect();
    [event, others]
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::File;
    use ws_api::{Event, EventSong};

    #[test]
    fn the_event_comes_first_and_only_whole_files_can_be_opened() {
        let ready = Readiness::Ready { compared: true };
        let broken = Readiness::Broken { why: "x".into() };
        let song = |number, readiness: &Readiness| EventSong {
            number,
            title: "Z AbleSetu".into(),
            bpm: None,
            readiness: readiness.clone(),
        };
        let file = |number, title: Option<&str>, readiness: &Readiness| File {
            number,
            title: title.map(String::from),
            readiness: readiness.clone(),
        };
        let songs = Songs {
            event: Event {
                songs: vec![
                    song(900, &ready),
                    song(54, &Readiness::Slides),
                    song(12, &broken),
                ],
                ..Event::default()
            },
            files: vec![
                file(7, Some("Zo súboru"), &broken),
                file(8, None, &Readiness::Unknown),
                file(9, Some("Zo súboru"), &ready),
                file(12, Some("Zo súboru"), &broken),
                file(900, Some("Zo súboru"), &ready),
            ],
        };
        let row = |number, title: &str, readiness: &Readiness, opens| Row {
            number,
            title: title.into(),
            readiness: readiness.clone(),
            opens,
        };
        let event = vec![
            row(900, "Z AbleSetu", &ready, true),
            row(54, "Z AbleSetu", &Readiness::Slides, false),
            row(12, "Z AbleSetu", &broken, false),
        ];
        let others = vec![
            row(7, "Zo súboru", &broken, false),
            row(8, "", &Readiness::Unknown, false),
            row(9, "Zo súboru", &ready, true),
        ];
        assert_eq!(lists(&songs), [event, others]);
    }
}
