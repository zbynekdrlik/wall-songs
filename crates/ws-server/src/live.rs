//! The page `/live`: what the operator sees of the song that is on, and what a tap there means.
//! The taps go through the same queue as the notes ([`crate::notes`]).

use crate::VERSION;
use crate::choices::Choose;
use crate::cues::{Cues, Want};
use crate::input;
use crate::library::Index;
use crate::texts::key_of;
use std::sync::Arc;
use ws_api::{Line, Live, Place, Tap};
use ws_model::{Song, Track, Wall};
use ws_rig::presenter::{Presentation, Slide};

/// What the page shows, with what the taps need besides.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub live: Live,
    /// What the wall shows of the picture.
    pub wall: Wall,
    /// Whose slides the lines are.
    presentation: Option<Arc<Presentation>>,
}

/// Before the engine draws.
impl Default for Shown {
    fn default() -> Shown {
        Shown {
            live: Live {
                version: VERSION.into(),
                ..Live::default()
            },
            wall: Wall::default(),
            presentation: None,
        }
    }
}

/// `song` is the wanted one once it is there, and `why` says why it is not. `on` are its phrases
/// that are on the picture, by track.
pub fn shown(
    cues: &Cues,
    index: &Index,
    want: &Want,
    song: Option<&Song>,
    why: Option<&str>,
    on: [Option<usize>; 2],
) -> Shown {
    let mut live = Live {
        source: cues.source(index),
        hidden: cues.hidden(),
        black: cues.black(),
        types: index.types.clone(),
        kind: Some(index.usual.0.clone()),
        chosen_by: index.usual.1,
        theme: index.theme.to_string(),
        problem: why.map(String::from),
        wall: [index.wall.width, index.wall.height],
        ..Shown::default().live
    };
    let mut presentation = None;
    let title = song.map(|song| format!("{} {}", song.number, song.title));
    let number = match want {
        Want::Phrases(number) => {
            live.song = Some(number.to_string());
            live.title = title.or_else(|| live.song.clone());
            if let Some(song) = song {
                phrases(&mut live, song, cues.phrase(), on);
            }
            Some(*number)
        }
        Want::Text { id, number } => {
            let text = index.text(want).map(|(_, text)| text);
            let key = text.map(|text| key_of(&text.presentation));
            let named = || number.map(|n| n.to_string()).or_else(|| id.clone());
            live.song = key.or_else(named);
            live.title = text.map(|text| text.presentation.name.clone());
            live.title = live.title.or(title).or_else(|| live.song.clone());
            if let Some(text) = text {
                (live.kind, live.chosen_by) = (text.kind.clone(), text.chosen_by);
                slides(&mut live, &text.presentation, cues.slide(), on[0].is_some());
                presentation = Some(text.presentation.clone());
            }
            *number
        }
        // The one that plays by itself is only there until the first note: nothing to tap.
        Want::Alone => {
            live.title = title;
            None
        }
        Want::Unknown | Want::Deck(_) => None,
    };
    live.both = number.is_some_and(|number| {
        let mut texts = index.texts.values();
        index.has_phrases(number) && texts.any(|t| t.presentation.number == Some(number))
    });
    Shown {
        live,
        wall: index.wall,
        presentation,
    }
}

/// Both tracks in one list, by the numbers: that is how their notes stand in Ableton.
fn phrases(live: &mut Live, song: &Song, asked: Option<(Track, u16)>, on: [Option<usize>; 2]) {
    let place = |track: Track, i: usize| (song.track(track)[i].number, track as usize);
    let mut all: Vec<_> = Track::ALL
        .into_iter()
        .flat_map(|track| (0..song.track(track).len()).map(move |i| (track, i)))
        .collect();
    all.sort_by_key(|(track, i)| place(*track, *i));
    let is_on = |(track, i): &(Track, usize)| on[*track as usize] == Some(*i);
    live.on = (0..all.len()).filter(|i| is_on(&all[*i])).collect();
    // The one asked for last can be missing in the song; there is still a next one.
    let asked = asked.map(|(track, number)| (number, track as usize));
    live.next = all
        .iter()
        .position(|(track, i)| Some(place(*track, *i)) > asked);
    let line = |(track, i): (Track, usize)| {
        let phrase = &song.track(track)[i];
        let place = match track {
            Track::Main => Place::Main(phrase.number),
            Track::Second => Place::Second(phrase.number),
        };
        let text = phrase.text.clone();
        Line { place, text }
    };
    live.lines = all.into_iter().map(line).collect();
}

/// All the slides, also those that repeat and the empty ones: the operator knows the order.
fn slides(live: &mut Live, presentation: &Presentation, asked: Option<&Slide>, on: bool) {
    let asked = asked.filter(|slide| slide.presentation.as_ref() == Some(&presentation.id));
    let asked = asked.and_then(|slide| {
        let mut pages = presentation.pages.iter();
        let by_id = pages.position(|page| Some(&page.id) == slide.id.as_ref());
        by_id.or_else(|| {
            let mut pages = presentation.pages.iter();
            pages.position(|page| !slide.text.is_empty() && page.text == slide.text)
        })
    });
    let line = |page: &ws_rig::presenter::Page| Line {
        place: Place::Slide(page.id.clone()),
        text: page.text.clone(),
    };
    live.lines = presentation.pages.iter().map(line).collect();
    live.on = asked.filter(|_| on).into_iter().collect();
    let next = asked.map_or(0, |asked| asked + 1);
    live.next = (next < live.lines.len()).then_some(next);
}

/// What a tap asks for. It is refused when what was tapped is not there any more: another song
/// can come between the look and the tap.
pub fn meaning(tap: Tap, shown: &Shown) -> Result<input::Tap, String> {
    let Shown {
        live, presentation, ..
    } = shown;
    let same = |song: &String| match live.song.as_ref() == Some(song) {
        true => Ok(()),
        false => Err(format!("the song {song} is not on any more")),
    };
    Ok(match tap {
        Tap::Line { song, place } => {
            same(&song)?;
            let gone = || format!("{place:?} is not in the song {song}");
            if !live.lines.iter().any(|line| line.place == place) {
                return Err(gone());
            }
            match &place {
                Place::Main(number) => input::Tap::Phrase(Track::Main, *number),
                Place::Second(number) => input::Tap::Phrase(Track::Second, *number),
                Place::Slide(id) => {
                    let presentation = presentation.as_ref().ok_or_else(gone)?;
                    let mut pages = presentation.pages.iter();
                    let page = pages.find(|page| page.id == *id).ok_or_else(gone)?;
                    input::Tap::Slide(Slide {
                        presentation: Some(presentation.id.clone()),
                        library: presentation.library.clone(),
                        number: presentation.number,
                        id: Some(page.id.clone()),
                        text: page.text.clone(),
                    })
                }
            }
        }
        Tap::Source { song, source } => {
            same(&song)?;
            if !live.both {
                return Err(format!("the song {song} has only one text"));
            }
            input::Tap::Source(source)
        }
        Tap::Hide(hide) => input::Tap::Hide(hide),
        Tap::Black(black) => input::Tap::Black(black),
        Tap::Type { song, name } => {
            if let Some(name) = name.as_ref().filter(|name| !live.types.contains(name)) {
                return Err(format!("there is no type {name}"));
            }
            input::Tap::Type(Choose { song, name })
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::Decks;
    use crate::input::{Arrived, Input};
    use crate::library::{InFile, InPresenter, Key};
    use std::time::Instant;
    use ws_api::{ChosenBy, Source};
    use ws_rig::presenter::Page;

    const SONG: &str = r#"
        number = 900
        title = "Koleda"
        bpm = 120
        [[main]]
        number = 1
        text = "Narodil sa"
        [[main]]
        number = 4
        text = "Radujme sa!"
        [[second]]
        number = 1
        text = "Haj"
        [[second]]
        number = 2
        text = "haj, haj"
    "#;

    fn presentation(id: &str, number: Option<u16>) -> (String, InPresenter) {
        let page = |(i, text): (usize, &&str)| Page {
            id: format!("{id}-{i}"),
            text: text.to_string(),
        };
        let texts = ["", "Nesiem vám noviny", "Radujme sa!", "Radujme sa!"];
        let presentation = Arc::new(Presentation {
            id: id.into(),
            name: format!("{id} name"),
            library: Some("library".into()),
            number,
            pages: texts.iter().enumerate().map(page).collect(),
        });
        let text = InPresenter {
            presentation,
            kind: Some("Silno".into()),
            chosen_by: ChosenBy::Song,
        };
        (id.into(), text)
    }

    /// Deck 6 is a song with phrases and slides, 163 has only slides.
    fn index() -> Index {
        let key = Key::File("songs/900.toml".into());
        let has_phrases = true;
        Index {
            decks: Decks::parse("6 = 900\n5 = 163").unwrap(),
            songs: [(
                900,
                InFile {
                    key,
                    has_phrases,
                    backgrounds: Arc::default(),
                    course: Arc::default(),
                    colours: ws_model::Colours::default(),
                },
            )]
            .into(),
            texts: [
                presentation("nine", Some(900)),
                presentation("one", Some(163)),
                presentation("foreign", None),
            ]
            .into(),
            theme: "a theme".into(),
            types: vec!["Pokojne".into(), "Silno".into()],
            usual: ("Pokojne".into(), ChosenBy::All),
            ..Index::default()
        }
    }

    /// What the page shows after these; `on` are the positions of the phrases that are on.
    fn after(inputs: &[Input], on: [Option<usize>; 2]) -> Shown {
        let (mut cues, now, index) = (Cues::default(), Instant::now(), index());
        for input in inputs.iter().cloned() {
            cues.push(Arrived { at: now, input });
        }
        cues.advance(now, &index);
        let want = cues.want(&index);
        let song = Song::from_toml(SONG).unwrap();
        let song = matches!(want, Want::Phrases(_)).then_some(&song);
        shown(&cues, &index, &want, song, Some("why"), on)
    }

    fn deck(number: u16) -> Input {
        Input::Note(crate::cues::Cue::Deck(number).note().unwrap())
    }

    fn phrase(track: Track, number: u16) -> Input {
        Input::Tap(input::Tap::Phrase(track, number))
    }

    fn slide(id: &str, page: usize) -> Input {
        let (_, text) = presentation(id, None);
        let page = &text.presentation.pages[page];
        Input::Slide(Slide {
            presentation: Some(id.into()),
            id: Some(page.id.clone()),
            text: page.text.clone(),
            ..Slide::default()
        })
    }

    #[test]
    fn nothing_can_be_tapped_before_a_song_is_on() {
        let shown = after(&[], [None, None]);
        let live = &shown.live;
        assert_eq!((&live.song, &live.source, live.both), (&None, &None, false));
        assert!(live.lines.is_empty() && live.next.is_none());
        assert_eq!(live.version, VERSION);
        assert_eq!(live.problem.as_deref(), Some("why"));
        assert!(!live.hidden);
        let off = after(&[Input::Tap(input::Tap::Hide(true))], [None, None]);
        assert!(off.live.hidden);
        // The types can be chosen for all songs at any time.
        assert_eq!(live.types, ["Pokojne", "Silno"]);
        let kind = (live.kind.as_deref(), live.chosen_by);
        assert_eq!(kind, (Some("Pokojne"), ChosenBy::All));
        assert_eq!(live.theme, "a theme");
        let song = "900".to_string();
        let place = Place::Main(1);
        assert!(meaning(Tap::Line { song, place }, &shown).is_err());
    }

    #[test]
    fn the_phrases_of_both_tracks_are_one_list() {
        let shown = after(&[deck(6)], [None, None]);
        let live = &shown.live;
        assert_eq!(live.song.as_deref(), Some("900"));
        assert_eq!(live.title.as_deref(), Some("900 Koleda"));
        assert_eq!((live.source, live.both), (Some(Source::Notes), true));
        let lines: Vec<_> = live
            .lines
            .iter()
            .map(|line| (line.place.clone(), &*line.text))
            .collect();
        let expected = [
            (Place::Main(1), "Narodil sa"),
            (Place::Second(1), "Haj"),
            (Place::Second(2), "haj, haj"),
            (Place::Main(4), "Radujme sa!"),
        ];
        assert_eq!(lines, expected);
        assert_eq!((&live.on[..], live.next), (&[][..], Some(0)));
        let next = |asked, on| {
            let live = after(&[deck(6), asked], on).live;
            (live.on, live.next)
        };
        use Track::{Main, Second};
        assert_eq!(next(phrase(Main, 1), [Some(0), None]), (vec![0], Some(1)));
        assert_eq!(
            next(phrase(Second, 2), [Some(0), Some(1)]),
            (vec![0, 2], Some(3))
        );
        assert_eq!(next(phrase(Main, 4), [Some(1), None]), (vec![3], None));
        // A phrase that the song does not have.
        assert_eq!(next(phrase(Main, 3), [None, None]), (vec![], Some(3)));
    }

    #[test]
    fn the_slides_are_all_there_with_the_one_that_is_on() {
        let live = |inputs: &[Input], on| after(inputs, [on, None]).live;
        let before = live(&[deck(5)], None);
        assert_eq!(before.song.as_deref(), Some("163"));
        assert_eq!(before.title.as_deref(), Some("one name"));
        assert_eq!(before.source, Some(Source::Presenter));
        assert!(!before.both);
        let kind = (before.kind.as_deref(), before.chosen_by);
        assert_eq!(kind, (Some("Silno"), ChosenBy::Song));
        let texts: Vec<_> = before.lines.iter().map(|line| &*line.text).collect();
        let expected = ["", "Nesiem vám noviny", "Radujme sa!", "Radujme sa!"];
        assert_eq!(texts, expected);
        assert_eq!((before.on, before.next), (vec![], Some(0)));
        // The third and the fourth have the same text; Presenter says which one it is.
        let third = live(&[deck(5), slide("one", 2)], Some(1));
        assert_eq!((third.on, third.next), (vec![2], Some(3)));
        let last = live(&[deck(5), slide("one", 3)], Some(1));
        assert_eq!((last.on, last.next), (vec![3], None));
        // After a restart only its text is known; then it is the first one with it.
        let recorded = |text: &str| {
            let slide = Slide {
                presentation: Some("one".into()),
                text: text.into(),
                ..Slide::default()
            };
            live(&[deck(5), Input::Slide(slide)], Some(1))
        };
        let by_text = recorded("Radujme sa!");
        assert_eq!((by_text.on, by_text.next), (vec![2], Some(3)));
        let empty = recorded("");
        assert_eq!((empty.on, empty.next), (vec![], Some(0)), "any empty one");
        // The text is turned off: nothing is on, but the place in the song is known.
        let off = live(&[deck(5), slide("one", 1)], None);
        assert_eq!((off.on, off.next), (vec![], Some(2)));
        // A song that is not one of the band goes by its id.
        let foreign = live(&[slide("foreign", 1)], Some(0));
        assert_eq!(foreign.song.as_deref(), Some("foreign"));
        assert_eq!((foreign.on, foreign.next), (vec![1], Some(2)));
    }

    #[test]
    fn a_tap_means_what_is_on_the_page() {
        let line = |song: &str, place| Tap::Line {
            song: song.into(),
            place,
        };
        let notes = after(&[deck(6)], [None, None]);
        for (tap, expected) in [
            (line("900", Place::Main(4)), phrase(Track::Main, 4)),
            (line("900", Place::Second(2)), phrase(Track::Second, 2)),
        ] {
            assert_eq!(meaning(tap, &notes).map(Input::Tap), Ok(expected));
        }
        let slides = after(&[deck(5)], [None, None]);
        let tapped = meaning(line("163", Place::Slide("one-1".into())), &slides);
        let expected = Slide {
            presentation: Some("one".into()),
            library: Some("library".into()),
            number: Some(163),
            id: Some("one-1".into()),
            text: "Nesiem vám noviny".into(),
        };
        assert_eq!(tapped, Ok(input::Tap::Slide(expected)));
        let source = |song: &str| Tap::Source {
            song: song.into(),
            source: Source::Presenter,
        };
        let changed = Ok(input::Tap::Source(Source::Presenter));
        assert_eq!(meaning(source("900"), &notes), changed);
        let kind = |name: &str| Tap::Type {
            song: None,
            name: Some(name.into()),
        };
        let choose = Choose {
            song: None,
            name: Some("Silno".into()),
        };
        let chosen = Ok(input::Tap::Type(choose));
        assert_eq!(meaning(kind("Silno"), &notes), chosen);

        // What is not there cannot be tapped.
        for (tap, shown) in [
            (line("163", Place::Main(4)), &notes),
            (line("900", Place::Main(2)), &notes),
            (line("900", Place::Slide("nine-1".into())), &notes),
            (line("163", Place::Slide("nine-1".into())), &slides),
            (source("163"), &slides),
            (source("900"), &slides),
            (kind("Ohnivo"), &notes),
        ] {
            assert!(meaning(tap.clone(), shown).is_err(), "{tap:?}");
        }
    }
}
