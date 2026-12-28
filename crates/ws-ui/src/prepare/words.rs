//! What the page for a song says in words.

use super::ideas::silent;
use super::takes::lack;
use super::work::Work;
use crate::LOST;
use ws_api::prepare::ideas::Silent;
use ws_api::prepare::takes::Lack;
use ws_api::prepare::{Block, Feel, Kind, Pace, Phrase, Shade, Spot};

/// What the picture may lack: all that an engine notes about a phrase is about its letters.
pub const LETTERS_LACK: &str = "Na stene to bude vyzerať inak: písmo skladby tu chýba alebo \
                                nevie napísať niektorý znak.";

/// Why something did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// Somebody else has written the song since it was opened.
    Stale,
    Lost,
    /// wall-songs is off: nothing is drawn.
    Off,
    /// There is no file of this song.
    Missing,
    /// This can be changed like that only in the song file.
    Elsewhere(Spot),
    /// There is no sound of the place that was asked for.
    Unheard(Lack),
    /// An AI gives no drafts.
    Silent(Silent),
    /// The service says why.
    Refused(String),
}

impl Trouble {
    pub fn text(&self) -> String {
        match self {
            Trouble::Stale => {
                "Skladbu medzitým zmenil niekto iný. Tvoje zmeny sa do nej už nedajú \
                               uložiť. Načítaj ju znova a urob ich ešte raz."
                    .into()
            }
            Trouble::Lost => format!("{LOST}. Skúša sa znova."),
            Trouble::Off => "wall-songs je vypnutý, preto tu nie je ukážka.".into(),
            Trouble::Missing => "Táto skladba nemá súbor. Pripraví ho AI.".into(),
            Trouble::Elsewhere(Spot::Phrase(_, phrase)) => format!(
                "Toto sa vo fráze {phrase} dá zmeniť len priamo v súbore skladby. \
                 Vráť to späť a popros o to AI."
            ),
            Trouble::Elsewhere(Spot::Backgrounds) => {
                "Toto sa na pozadiach dá zmeniť len priamo v súbore skladby. Vráť to späť a \
                 popros o to AI."
                    .into()
            }
            Trouble::Elsewhere(Spot::Look) => {
                "Toto sa na vzhľade dá zmeniť len priamo v súbore skladby. Vráť to späť a \
                 popros o to AI."
                    .into()
            }
            Trouble::Elsewhere(Spot::Course) => {
                "Priebeh má v súbore skladby poznámky, ktoré by sa zmenou stratili, preto sa dá \
                 zmeniť len tam. Vráť to späť a popros o to AI."
                    .into()
            }
            Trouble::Elsewhere(Spot::Parts) => {
                "Pohyby textov v častiach skladby majú v súbore poznámky, ktoré by sa zmenou \
                 stratili, preto sa dajú zmeniť len tam. Vráť to späť a popros o to AI."
                    .into()
            }
            Trouble::Unheard(why) => lack(*why).into(),
            Trouble::Silent(_) => silent(self),
            Trouble::Refused(why) => format!("Takto to nejde: {why}"),
        }
    }
}

/// The same on the page for the style of the event.
pub fn of_style(trouble: &Trouble) -> String {
    match trouble {
        Trouble::Stale => "Štýl medzitým zmenil niekto iný. Tvoje zmeny sa už nedajú uložiť. \
                           Načítaj ho znova a urob ich ešte raz."
            .into(),
        trouble => trouble.text(),
    }
}

/// What the page says about what is saved.
pub fn saved(work: &Work, busy: bool) -> String {
    match work.mistake().filter(|_| !busy) {
        Some(mistake) => format!("Nedá sa uložiť: {mistake}"),
        None => state(busy, work.unsaved(), work.is_before()),
    }
}

/// The same for something that has no mistakes.
pub fn state(busy: bool, unsaved: bool, is_before: bool) -> String {
    let text = match (unsaved, is_before) {
        _ if busy => "Pracuje sa…",
        (false, _) => "Všetko je uložené.",
        (true, false) => "Máš neuložené zmeny.",
        (true, true) => "Toto je predošlá verzia. Platiť bude, až keď ju uložíš.",
    };
    text.into()
}

/// A number with a decimal comma and no more digits than it needs.
fn number(value: f64) -> String {
    let short = format!("{value:.2}");
    let short = short.trim_end_matches('0').trim_end_matches('.');
    short.replace('.', ",")
}

/// A length in beats: 1 doba, 2 doby, 5 dôb, 4,5 doby.
pub fn beats(value: f64) -> String {
    let text = number(value);
    let name = match text.as_str() {
        "1" => "doba",
        "2" | "3" | "4" => "doby",
        part if part.contains(',') => "doby",
        _ => "dôb",
    };
    format!("{text} {name}")
}

/// Who says when the texts or the backgrounds begin, by their name.
pub fn led(name: &str, by_the_course: bool, by_slides: bool) -> String {
    let other = match by_slides {
        true => "slajdov z Presentera",
        false => "nôt z Abletonu",
    };
    if by_the_course {
        format!(
            "{name} idú podľa tejto osi, podľa miesta skladby v AbleSete. Keď AbleSet neodpovedá, \
             idú podľa {other}."
        )
    } else {
        format!("{name} idú podľa {other}. Prvou zmenou tu prejdú na túto os.")
    }
}

/// What a motion that goes with the singing does in a phrase.
pub fn sung(is_timed: bool) -> &'static str {
    match is_timed {
        true => "Slová idú presne vtedy, keď sa spievajú.",
        false => {
            "Pri tejto fráze sa ešte nevie, kedy sa jej slová spievajú, preto ide slovo každú pol \
             dobu. Zistí to tlačidlo „Časovať texty podľa spevu“ na strane Priebeh."
        }
    }
}

/// The way back from the course.
pub fn back(to_slides: bool) -> &'static str {
    match to_slides {
        true => "Vrátiť na slajdy",
        false => "Vrátiť na noty",
    }
}

/// A time of the film.
pub fn seconds(value: f64) -> String {
    format!("{value:.1} s").replace('.', ",")
}

pub fn length(phrase: &Phrase) -> String {
    let beats = beats(phrase.shape.length);
    match phrase.beats {
        Some(_) => beats,
        None => "do ďalšej frázy".into(),
    }
}

/// The feeling that a group of motions gives.
pub fn feel(feel: Option<Feel>) -> &'static str {
    match feel {
        Some(Feel::Calm) => "Pokojné",
        Some(Feel::Joyful) => "Radostné",
        Some(Feel::Strong) => "Silné",
        Some(Feel::Hard) => "Tvrdé",
        None => "Ostatné",
    }
}

/// How much moves in a loop.
pub fn pace(pace: Pace) -> &'static str {
    match pace {
        Pace::Subtle => "Jemné",
        Pace::Slow => "Pomalé",
        Pace::Medium => "Stredné",
        Pace::Fast => "Rýchle",
        Pace::Hyper => "Divoké",
    }
}

/// How fat a font is; the usual weight is not worth a word.
pub fn weight(weight: f32) -> Option<&'static str> {
    match weight {
        weight if weight >= 850.0 => Some("najhrubšie"),
        weight if weight >= 600.0 => Some("hrubé"),
        weight if weight < 350.0 => Some("tenké"),
        _ => None,
    }
}

/// Characters with a space between them, so that each can be seen.
pub fn spaced(characters: &str) -> String {
    let all = characters.chars().map(String::from);
    all.collect::<Vec<_>>().join(" ")
}

/// The colour of a loop.
pub fn shade(shade: Shade) -> &'static str {
    match shade {
        Shade::Red => "Červené",
        Shade::Gold => "Zlaté",
        Shade::Green => "Zelené",
        Shade::Blue => "Modré",
        Shade::Violet => "Fialové",
        Shade::Pink => "Ružové",
        Shade::Many => "Farebné",
        Shade::None => "Biele a sivé",
    }
}

/// 1 slučka, 2 slučky, 5 slučiek.
pub fn loops(count: usize) -> String {
    let name = match count {
        1 => "slučka",
        2..=4 => "slučky",
        _ => "slučiek",
    };
    format!("{count} {name}")
}

/// 1 obraz, 2 obrazy, 5 obrazov.
pub fn lights(count: usize) -> String {
    let name = match count {
        1 => "obraz",
        2..=4 => "obrazy",
        _ => "obrazov",
    };
    format!("{count} {name}")
}

/// A colour of the lights, of red, green and blue from 0 to 1, as the page writes it.
pub fn colour_of_light(colour: [f32; 3]) -> String {
    let [red, green, blue] = colour.map(|part| (part.clamp(0.0, 1.0) * 255.0).round());
    format!("rgb({red} {green} {blue})")
}

/// When a motion works, in a word.
pub fn kind(kind: Option<Kind>) -> &'static str {
    match kind {
        Some(Kind::Comes) => "príchod",
        Some(Kind::Lasts) => "trvá",
        Some(Kind::Leaves) => "odchod",
        None => "",
    }
}

/// Why a motion has no block. A phrase that jumps with the band does not blink meanwhile.
pub fn nothing(dark: bool) -> &'static str {
    match dark {
        true => "fráza skáče, preto toto svetlo mlčí",
        false => "v tejto fráze nič nerobí",
    }
}

/// What a block is about, and what of it can be dragged.
pub fn block(block: &Block) -> &'static str {
    match (block.kind, block.shifts) {
        (Kind::Comes, _) => "Príde a skončí. Potiahni ho celý alebo len jeho koniec.",
        (Kind::Lasts, true) => "Trvá do konca frázy. Potiahni ho, keď má začať inokedy.",
        (Kind::Lasts, false) => "Trvá celú frázu a riadi ho kapela, posunúť sa nedá.",
        (Kind::Leaves, _) => "Končí sa s frázou. Potiahni jeho začiatok.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::{Shape, Song, Track};

    #[test]
    fn a_motion_without_a_block_says_why() {
        assert_eq!(nothing(true), "fráza skáče, preto toto svetlo mlčí");
        assert_eq!(nothing(false), "v tejto fráze nič nerobí");
    }

    #[test]
    fn it_is_said_whether_the_singing_is_known() {
        assert_eq!(sung(true), "Slová idú presne vtedy, keď sa spievajú.");
        let unknown = sung(false);
        assert!(unknown.contains("ide slovo každú pol dobu"), "{unknown}");
        assert!(unknown.contains("„Časovať texty podľa spevu“"), "{unknown}");
    }

    #[test]
    fn a_colour_of_the_lights_is_one_of_the_page() {
        assert_eq!(colour_of_light([1.0, 0.42, 0.0]), "rgb(255 107 0)");
        assert_eq!(colour_of_light([-0.5, 2.0, 0.5]), "rgb(0 255 128)");
    }

    #[test]
    fn it_is_said_who_leads() {
        let own = led("Pozadia", true, false);
        assert!(own.starts_with("Pozadia idú podľa tejto osi"));
        assert!(own.ends_with("idú podľa nôt z Abletonu."));
        assert!(led("Texty", true, true).ends_with("idú podľa slajdov z Presentera."));
        assert!(led("Texty", false, false).starts_with("Texty idú podľa nôt z Abletonu."));
        assert!(led("Texty", false, true).starts_with("Texty idú podľa slajdov z Presentera."));
        assert_eq!(
            [true, false].map(back),
            ["Vrátiť na slajdy", "Vrátiť na noty"]
        );
    }

    #[test]
    fn a_length_is_said_as_a_person_says_it() {
        let said = [1.0, 2.0, 4.0, 5.0, 16.0, 4.5, 0.25, 1.999_9, 21.0, 0.0].map(beats);
        let expected = [
            "1 doba",
            "2 doby",
            "4 doby",
            "5 dôb",
            "16 dôb",
            "4,5 doby",
            "0,25 doby",
            "2 doby",
            "21 dôb",
            "0 dôb",
        ];
        assert_eq!(said, expected);
        assert_eq!([0.0, 1.26, 10.0].map(seconds), ["0,0 s", "1,3 s", "10,0 s"]);
        let mut phrase = Phrase {
            shape: Shape {
                length: 8.0,
                ..Shape::default()
            },
            ..Phrase::default()
        };
        assert_eq!(length(&phrase), "do ďalšej frázy");
        phrase.beats = Some(8.0);
        assert_eq!(length(&phrase), "8 dôb");
    }

    #[test]
    fn every_group_and_kind_of_motions_has_a_word() {
        let feelings = [Feel::Calm, Feel::Joyful, Feel::Strong, Feel::Hard].map(Some);
        let said = feelings.map(feel);
        assert_eq!(said, ["Pokojné", "Radostné", "Silné", "Tvrdé"]);
        assert_eq!(feel(None), "Ostatné");
        let said = [Kind::Comes, Kind::Lasts, Kind::Leaves].map(|one| kind(Some(one)));
        assert_eq!(said, ["príchod", "trvá", "odchod"]);
        assert_eq!(kind(None), "");
    }

    #[test]
    fn a_loop_is_told_in_words() {
        let paces = [
            Pace::Subtle,
            Pace::Slow,
            Pace::Medium,
            Pace::Fast,
            Pace::Hyper,
        ];
        let said = paces.map(pace);
        assert_eq!(said, ["Jemné", "Pomalé", "Stredné", "Rýchle", "Divoké"]);
        let shades = [Shade::Red, Shade::Gold, Shade::Green, Shade::Blue];
        assert_eq!(shades.map(shade), ["Červené", "Zlaté", "Zelené", "Modré"]);
        let shades = [Shade::Violet, Shade::Pink, Shade::Many, Shade::None];
        let said = ["Fialové", "Ružové", "Farebné", "Biele a sivé"];
        assert_eq!(shades.map(shade), said);
        let counts = [0, 1, 2, 4, 5].map(loops);
        let said = ["0 slučiek", "1 slučka", "2 slučky", "4 slučky", "5 slučiek"];
        assert_eq!(counts, said);
        let counts = [0, 1, 2, 4, 5].map(lights);
        let said = ["0 obrazov", "1 obraz", "2 obrazy", "4 obrazy", "5 obrazov"];
        assert_eq!(counts, said);
    }

    #[test]
    fn a_font_is_told_in_words() {
        let all = [349.0, 350.0, 599.0, 600.0, 849.0, 850.0].map(weight);
        let [thin, fat, fattest] = [Some("tenké"), Some("hrubé"), Some("najhrubšie")];
        assert_eq!(all, [thin, None, None, fat, fat, fattest]);
        assert_eq!(spaced("ľť"), "ľ ť");
        let [stale, off] = [Trouble::Stale, Trouble::Off];
        assert!(of_style(&stale).starts_with("Štýl medzitým"));
        assert_eq!(of_style(&off), off.text());
    }

    #[test]
    fn the_page_says_what_is_not_saved() {
        let song = Song {
            phrases: vec![Phrase {
                number: 3,
                text: "Radujme sa!".into(),
                ..Phrase::default()
            }],
            ..Song::default()
        };
        let mut work = Work::new(song.clone());
        assert_eq!(saved(&work, false), "Všetko je uložené.");
        assert_eq!(saved(&work, true), "Pracuje sa…");
        work.stretch(0, 4.0);
        assert_eq!(saved(&work, false), "Máš neuložené zmeny.");
        work.write(0, String::new());
        assert_eq!(saved(&work, false), "Nedá sa uložiť: Fráza 3 nemá text.");
        let before = saved(&Work::before(song), false);
        assert_eq!(
            before,
            "Toto je predošlá verzia. Platiť bude, až keď ju uložíš."
        );
    }

    #[test]
    fn a_trouble_says_what_to_do() {
        assert!(Trouble::Stale.text().contains("Načítaj ju znova"));
        assert_eq!(Trouble::Lost.text(), "Služba neodpovedá. Skúša sa znova.");
        assert!(Trouble::Off.text().contains("je vypnutý"));
        assert!(Trouble::Missing.text().contains("nemá súbor"));
        let elsewhere = Trouble::Elsewhere(Spot::Phrase(Track::Second, 3)).text();
        assert!(elsewhere.contains("vo fráze 3 "), "{elsewhere}");
        assert!(elsewhere.contains("popros o to AI"), "{elsewhere}");
        let elsewhere = Trouble::Elsewhere(Spot::Backgrounds).text();
        assert!(elsewhere.contains("na pozadiach"), "{elsewhere}");
        let elsewhere = Trouble::Elsewhere(Spot::Look).text();
        assert!(elsewhere.contains("na vzhľade"), "{elsewhere}");
        let elsewhere = Trouble::Elsewhere(Spot::Course).text();
        assert!(elsewhere.starts_with("Priebeh má"), "{elsewhere}");
        let elsewhere = Trouble::Elsewhere(Spot::Parts).text();
        assert!(elsewhere.starts_with("Pohyby textov"), "{elsewhere}");
        let unheard = Trouble::Unheard(Lack::End);
        assert_eq!(unheard.text(), lack(Lack::End));
        let refused = Trouble::Refused("the text is empty".into());
        assert_eq!(refused.text(), "Takto to nejde: the text is empty");
    }

    #[test]
    fn every_kind_of_block_is_explained() {
        let of = |kind, shifts| {
            let said = block(&Block {
                from: 0.0,
                to: 1.0,
                kind,
                shifts,
            });
            said.split_once('.').unwrap().0
        };
        assert_eq!(of(Kind::Comes, true), "Príde a skončí");
        assert_eq!(of(Kind::Lasts, true), "Trvá do konca frázy");
        let band = "Trvá celú frázu a riadi ho kapela, posunúť sa nedá";
        assert_eq!(of(Kind::Lasts, false), band);
        assert_eq!(of(Kind::Leaves, false), "Končí sa s frázou");
    }
}
