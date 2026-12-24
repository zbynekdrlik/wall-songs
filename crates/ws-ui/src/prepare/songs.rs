//! Which songs there are to work on. Those of the nearest event come first.

use std::collections::BTreeSet;
use ws_api::Readiness;
use ws_api::prepare::Songs;

/// One song in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub number: u16,
    pub title: String,
    pub readiness: Readiness,
    /// Its file can be read, so it can be opened.
    pub opens: bool,
    /// It has slides and no phrases: it can begin with those.
    pub begins: bool,
}

/// The songs of the event in its order, and the others.
pub fn lists(songs: &Songs) -> [Vec<Row>; 2] {
    let file = |number: u16| songs.files.iter().find(|file| file.number == number);
    let opens = |number, readiness: &Readiness| {
        let whole = file(number).is_some_and(|file| file.title.is_some());
        whole && !matches!(readiness, Readiness::Broken { .. })
    };
    let event = songs.event.songs.iter().map(|song| Row {
        number: song.number,
        title: song.title.clone(),
        readiness: song.readiness.clone(),
        opens: opens(song.number, &song.readiness),
        begins: song.readiness == Readiness::Slides,
    });
    let event: Vec<Row> = event.collect();
    let in_event: BTreeSet<u16> = event.iter().map(|row| row.number).collect();
    let others = songs.files.iter();
    let others = others.filter(|file| !in_event.contains(&file.number));
    let others = others.map(|file| Row {
        number: file.number,
        title: file.title.clone().unwrap_or_default(),
        readiness: file.readiness.clone(),
        opens: opens(file.number, &file.readiness),
        // The service knows the slides of the event.
        begins: false,
    });
    let others = others.collect();
    [event, others]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::File;
    use ws_api::{Event, EventSong};

    #[test]
    fn the_event_comes_first_and_only_whole_files_can_be_opened() {
        let ready = Readiness::Ready { compared: true };
        let broken = Readiness::Broken { why: "x".into() };
        let song = |number, readiness: &Readiness| EventSong {
            number,
            title: "Z AbleSetu".into(),
            bpm: None,
            readiness: readiness.clone(),
        };
        let file = |number, title: Option<&str>, readiness: &Readiness| File {
            number,
            title: title.map(String::from),
            readiness: readiness.clone(),
        };
        let songs = Songs {
            off: false,
            event: Event {
                songs: vec![
                    song(900, &ready),
                    song(54, &Readiness::Slides),
                    song(12, &broken),
                ],
                ..Event::default()
            },
            files: vec![
                file(7, Some("Zo súboru"), &broken),
                file(8, None, &Readiness::Unknown),
                file(9, Some("Zo súboru"), &ready),
                file(12, Some("Zo súboru"), &broken),
                file(900, Some("Zo súboru"), &ready),
            ],
        };
        let row = |number, title: &str, readiness: &Readiness, opens| Row {
            number,
            title: title.into(),
            readiness: readiness.clone(),
            opens,
            begins: number == 54,
        };
        let event = vec![
            row(900, "Z AbleSetu", &ready, true),
            row(54, "Z AbleSetu", &Readiness::Slides, false),
            row(12, "Z AbleSetu", &broken, false),
        ];
        let others = vec![
            row(7, "Zo súboru", &broken, false),
            row(8, "", &Readiness::Unknown, false),
            row(9, "Zo súboru", &ready, true),
        ];
        assert_eq!(lists(&songs), [event, others]);
    }
}
