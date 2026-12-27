//! What the operator sees and hears of the hall from anywhere: the picture in the cut of the LED
//! wall, and the sound after a tap.

use leptos::html::Canvas;
use leptos::prelude::*;
use ws_api::{Live, Show, Status};
use wstack_listen::rules::{Listen, Phase};

/// What the browser brings.
#[derive(Clone, Copy)]
pub struct Senses {
    /// Where the pictures are drawn, one after another.
    pub canvas: NodeRef<Canvas>,
    /// Whether they come.
    pub seen: RwSignal<bool>,
    pub sound: RwSignal<Listen>,
    /// A tap on the key: the sound on, or off again.
    pub listen: Callback<()>,
}

/// Whose picture this is. The one of Resolume cannot be seen here.
fn caption(status: &Status, seen: bool) -> &'static str {
    let shows = status.wall.as_ref().and_then(|wall| wall.shows);
    match (seen, shows) {
        (false, _) => "Obraz teraz nejde.",
        (true, Some(Show::WallSongs)) => "Toto je teraz na stene.",
        (true, Some(Show::Resolume)) => "Obraz z wall-songs. Na stene je teraz Resolume.",
        (true, None) => "Toto posiela wall-songs na stenu.",
    }
}

/// How it goes with the sound; nothing while nobody wants it. `public` is the name under which the
/// page has HTTPS.
fn told(phase: &Phase, public: Option<&str>) -> Option<String> {
    let text = match phase {
        Phase::Off => return None,
        Phase::Opening => "Zvuk sa pripája…",
        Phase::Playing => "Hrá zvuk zo sály.",
        Phase::Stopped => "Prehliadač zvuk zastavil. Ťuknutie na stránku ho pustí.",
        Phase::Fault => "Tento prehliadač zvuk nevie prehrať.",
        Phase::Silent(why) | Phase::Ended(why) => return Some(format!("Zvuk teraz nejde: {why}.")),
        Phase::Lost => "Spojenie vypadlo, skúša sa znova.",
        Phase::TooOld => "Na zvuk je tento prehliadač príliš starý.",
        Phase::NotSecure => {
            return Some(match public {
                Some(name) => format!("Zvuk hrá len na adrese https://{name}/live"),
                None => "Zvuk hrá len na stránke s https.".into(),
            });
        }
        Phase::NoServer => "Zvuk sa nepodarilo pripojiť.",
    };
    Some(text.into())
}

#[component]
pub fn Hall(
    #[prop(into)] status: Signal<Option<Status>>,
    #[prop(into)] live: Signal<Option<Live>>,
    senses: Senses,
) -> impl IntoView {
    let Senses {
        canvas,
        seen,
        sound,
        listen,
    } = senses;
    // The room is there before the first picture: nothing may jump away under a finger.
    let shape = Memo::new(move |_| live.with(|live| live.as_ref().map(|live| live.wall)));
    let shape = move || {
        let [width, height] = shape.get()?;
        Some(format!("aspect-ratio: {width} / {height}"))
    };
    let caption = move || status.with(|status| Some(caption(status.as_ref()?, seen.get())));
    let told = move || {
        let public = status.with(|status| Some(status.as_ref()?.https.as_ref()?.name.clone()));
        sound.with(|sound| told(sound.phase(), public.as_deref()))
    };
    let caption = Memo::new(move |_| caption());
    let told = Memo::new(move |_| told());
    let is_on = Memo::new(move |_| sound.with(Listen::is_on));
    view! {
        <section class="on-wall hall" data-testid="hall">
            <canvas
                node_ref=canvas
                style=shape
                class:old=move || !seen.get()
                role="img"
                aria-label="Obraz na LED stenu"
            ></canvas>
            <div class="about-film">
                <p class="remark" aria-live="polite">
                    {move || caption.get()}" "{move || told.get()}
                </p>
                <button
                    data-testid="listen"
                    aria-pressed=move || if is_on.get() { "true" } else { "false" }
                    on:click=move |_| listen.run(())
                >
                    "Počúvať sálu"
                </button>
            </div>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::Wall;

    #[test]
    fn it_is_said_whose_picture_it_is() {
        let status = |shows| Status {
            wall: Some(Wall {
                shows,
                ..Wall::default()
            }),
            ..Status::default()
        };
        let ours = status(Some(Show::WallSongs));
        assert_eq!(caption(&ours, true), "Toto je teraz na stene.");
        assert_eq!(caption(&ours, false), "Obraz teraz nejde.");
        let theirs = status(Some(Show::Resolume));
        assert!(caption(&theirs, true).ends_with("je teraz Resolume."));
        for unknown in [status(None), Status::default()] {
            assert_eq!(caption(&unknown, true), "Toto posiela wall-songs na stenu.");
        }
    }

    #[test]
    fn the_operator_reads_why_there_is_no_sound() {
        assert_eq!(told(&Phase::Off, None), None);
        let said = |phase, public| told(&phase, public).unwrap();
        assert_eq!(
            said(Phase::Silent("nikto nehrá".into()), None),
            "Zvuk teraz nejde: nikto nehrá."
        );
        assert_eq!(
            said(Phase::NotSecure, Some("songs.example.org")),
            "Zvuk hrá len na adrese https://songs.example.org/live"
        );
        assert!(said(Phase::NotSecure, None).ends_with("s https."));
        let all = [
            Phase::Opening,
            Phase::Playing,
            Phase::Stopped,
            Phase::Fault,
            Phase::Lost,
            Phase::TooOld,
            Phase::NoServer,
        ];
        let mut all = all.map(|phase| said(phase, None)).to_vec();
        all.dedup();
        assert_eq!(all.len(), 7, "{all:?}");
        assert!(all.iter().all(|text| !text.is_empty()));
    }
}
