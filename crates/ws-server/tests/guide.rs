//! What docs/notes.md and the configuration written by the installer say is what the program
//! reads.

use std::time::Duration;
use ws_midi::Note;
use ws_model::Track;
use ws_server::Config;
use ws_server::cues::Cue;
use ws_server::decks::Decks;
use ws_server::recording::Recording;

const GUIDE: &str = include_str!("../../../docs/notes.md");
const INSTALLER: &str = include_str!("../../../installer/WallSongs.Install.psm1");

fn examples(language: &str) -> Vec<&'static str> {
    let begin = format!("```{language}\n");
    let blocks = GUIDE.split(begin.as_str()).skip(1);
    blocks
        .map(|rest| rest.split("```").next().unwrap())
        .collect()
}

#[test]
fn the_examples_are_read() {
    let decks = Decks::parse(examples("toml")[0]).unwrap();
    assert_eq!(decks.iter().collect::<Vec<_>>(), [(6, 900), (7, 901)]);

    let [by_hand, recorded] = examples("text")[..] else {
        panic!("two examples of notes");
    };
    let cues = |text: &str| -> Vec<(u128, Option<Cue>)> {
        let notes = Recording::parse(text).unwrap().0;
        let cue = |(at, note): &(Duration, Note)| (at.as_millis(), Cue::of(note));
        notes.iter().map(cue).collect()
    };
    let main = Some(Cue::Phrase(Track::Main, 1));
    let second = Some(Cue::Phrase(Track::Second, 2));
    let song = Some(Cue::Deck(6));
    assert_eq!(cues(by_hand), [(0, song), (4_500, main), (67_500, second)]);
    assert_eq!(cues(recorded), [(0, song), (3_500, main), (3_800, None)]);
}

#[test]
fn the_table_of_the_channels_is_the_map() {
    let row = |channel: u8, note: u8| {
        let start = format!("| {channel} | ");
        let row = GUIDE.lines().find(|line| line.starts_with(&start)).unwrap();
        let plus = row.split("n + ").nth(1).unwrap();
        let digits: String = plus.chars().take_while(char::is_ascii_digit).collect();
        let number = u16::from(note) + digits.parse::<u16>().unwrap();
        if row.contains("deck") {
            Cue::Deck(number)
        } else if row.contains("main track") {
            Cue::Phrase(Track::Main, number)
        } else {
            Cue::Phrase(Track::Second, number)
        }
    };
    for channel in [12, 10, 14, 9] {
        for number in [0, 41] {
            let note = Note {
                channel,
                number,
                velocity: 100,
            };
            assert_eq!(Cue::of(&note), Some(row(channel, number)), "{note:?}");
        }
    }
}

#[test]
fn the_configuration_of_the_installer_shows_the_defaults() {
    let text = INSTALLER.split("@'").nth(1).unwrap();
    let text = text.split("'@").next().unwrap();
    // Every line that is a key or a part, without its #.
    let keys: String = text
        .lines()
        .filter_map(|line| line.strip_prefix("# "))
        .filter(|line| line.starts_with('[') || line.split(' ').nth(1) == Some("="))
        .map(|line| format!("{line}\n"))
        .collect();
    let shown: Config = toml::from_str(&keys).unwrap();
    assert!(shown.song.is_some() && shown.theme.is_some(), "{keys}");
    let sound: ws_wire::Settings = toml::from_str("device = \"\"\ninterface = \"\"").unwrap();
    let shown_sound = shown.sound.clone().unwrap();
    assert_eq!(shown_sound.channels, sound.channels);
    assert_eq!(shown_sound.rate, sound.rate);
    let defaults = Config {
        song: None,
        theme: None,
        sound: None,
        ..shown
    };
    assert_eq!(defaults, Config::default());
    let written: Config = toml::from_str(text).unwrap();
    assert_eq!(written, Config::default(), "all of it is a remark");
}
