//! Which program the wall shows, on the first page and on `/live`.

use leptos::prelude::*;
use ws_api::{Show, Start, Status, Wall};

/// What the operator has to know before a tap.
pub fn said(wall: &Wall) -> &'static str {
    match wall.shows {
        None if wall.start == Start::Never && wall.direct => {
            "Pod názvom steny vysiela iný program na tomto počítači, preto na nej wall-songs nie \
             je. Ukáže sa, keď ten program svoj výstup vypne alebo premenuje."
        }
        None if wall.start == Start::Never => {
            "Na stene ostáva to, čo tam bolo naposledy. Resolume pre piesne na tomto počítači nie je."
        }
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
        // Where there is no Resolume, the switch is only on its way.
        Some(Show::Resolume) if wall.start == Start::Never => beside_ours(wall),
        Some(Show::WallSongs) => beside_ours(wall),
        Some(Show::Resolume) if wall.resolume == Some(false) => {
            "Na stene má byť Resolume, ale neposiela obraz."
        }
        Some(Show::Resolume) if wall.waits => {
            "Na stene je Resolume. wall-songs sa ukáže, keď bude 10 sekúnd vysielať bez prerušenia."
        }
        Some(Show::Resolume) => "Na stene je Resolume. Čo robíš tu, tam teraz nevidno.",
    }
}

/// The wall has wall-songs: what Resolume does meanwhile, and what a tap on it would.
fn beside_ours(wall: &Wall) -> &'static str {
    match (wall.resolume, wall.wish, wall.start) {
        (_, _, Start::Never) => {
            "Na stene je wall-songs. Resolume pre piesne na tomto počítači nie je."
        }
        (None, ..) => "Na stene je wall-songs.",
        (Some(true), ..) => {
            "Na stene je wall-songs. Resolume beží popri ňom a berie výkon počítača, zavri ho, \
             keď ho netreba."
        }
        (_, _, Start::Now) => {
            "Resolume sa spúšťa, trvá to asi pol minúty a dovtedy je na stene wall-songs. Obraz \
             ukáže až od začiatku ďalšej piesne."
        }
        (_, Show::Resolume, Start::ByTap) => {
            "Na stene je wall-songs, lebo Resolume je vypnutý. Ďalším ťuknutím sa spustí."
        }
        (_, Show::Resolume, Start::ByHand) => {
            "Na stene je wall-songs, lebo Resolume je vypnutý. Zapni ho na počítači."
        }
        (_, Show::WallSongs, Start::ByTap) => {
            "Na stene je wall-songs. Resolume je vypnutý, ťuknutím sa spustí."
        }
        (_, Show::WallSongs, Start::ByHand) => {
            "Na stene je wall-songs. Resolume je vypnutý, zapína sa na počítači."
        }
    }
}

/// What somebody has to do at Presenter, because nobody can do it from here.
fn textless(wall: &Wall) -> Option<&'static str> {
    wall.textless.as_ref().map(|_| {
        "Resolume beží, ale Presenter doň neposiela texty. Zapni ho v Presenteri: Nastavenia → \
         Resolume."
    })
}

/// Whether there is something to see after a tap on this one, and how that looks.
fn sends(wall: &Wall, one: Show) -> Option<(&'static str, &'static str)> {
    // Nobody misses it while the wall has wall-songs.
    if one == Show::Resolume && wall.resolume == Some(false) && wall.shows == Some(Show::WallSongs)
    {
        let starts = wall.start == Start::Now;
        return Some((if starts { "spúšťa sa" } else { "vypnutý" }, ""));
    }
    let sends = match one {
        Show::Resolume => wall.resolume?,
        Show::WallSongs => wall.ours?,
    };
    Some(match sends {
        true => ("vysiela", "good"),
        false => ("nevysiela", "bad"),
    })
}

/// Whether the wall can have another program than wall-songs.
fn has_choice(wall: &Wall) -> bool {
    wall.start != Start::Never
}

/// Two buttons, and what is on the wall now. Nothing when the service has no sources for it, and
/// no buttons when there is nothing to choose from.
#[component]
pub fn OnTheWall(
    #[prop(into)] status: Signal<Option<Status>>,
    show: Callback<Show>,
) -> impl IntoView {
    // The state comes every second. Buttons that are made again under a finger would lose the tap.
    let wall = Memo::new(move |_| status.with(|status| status.as_ref()?.wall.clone()));
    let there = Memo::new(move |_| wall.with(Option::is_some));
    let choice = Memo::new(move |_| wall.with(|wall| wall.as_ref().is_some_and(has_choice)));
    let wish = Memo::new(move |_| wall.with(|wall| wall.as_ref().map(|wall| wall.wish)));
    let said = move || wall.with(|wall| wall.as_ref().map(said));
    let textless = move || {
        let text = wall.with(|wall| textless(wall.as_ref()?));
        text.map(|text| view! { <p class="remark">{text}</p> })
    };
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
                    {choice
                        .get()
                        .then(|| {
                            view! {
                                <div class="choice" role="group" aria-label="Čo je na stene">
                                    {button("Resolume", Show::Resolume)}
                                    {button("wall-songs", Show::WallSongs)}
                                </div>
                            }
                        })}
                    <p class="remark" aria-live="polite">{said}</p>
                    {textless}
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
                    ..wall(ours, [1, 1], true)
                },
                "Na stene je wall-songs, lebo Resolume je vypnutý.",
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
    fn nobody_is_told_of_a_choice_that_there_is_not() {
        for shows in [None, Some(Show::Resolume), Some(Show::WallSongs)] {
            for resolume in [None, Some(false), Some(true)] {
                let wall = Wall {
                    shows,
                    resolume,
                    receivers: [1, 1],
                    start: Start::Never,
                    ..Wall::default()
                };
                let begin = match shows {
                    None => "Na stene ostáva to, čo tam bolo naposledy.",
                    Some(_) => "Na stene je wall-songs.",
                };
                let text = said(&wall);
                let end = " Resolume pre piesne na tomto počítači nie je.";
                assert_eq!(text.strip_suffix(end), Some(begin), "{wall:?}");
                assert!(!has_choice(&wall));
            }
        }
        assert!(has_choice(&Wall::default()));
    }

    #[test]
    fn another_program_under_the_names_of_the_wall_is_told() {
        let wall = Wall {
            direct: true,
            resolume: Some(true),
            start: Start::Never,
            ..Wall::default()
        };
        let begin = "Pod názvom steny vysiela iný program na tomto počítači";
        assert!(said(&wall).starts_with(begin), "{}", said(&wall));
    }

    #[test]
    fn whoever_goes_to_resolume_knows_when_it_has_no_words() {
        assert_eq!(textless(&Wall::default()), None);
        let wall = Wall {
            textless: Some("x".into()),
            ..Wall::default()
        };
        let text = textless(&wall).unwrap();
        assert!(text.ends_with("Nastavenia → Resolume."), "{text}");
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
        let bad = Some(("nevysiela", "bad"));
        for (shows, start, theirs) in [
            (None, Start::ByTap, bad),
            (Some(Show::Resolume), Start::ByTap, bad),
            (Some(Show::WallSongs), Start::ByHand, Some(("vypnutý", ""))),
            (Some(Show::WallSongs), Start::ByTap, Some(("vypnutý", ""))),
            (Some(Show::WallSongs), Start::Now, Some(("spúšťa sa", ""))),
        ] {
            let off = Wall {
                shows,
                start,
                resolume: Some(false),
                ours: Some(false),
                ..Wall::default()
            };
            assert_eq!(sends(&off, Show::Resolume), theirs, "{off:?}");
            assert_eq!(sends(&off, Show::WallSongs), bad);
        }
    }

    #[test]
    fn beside_wall_songs_it_says_what_resolume_does_and_what_a_tap_would() {
        let said = |resolume, wish, start| {
            said(&Wall {
                shows: Some(Show::WallSongs),
                receivers: [1, 1],
                resolume,
                wish,
                start,
                ..Wall::default()
            })
        };
        for wish in [Show::Resolume, Show::WallSongs] {
            for start in [Start::ByHand, Start::ByTap, Start::Now] {
                assert_eq!(said(None, wish, start), "Na stene je wall-songs.");
                let runs = said(Some(true), wish, start);
                assert!(
                    runs.contains("berie výkon počítača, zavri ho, keď"),
                    "{runs}"
                );
            }
            let starts = said(Some(false), wish, Start::Now);
            assert!(starts.starts_with("Resolume sa spúšťa"), "{starts}");
            assert!(
                starts.ends_with("až od začiatku ďalšej piesne."),
                "{starts}"
            );
        }
        for (wish, start, end) in [
            (Show::Resolume, Start::ByTap, "Ďalším ťuknutím sa spustí."),
            (Show::Resolume, Start::ByHand, "Zapni ho na počítači."),
            (
                Show::WallSongs,
                Start::ByTap,
                "vypnutý, ťuknutím sa spustí.",
            ),
            (
                Show::WallSongs,
                Start::ByHand,
                "vypnutý, zapína sa na počítači.",
            ),
        ] {
            let off = said(Some(false), wish, start);
            assert!(off.starts_with("Na stene je wall-songs"), "{off}");
            assert!(off.ends_with(end), "{off}");
        }
    }
}
