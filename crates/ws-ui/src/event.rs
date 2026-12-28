//! The nearest event in words: which of its songs are ready, the worst first, and every song in
//! the order in which it is played.

use leptos::prelude::*;
use ws_api::{Event, EventSong, EventState, Readiness};

/// More of the different words than this do not fit into a sentence.
const WORDS: usize = 6;

/// Colour and name of every kind of readiness, the worst first.
const KINDS: [(&str, &str); 7] = [
    ("bad", "Chyba v súbore"),
    ("bad", "Bez textu"),
    ("bad", "Nota ju nespustí"),
    ("attention", "Nevie sa"),
    ("attention", "Len slajdy z Presentera"),
    ("attention", "Iné slová ako v Presenteri"),
    ("good", "Pripravené"),
];

/// Its place among the kinds.
fn kind(readiness: &Readiness) -> usize {
    match readiness {
        Readiness::Broken { .. } => 0,
        Readiness::Textless => 1,
        Readiness::Deckless => 2,
        Readiness::Unknown => 3,
        Readiness::Slides => 4,
        Readiness::Differs { .. } => 5,
        Readiness::Ready { .. } => 6,
    }
}

pub fn colour(readiness: &Readiness) -> &'static str {
    KINDS[kind(readiness)].0
}

/// As it stands in the name of the song everywhere.
fn number(song: &EventSong) -> String {
    format!("{:03}", song.number)
}

/// Colour and text of every kind that some songs have, the worst first.
pub fn summary(event: &Event) -> Vec<(&'static str, String)> {
    let numbers = |of: usize| {
        let mut numbers: Vec<String> = Vec::new();
        for song in event.songs.iter().filter(|s| kind(&s.readiness) == of) {
            // A song can be played twice.
            if !numbers.contains(&number(song)) {
                numbers.push(number(song));
            }
        }
        numbers.join(", ")
    };
    let kinds = KINDS.iter().enumerate();
    kinds
        .map(|(of, (colour, name))| (*colour, name, numbers(of)))
        .filter(|(_, _, numbers)| !numbers.is_empty())
        .map(|(colour, name, numbers)| (colour, format!("{name}: {numbers}")))
        .collect()
}

/// What an operator has to know about a song, in one sentence.
pub fn sentence(readiness: &Readiness) -> String {
    match readiness {
        Readiness::Broken { why } => format!("Súbor skladby sa nedá použiť: {why}"),
        Readiness::Textless => {
            "Nemá text: ani frázy pre noty z Abletonu, ani slajdy v Presenteri.".into()
        }
        Readiness::Deckless => {
            "Má animovaný text, ale chýba v decks.toml, takže ju nota z Abletonu nespustí.".into()
        }
        Readiness::Unknown => "Nemá animovaný text a nevie sa, či je v Presenteri.".into(),
        Readiness::Slides => "Nemá animovaný text, ukážu sa slajdy z Presentera.".into(),
        Readiness::Differs { added, missing } => {
            let mut text = "Animovaný text má iné slová ako slajdy".to_string();
            for (name, words) in [("navyše", added), ("chýba", missing)] {
                if !words.is_empty() {
                    text += &format!(", {name}: {}", some_of(words));
                }
            }
            text + "."
        }
        Readiness::Ready { compared: true } => "Pripravená.".into(),
        Readiness::Ready { compared: false } => {
            "Pripravená, slová sa nedali porovnať s Presenterom.".into()
        }
    }
}

fn some_of(words: &[String]) -> String {
    let shown = words[..words.len().min(WORDS)].join(", ");
    match words.len().saturating_sub(WORDS) {
        0 => shown,
        more => format!("{shown} a ďalšie ({more})"),
    }
}

/// What is wrong with the list itself.
pub fn remarks(event: &Event) -> Vec<String> {
    let why = |error: &Option<String>| error.clone().unwrap_or_default();
    let mut remarks = Vec::new();
    match event.state {
        EventState::Off => remarks.push(
            "V config.toml chýba adresa AbleSetu ([ableset] url). Doplnená platí po novom štarte."
                .into(),
        ),
        EventState::Asking => remarks.push("Zisťuje sa v AbleSete.".into()),
        EventState::Known if event.songs.is_empty() => {
            remarks.push("V AbleSete nie je zapnutá žiadna skladba akcie.".into());
        }
        EventState::Known => {}
        EventState::Lost => {
            let why = why(&event.error);
            remarks.push(format!("AbleSet teraz nepovie, čo sa bude hrať: {why}"));
            if !event.songs.is_empty() {
                remarks.push("Zoznam je z jeho poslednej odpovede.".into());
            }
        }
    }
    if event.slides_error.is_some() {
        let why = why(&event.slides_error);
        remarks.push(format!("Presenter nedal všetky slajdy: {why}"));
    }
    if event.words_error.is_some() {
        let why = why(&event.words_error);
        remarks.push(format!(
            "Spievané slová v Abletone teraz nesedia, platia posledné dobré. Pomôže znova spustiť \
             AbleSet: {why}"
        ));
    }
    if !event.unknown.is_empty() {
        let names = event.unknown.join(", ");
        remarks.push(format!(
            "V zozname sú aj položky bez čísla skladby: {names}"
        ));
    }
    remarks
}

/// Where a person works on the song: on its own page, or in the list where it begins from its
/// slides. The rest is not a matter of a page.
fn way(song: &EventSong) -> Option<String> {
    match song.readiness {
        Readiness::Ready { .. } | Readiness::Differs { .. } | Readiness::Deckless => {
            Some(format!("/prepare/{}", song.number))
        }
        Readiness::Slides => Some("/prepare".into()),
        Readiness::Broken { .. } | Readiness::Textless | Readiness::Unknown => None,
    }
}

#[component]
pub fn EventPart(event: Event) -> impl IntoView {
    let kinds = summary(&event).into_iter();
    let kinds = kinds.map(|(colour, text)| view! { <li class=colour>{text}</li> });
    let remarks = remarks(&event).into_iter();
    let remarks = remarks.map(|text| view! { <p class="remark">{text}</p> });
    let songs = event.songs.iter().map(|song| {
        let title = song.title.clone();
        let title = match way(song) {
            Some(way) => view! { <a href=way>{title}</a> }.into_any(),
            None => title.into_any(),
        };
        view! {
            <li class=colour(&song.readiness)>
                <span class="number">{number(song)}</span>
                <div>
                    <strong>{title}</strong>
                    <p>{sentence(&song.readiness)}</p>
                </div>
            </li>
        }
    });
    view! {
        <section class="event" data-testid="event">
            <h2>"Najbližšia akcia"</h2>
            <ul class="kinds" data-testid="kinds">{kinds.collect_view()}</ul>
            {remarks.collect_view()}
            <ol data-testid="songs">{songs.collect_view()}</ol>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(number: u16, readiness: Readiness) -> EventSong {
        EventSong {
            number,
            title: "Koleda".into(),
            bpm: None,
            readiness,
        }
    }

    #[test]
    fn a_song_leads_to_where_it_is_worked_on() {
        let way = |readiness| way(&song(54, readiness));
        let own = Some("/prepare/54".to_string());
        assert_eq!(way(Readiness::Ready { compared: false }), own);
        assert_eq!(way(differs(&["dnes"], &[])), own);
        assert_eq!(way(Readiness::Deckless), own);
        assert_eq!(way(Readiness::Slides).as_deref(), Some("/prepare"));
        let broken = Readiness::Broken { why: "x".into() };
        for nowhere in [broken, Readiness::Textless, Readiness::Unknown] {
            assert_eq!(way(nowhere), None);
        }
    }

    fn differs(added: &[&str], missing: &[&str]) -> Readiness {
        let [added, missing] = [added, missing].map(|words| {
            let words = words.iter().map(|word| word.to_string());
            words.collect()
        });
        Readiness::Differs { added, missing }
    }

    const READY: Readiness = Readiness::Ready { compared: true };

    fn event(songs: Vec<EventSong>) -> Event {
        Event {
            state: EventState::Known,
            error: None,
            slides_error: None,
            words_error: None,
            songs,
            unknown: vec![],
        }
    }

    #[test]
    fn the_worst_is_told_first_and_every_song_once() {
        let why = "x".to_string();
        let songs = vec![
            song(902, READY),
            song(54, Readiness::Slides),
            song(7, differs(&["a"], &[])),
            song(901, Readiness::Ready { compared: false }),
            song(906, Readiness::Deckless),
            song(903, Readiness::Textless),
            song(904, Readiness::Unknown),
            song(54, Readiness::Slides),
            song(905, Readiness::Broken { why }),
            song(8, Readiness::Slides),
        ];
        let expected = [
            ("bad", "Chyba v súbore: 905"),
            ("bad", "Bez textu: 903"),
            ("bad", "Nota ju nespustí: 906"),
            ("attention", "Nevie sa: 904"),
            ("attention", "Len slajdy z Presentera: 054, 008"),
            ("attention", "Iné slová ako v Presenteri: 007"),
            ("good", "Pripravené: 902, 901"),
        ];
        let told = summary(&event(songs));
        let told: Vec<_> = told.iter().map(|(c, text)| (*c, text.as_str())).collect();
        assert_eq!(told, expected);
        assert_eq!(summary(&event(vec![])), []);
    }

    #[test]
    fn every_readiness_is_one_sentence() {
        let why = "songs/54.toml: x".to_string();
        for (readiness, text) in [
            (
                Readiness::Broken { why },
                "Súbor skladby sa nedá použiť: songs/54.toml: x",
            ),
            (
                Readiness::Textless,
                "Nemá text: ani frázy pre noty z Abletonu, ani slajdy v Presenteri.",
            ),
            (
                Readiness::Deckless,
                "Má animovaný text, ale chýba v decks.toml, takže ju nota z Abletonu nespustí.",
            ),
            (
                Readiness::Unknown,
                "Nemá animovaný text a nevie sa, či je v Presenteri.",
            ),
            (
                Readiness::Slides,
                "Nemá animovaný text, ukážu sa slajdy z Presentera.",
            ),
            (
                differs(&["a", "b"], &["c"]),
                "Animovaný text má iné slová ako slajdy, navyše: a, b, chýba: c.",
            ),
            (
                differs(&[], &["1", "2", "3", "4", "5", "6"]),
                "Animovaný text má iné slová ako slajdy, chýba: 1, 2, 3, 4, 5, 6.",
            ),
            (
                differs(&["1", "2", "3", "4", "5", "6", "7", "8"], &[]),
                "Animovaný text má iné slová ako slajdy, navyše: 1, 2, 3, 4, 5, 6 a ďalšie (2).",
            ),
            (READY, "Pripravená."),
            (
                Readiness::Ready { compared: false },
                "Pripravená, slová sa nedali porovnať s Presenterom.",
            ),
        ] {
            assert_eq!(sentence(&readiness), text);
        }
        let colours = [Readiness::Textless, Readiness::Slides, READY].map(|r| colour(&r));
        assert_eq!(colours, ["bad", "attention", "good"]);
    }

    #[test]
    fn the_list_says_what_is_wrong_with_it() {
        let known = event(vec![song(900, READY)]);
        assert_eq!(remarks(&known), Vec::<String>::new());
        let with = |change: &dyn Fn(&mut Event)| {
            let mut event = known.clone();
            change(&mut event);
            remarks(&event)
        };
        let off = with(&|event| event.state = EventState::Off);
        assert_eq!(
            off,
            [
                "V config.toml chýba adresa AbleSetu ([ableset] url). Doplnená platí po novom štarte."
            ]
        );
        let asking = with(&|event| event.state = EventState::Asking);
        assert_eq!(asking, ["Zisťuje sa v AbleSete."]);
        let empty = with(&|event| event.songs.clear());
        assert_eq!(empty, ["V AbleSete nie je zapnutá žiadna skladba akcie."]);
        let lost = |event: &mut Event| {
            (event.state, event.error) = (EventState::Lost, Some("vypnutý".into()));
        };
        let why = "AbleSet teraz nepovie, čo sa bude hrať: vypnutý";
        assert_eq!(with(&lost), [why, "Zoznam je z jeho poslednej odpovede."]);
        let nothing = with(&|event| {
            lost(event);
            event.songs.clear();
        });
        assert_eq!(nothing, [why]);
        let others = with(&|event| {
            event.slides_error = Some("vypnutý".into());
            event.words_error = Some("jedno na druhom".into());
            event.unknown = vec!["Nová".into(), "Iná".into()];
        });
        let expected = [
            "Presenter nedal všetky slajdy: vypnutý",
            "Spievané slová v Abletone teraz nesedia, platia posledné dobré. Pomôže znova spustiť \
             AbleSet: jedno na druhom",
            "V zozname sú aj položky bez čísla skladby: Nová, Iná",
        ];
        assert_eq!(others, expected);
    }
}
