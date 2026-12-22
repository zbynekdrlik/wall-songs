//! Follows Presenter and hands on what it tells.

use crate::board::Board;
use crate::config::PresenterConfig;
use crate::input::{Arrived, Inlet, Input};
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Instant;
use tracing::{info, warn};
use ws_api::PresenterState;
use ws_rig::presenter::{Told, follow as follow_address};

/// Follows it until this is dropped; without an address there is nothing to follow.
pub async fn follow(config: &PresenterConfig, inlet: &Inlet, board: &Board) -> Infallible {
    if let Some(address) = &config.url {
        board.presenter(|presenter| presenter.state = PresenterState::Connecting);
        info!(address, library = config.library, "following Presenter");
        follow_address(address, |told| hand_on(told, &config.library, inlet, board)).await
    } else {
        std::future::pending().await
    }
}

fn hand_on(told: Told, band: &str, inlet: &Inlet, board: &Board) {
    match told {
        Told::Connected => {
            info!("Presenter is connected");
            board.presenter(|presenter| {
                (presenter.state, presenter.error) = (PresenterState::Connected, None);
            });
        }
        Told::Lost(why) => {
            warn!(why, "Presenter cannot be followed, what is on stays");
            board.presenter(|presenter| {
                (presenter.state, presenter.error) = (PresenterState::Lost, Some(why));
            });
        }
        Told::Presentation(presentation) => {
            let number = ours(presentation.number, presentation.library.as_deref(), band);
            info!(
                name = presentation.name,
                library = presentation.library,
                number,
                slides = presentation.pages.len(),
                "a presentation in Presenter"
            );
            board.presenter(|presenter| presenter.presentation = Some(presentation.name.clone()));
            let mut presentation = Arc::unwrap_or_clone(presentation);
            presentation.number = number;
            inlet(Arrived {
                at: Instant::now(),
                input: Input::Live(Arc::new(presentation)),
            });
        }
        Told::Slide(at, mut slide) => {
            slide.number = ours(slide.number, slide.library.as_deref(), band);
            if slide.presentation.is_none() {
                board.presenter(|presenter| presenter.presentation = None);
            }
            let input = Input::Slide(slide);
            inlet(Arrived { at, input });
        }
    }
}

/// The number leads to our song file and to Ableton's note only in the library of the band:
/// others have the same numbers for other songs.
fn ours(number: Option<u16>, library: Option<&str>, band: &str) -> Option<u16> {
    number.filter(|_| library == Some(band))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use ws_rig::presenter::{Presentation, Slide};

    #[test]
    fn only_a_song_of_the_band_keeps_its_number() {
        let board = Board::default();
        let arrived = Arc::new(Mutex::new(Vec::new()));
        let taken = arrived.clone();
        let inlet: Inlet = Arc::new(move |arrived| taken.lock().unwrap().push(arrived.input));
        for (library, expected) in [
            (Some("NEW LEVEL"), Some(163)),
            (Some("TYMY"), None),
            (None, None),
        ] {
            let library = library.map(String::from);
            let presentation = Presentation {
                id: "p".into(),
                name: "163 x".into(),
                library: library.clone(),
                number: Some(163),
                pages: Vec::new(),
            };
            let slide = Slide {
                presentation: Some("p".into()),
                library,
                number: Some(163),
                ..Slide::default()
            };
            let slide = Told::Slide(Instant::now(), slide);
            for told in [Told::Presentation(Arc::new(presentation)), slide] {
                hand_on(told, "NEW LEVEL", &inlet, &board);
            }
            let got = std::mem::take(&mut *arrived.lock().unwrap());
            let [Input::Live(live), Input::Slide(slide)] = &got[..] else {
                panic!("the presentation goes before its slide");
            };
            assert_eq!((live.number, slide.number), (expected, expected));
        }
    }

    #[test]
    fn the_state_is_on_the_board() {
        let board = Board::default();
        let inlet: Inlet = Arc::new(|_| {});
        let state = |told| {
            hand_on(told, "NEW LEVEL", &inlet, &board);
            let presenter = board.status().presenter;
            (presenter.state, presenter.error, presenter.presentation)
        };
        let name = || Some("020 Koleda".to_string());
        let presentation = Arc::new(Presentation {
            name: "020 Koleda".into(),
            ..Presentation::default()
        });
        use PresenterState as S;
        assert_eq!(state(Told::Connected), (S::Connected, None, None));
        let chosen = state(Told::Presentation(presentation));
        assert_eq!(chosen, (S::Connected, None, name()));
        let lost = state(Told::Lost("silent".into()));
        assert_eq!(lost, (S::Lost, Some("silent".into()), name()));
        assert_eq!(state(Told::Connected), (S::Connected, None, name()));
        let nothing = state(Told::Slide(Instant::now(), Slide::default()));
        assert_eq!(nothing, (S::Connected, None, None));
    }
}
