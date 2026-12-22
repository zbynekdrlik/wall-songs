//! What docs/songs.md says is what the program reads.

use ws_model::{Song, Theme};

const GUIDE: &str = include_str!("../../../docs/songs.md");
const THEME: &str = include_str!("../../../assets/sample/theme.toml");

/// A song that can be shown: it is read, and all of its motions are known.
fn check(song: &str) -> Result<(), String> {
    let song = Song::from_toml(song).map_err(|e| e.to_string())?;
    let moves = song.moves(&Theme::from_toml(THEME).unwrap());
    moves.map(drop).map_err(|e| e.to_string())
}

#[test]
fn every_example_is_a_song() {
    let examples: Vec<&str> = GUIDE
        .split("```toml\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert_eq!(examples.len(), 3);
    for example in examples {
        assert_eq!(check(example), Ok(()), "{example}");
    }
}

#[test]
fn every_property_in_the_tables_can_be_set() {
    let start = GUIDE.find("## What a lane can set").unwrap();
    let rows = GUIDE[start..]
        .lines()
        .filter(|line| line.starts_with("| `"));
    let names: Vec<&str> = rows
        .filter_map(|row| row.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .collect();
    assert_eq!(names.len(), 23, "{names:?}");
    let song = |name: &str| {
        format!(
            "number = 1\ntitle = \"x\"\nbpm = 90\n[[main]]\nnumber = 1\ntext = \"A B\"\n\
             [[main.words]]\nset = \"{name}\"\nkeys = [{{ beat = 0, to = 1 }}]"
        )
    };
    for name in names {
        assert_eq!(check(&song(name)), Ok(()), "{name}");
    }
    assert!(check(&song("size")).is_err(), "not everything can be set");
}

#[test]
fn every_part_of_the_sound_in_the_table_can_be_followed() {
    let start = GUIDE.find("| `sound` |").unwrap();
    let table = GUIDE[start..].lines().skip(2);
    let rows = table.take_while(|line| line.starts_with("| `"));
    let names: Vec<&str> = rows
        .filter_map(|row| row.split('|').nth(1))
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .collect();
    assert_eq!(names, ["low", "mid", "high", "level", "kick", "snare"]);
    let song = |name: &str| {
        format!(
            "number = 1\ntitle = \"x\"\nbpm = 90\n[[main]]\nnumber = 1\ntext = \"A B\"\n\
             [[main.whole]]\nset = \"glow\"\nsound = \"{name}\"\nquiet = 0\nloud = 1"
        )
    };
    for name in names {
        assert_eq!(check(&song(name)), Ok(()), "{name}");
    }
    assert!(check(&song("drum")).is_err(), "not everything can be heard");
}
