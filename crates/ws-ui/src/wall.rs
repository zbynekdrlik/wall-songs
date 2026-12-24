//! Which program the wall shows, on the page `/live`.

use leptos::prelude::*;
use ws_api::{Show, Status, Wall};

/// What the operator has to know before a tap.
pub fn said(wall: &Wall) -> &'static str {
    match wall.shows {
        None => "Prepínač nebeží. Na stene ostáva to, čo tam bolo naposledy.",
        // The lights may take what is behind the texts from there on their own.
        Some(_) if wall.receivers[0] == 0 => {
            "Stena si tento obraz ešte neberie, takže sa na nej nič nezmení."
        }
        Some(Show::WallSongs) => "Na stene je wall-songs.",
        Some(Show::Resolume) if wall.waits => {
            "Na stene je Resolume. wall-songs sa ukáže, keď bude 10 sekúnd vysielať bez prerušenia."
        }
        Some(Show::Resolume) => "Na stene je Resolume. Čo ťukneš nižšie, tam teraz nevidno.",
    }
}

/// Two buttons, and what is on the wall now. Nothing when the service has no sources for it.
#[component]
pub fn OnTheWall(
    #[prop(into)] status: Signal<Option<Status>>,
    show: Callback<Show>,
) -> impl IntoView {
    // The state comes every second. Buttons that are made again under a finger would lose the tap.
    let wall = Memo::new(move |_| status.with(|status| status.as_ref()?.wall.clone()));
    let there = Memo::new(move |_| wall.with(Option::is_some));
    let wish = Memo::new(move |_| wall.with(|wall| wall.as_ref().map(|wall| wall.wish)));
    let said = move || wall.with(|wall| wall.as_ref().map(said));
    let button = move |name: &'static str, one: Show| {
        view! {
            <button
                aria-pressed=move || if wish.get() == Some(one) { "true" } else { "false" }
                on:click=move |_| show.run(one)
            >
                {name}
            </button>
        }
    };
    move || {
        there.get().then(|| {
            view! {
                <section class="on-the-wall" data-testid="wall">
                    <h2>"Na stene"</h2>
                    <div class="choice" role="group" aria-label="Čo je na stene">
                        {button("Resolume", Show::Resolume)}
                        {button("wall-songs", Show::WallSongs)}
                    </div>
                    <p class="remark" aria-live="polite">{said}</p>
                </section>
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_that_the_wall_would_not_show_is_told_before() {
        let wall = |shows, receivers, waits| Wall {
            shows,
            receivers,
            waits,
            ..Wall::default()
        };
        let (resolume, ours) = (Some(Show::Resolume), Some(Show::WallSongs));
        for (wall, begin) in [
            (wall(None, [0, 0], false), "Prepínač nebeží."),
            (
                wall(resolume, [0, 0], true),
                "Stena si tento obraz ešte neberie",
            ),
            (
                wall(ours, [0, 0], false),
                "Stena si tento obraz ešte neberie",
            ),
            (wall(ours, [1, 0], false), "Na stene je wall-songs."),
            (
                wall(ours, [0, 1], false),
                "Stena si tento obraz ešte neberie",
            ),
            (
                wall(resolume, [1, 0], true),
                "Na stene je Resolume. wall-songs sa ukáže",
            ),
            (
                wall(resolume, [1, 1], false),
                "Na stene je Resolume. Čo ťukneš",
            ),
        ] {
            assert!(said(&wall).starts_with(begin), "{wall:?}: {}", said(&wall));
        }
    }
}
