//! Whether the songs change the colours and the tempo of the lights, on the first page and on `/live`.

use leptos::prelude::*;
use ws_api::{Lights, Status};

/// What the lights do now, and why a tap on the page may change nothing.
pub fn said(lights: &Lights) -> String {
    if lights.error.is_some() {
        return "Svetlá neodpovedajú, ostáva na nich to, čo tam je.".into();
    }
    if lights.closed {
        return "Program svetiel nebeží, farby sa teraz nemenia.".into();
    }
    if lights.allowed.is_none() {
        return "Zisťuje sa, čo svieti.".into();
    }
    let on = match (&lights.scene, lights.ours) {
        (None, _) => "Nesvieti žiadna farebná scéna.".into(),
        (Some(scene), true) => format!("Svieti {scene}, spustila ju skladba."),
        (Some(scene), false) => format!("Svieti {scene}, skladba ju nespustila."),
    };
    let tempo = match &lights.tempo {
        None => String::new(),
        Some(tempo) if tempo.ours => format!(" Tempo {:.0} majú zo skladby.", tempo.bpm),
        Some(tempo) => format!(" Tempo {:.0} im dal osvetľovač.", tempo.bpm),
    };
    let keeps = lights.on && lights.allowed == Some(false);
    let why = if keeps {
        " Osvetľovač má skladby na svojom pulte vypnuté."
    } else {
        ""
    };
    on + &tempo + why
}

/// One button and what is on now. Nothing when the service has no lights.
#[component]
pub fn TheLights(
    #[prop(into)] status: Signal<Option<Status>>,
    /// Lets the songs change them, or not.
    follow: Callback<bool>,
) -> impl IntoView {
    // The state comes every second. A button that is made again under a finger would lose the tap.
    let lights = Memo::new(move |_| status.with(|status| status.as_ref()?.lights.clone()));
    let there = Memo::new(move |_| lights.with(Option::is_some));
    let on = Memo::new(move |_| lights.with(|lights| lights.as_ref().is_some_and(|l| l.on)));
    let said = move || lights.with(|lights| lights.as_ref().map(said));
    move || {
        there.get().then(|| {
            view! {
                <section class="on-the-wall lights" data-testid="lights">
                    <h2>"Svetlá"</h2>
                    <div class="choice" role="group" aria-label="Svetlá">
                        <button
                            aria-pressed=move || if on.get() { "true" } else { "false" }
                            on:click=move |_| follow.run(!on.get_untracked())
                        >
                            "Farby a tempo podľa skladieb"
                            <small class=move || if on.get() { "good" } else { "" }>
                                {move || if on.get() { "zapnuté" } else { "vypnuté" }}
                            </small>
                        </button>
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
    use ws_api::LightsTempo;

    #[test]
    fn it_says_what_is_on_and_who_chose_it() {
        let lights = |scene: Option<&str>, ours, allowed| Lights {
            on: true,
            allowed: Some(allowed),
            scene: scene.map(String::from),
            ours,
            tempo: None,
            closed: false,
            error: None,
        };
        let gold = Some("Zlatá");
        for (lights, text) in [
            (
                lights(gold, true, true),
                "Svieti Zlatá, spustila ju skladba.",
            ),
            (
                lights(gold, false, true),
                "Svieti Zlatá, skladba ju nespustila.",
            ),
            (lights(None, false, true), "Nesvieti žiadna farebná scéna."),
            (
                lights(gold, false, false),
                "Svieti Zlatá, skladba ju nespustila. Osvetľovač má skladby na svojom pulte vypnuté.",
            ),
            (
                // Here it is off already.
                Lights {
                    on: false,
                    ..lights(gold, false, false)
                },
                "Svieti Zlatá, skladba ju nespustila.",
            ),
            (
                Lights {
                    tempo: Some(LightsTempo {
                        bpm: 127.97,
                        ours: true,
                    }),
                    ..lights(gold, true, true)
                },
                "Svieti Zlatá, spustila ju skladba. Tempo 128 majú zo skladby.",
            ),
            (
                Lights {
                    tempo: Some(LightsTempo {
                        bpm: 83.0,
                        ours: false,
                    }),
                    ..lights(gold, false, false)
                },
                "Svieti Zlatá, skladba ju nespustila. Tempo 83 im dal osvetľovač. \
                 Osvetľovač má skladby na svojom pulte vypnuté.",
            ),
            (Lights::default(), "Zisťuje sa, čo svieti."),
            (
                Lights {
                    closed: true,
                    ..Lights::default()
                },
                "Program svetiel nebeží, farby sa teraz nemenia.",
            ),
            (
                Lights {
                    error: Some("refused".into()),
                    ..lights(gold, true, true)
                },
                "Svetlá neodpovedajú, ostáva na nich to, čo tam je.",
            ),
        ] {
            assert_eq!(said(&lights), text);
        }
    }
}
