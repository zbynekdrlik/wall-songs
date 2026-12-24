//! Which program the wall shows, on the first page and on `/live`.

use leptos::prelude::*;
use ws_api::{Show, Status, Wall};

/// What the operator has to know before a tap.
pub fn said(wall: &Wall) -> &'static str {
    match wall.shows {
        None if wall.resolume == Some(false) && wall.error.is_none() => {
            "Resolume neposiela obraz. Na stene ostáva to, čo tam bolo naposledy."
        }
        None if wall.direct => "Stena berie Resolume priamo. Prepnúť sa zatiaľ nedá.",
        None if wall.error.is_some() => "Prepnúť sa teraz nedá. Na stene ostáva to, čo tam je.",
        None => "Prepínač nebeží. Na stene ostáva to, čo tam bolo naposledy.",
        // The lights may take what is behind the texts from there on their own.
        Some(_) if wall.receivers[0] == 0 => {
            "Stena si tento obraz ešte neberie, takže sa na nej nič nezmení."
        }
        Some(Show::WallSongs) => "Na stene je wall-songs.",
        Some(Show::Resolume) if wall.resolume == Some(false) => {
            "Na stene má byť Resolume, ale neposiela obraz."
        }
        Some(Show::Resolume) if wall.waits => {
            "Na stene je Resolume. wall-songs sa ukáže, keď bude 10 sekúnd vysielať bez prerušenia."
        }
        Some(Show::Resolume) => "Na stene je Resolume. Čo robíš tu, tam teraz nevidno.",
    }
}

/// Whether there is something to see after a tap on this one, and how that looks.
fn sends(wall: &Wall, one: Show) -> Option<(&'static str, &'static str)> {
    let sends = match one {
        Show::Resolume => wall.resolume?,
        Show::WallSongs => wall.ours?,
    };
    Some(match sends {
        true => ("vysiela", "good"),
        false => ("nevysiela", "bad"),
    })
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
    let direct = Memo::new(move |_| wall.with(|wall| wall.as_ref().is_some_and(|w| w.direct)));
    let button = move |name: &'static str, one: Show| {
        let sends = Memo::new(move |_| wall.with(|wall| sends(wall.as_ref()?, one)));
        view! {
            <button
                // It would only count later, when nobody thinks of it any more. A tap that did
                // can be taken back.
                disabled=move || one == Show::WallSongs && direct.get()
                aria-pressed=move || if wish.get() == Some(one) { "true" } else { "false" }
                on:click=move |_| show.run(one)
            >
                {name}
                <small class=move || sends.get().map(|(_, class)| class)>
                    {move || sends.get().map(|(text, _)| text)}
                </small>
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
                Wall {
                    direct: true,
                    ..Wall::default()
                },
                "Stena berie Resolume priamo.",
            ),
            (
                Wall {
                    resolume: Some(false),
                    ..Wall::default()
                },
                "Resolume neposiela obraz.",
            ),
            (
                Wall {
                    direct: true,
                    resolume: Some(false),
                    ..Wall::default()
                },
                "Resolume neposiela obraz.",
            ),
            (
                Wall {
                    error: Some("no NDI".into()),
                    ..Wall::default()
                },
                "Prepnúť sa teraz nedá.",
            ),
            (
                Wall {
                    resolume: Some(false),
                    ..wall(resolume, [1, 1], true)
                },
                "Na stene má byť Resolume, ale neposiela",
            ),
            (
                Wall {
                    resolume: Some(false),
                    ..wall(ours, [1, 1], false)
                },
                "Na stene je wall-songs.",
            ),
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
                "Na stene je Resolume. Čo robíš tu",
            ),
        ] {
            assert!(said(&wall).starts_with(begin), "{wall:?}: {}", said(&wall));
        }
    }
    #[test]
    fn each_button_says_whether_there_is_a_picture_behind_it() {
        let wall = Wall {
            resolume: Some(true),
            ours: Some(false),
            ..Wall::default()
        };
        assert_eq!(sends(&wall, Show::Resolume), Some(("vysiela", "good")));
        assert_eq!(sends(&wall, Show::WallSongs), Some(("nevysiela", "bad")));
        assert_eq!(sends(&Wall::default(), Show::Resolume), None);
    }
}
