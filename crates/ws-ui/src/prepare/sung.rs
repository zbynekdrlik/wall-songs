//! The texts of the song timed by the singing in its recording, as the page tells about it.

use ws_api::prepare::sung::Why;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum State {
    /// Nobody has asked for it.
    #[default]
    Idle,
    /// The service has not said yet that it begins.
    Asked,
    /// So much of the song was listened to, from 0 to 1.
    Heard(f64),
    /// So many texts were not heard well enough.
    Timed(usize),
    Failed(Why),
    /// The timeline is another one than when it was asked for.
    Changed,
}

impl State {
    pub fn is_busy(self) -> bool {
        matches!(self, State::Asked | State::Heard(_))
    }

    pub fn text(self) -> String {
        match self {
            State::Idle => "Texty môžu začínať podľa spevu v tejto nahrávke.".into(),
            State::Asked => "Hľadá sa, kedy sa ktorý text spieva.".into(),
            State::Heard(part) => format!(
                "Hľadá sa, kedy sa ktorý text spieva: {} %. Trvá to niekoľko minút.",
                (part * 100.0).round()
            ),
            State::Timed(0) => {
                "Texty začínajú podľa spevu. Pusti si skladbu, a keď sedia, ulož ju.".into()
            }
            State::Timed(unsure) => {
                let texts = match unsure {
                    1 => "Jeden text nebolo dobre počuť, na osi je označený.".to_string(),
                    2..=4 => format!("{unsure} texty nebolo dobre počuť, na osi sú označené."),
                    _ => format!("{unsure} textov nebolo dobre počuť, na osi sú označené."),
                };
                format!("Texty začínajú podľa spevu. {texts}")
            }
            State::Failed(why) => failed(why).into(),
            State::Changed => {
                "Os sa medzitým zmenila, preto sa na nej nič neposunulo. Spusti to znova.".into()
            }
        }
    }
}

/// The band's set says when the texts are sung, and so many of them are not there.
pub fn by_set(missing: usize) -> String {
    let texts = match missing {
        0 => return "Časy textov sú zo slov v Abletone a menia sa tam.".into(),
        1 => "Jeden text tam nie je, na osi je označený a ide podľa ostatných.".to_string(),
        2..=4 => format!("{missing} texty tam nie sú, na osi sú označené a idú podľa ostatných."),
        _ => format!("{missing} textov tam nie je, na osi sú označené a idú podľa ostatných."),
    };
    format!("{} {texts}", by_set(0))
}

fn failed(why: Why) -> &'static str {
    match why {
        Why::Network => "Na tomto počítači chýba model, ktorý počuje slová.",
        Why::Playing => "Kapela práve hrá a počítač patrí stene. Spusti to, keď dohrá.",
        Why::Texts => "V nahrávke nie je žiadny text z tejto osi.",
        Why::Silent => "V tejto nahrávke nie je dosť počuť spev.",
        Why::Order => {
            "Texty sa v tomto poradí do nahrávky nezmestia. Pozri, či idú za sebou tak, ako sa \
             spievajú."
        }
        Why::Broken => "Nepodarilo sa to. Spusti to znova.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_far_it_is_and_only_then_it_is_busy() {
        assert!(State::Heard(0.426).text().contains(": 43 %."));
        assert!(State::Heard(0.0).is_busy() && State::Asked.is_busy());
        for state in [State::Idle, State::Timed(0), State::Changed] {
            assert!(!state.is_busy(), "{state:?}");
        }
    }

    #[test]
    fn the_texts_for_a_person_are_counted_as_people_count() {
        for (unsure, words) in [
            (1, "Jeden text nebolo dobre počuť, na osi je označený."),
            (2, "2 texty nebolo dobre počuť, na osi sú označené."),
            (4, "4 texty nebolo"),
            (5, "5 textov nebolo dobre počuť, na osi sú označené."),
        ] {
            assert!(State::Timed(unsure).text().contains(words), "{unsure}");
        }
        assert!(!State::Timed(0).text().contains("nebolo"));
        for (missing, words) in [
            (
                1,
                "Jeden text tam nie je, na osi je označený a ide podľa ostatných.",
            ),
            (
                2,
                "2 texty tam nie sú, na osi sú označené a idú podľa ostatných.",
            ),
            (4, "4 texty tam"),
            (
                5,
                "5 textov tam nie je, na osi sú označené a idú podľa ostatných.",
            ),
        ] {
            let all = "Časy textov sú zo slov v Abletone a menia sa tam.";
            assert_eq!(by_set(0), all);
            let told = by_set(missing);
            assert!(told.starts_with(&format!("{all} {words}")), "{told}");
        }
    }

    #[test]
    fn every_end_has_its_own_words() {
        let whys = [
            Why::Network,
            Why::Playing,
            Why::Texts,
            Why::Silent,
            Why::Order,
            Why::Broken,
        ];
        let mut all: Vec<String> = whys.map(|why| State::Failed(why).text()).to_vec();
        all.extend([State::Idle, State::Asked, State::Changed].map(State::text));
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(all.iter().all(|text| text.ends_with('.')));
    }
}
