//! What docs/songs.md says is what the program reads.

use ws_model::{Calm, Property, Song, Theme};

const GUIDE: &str = include_str!("../../../docs/songs.md");
const THEME: &str = include_str!("../../../assets/sample/theme.toml");

/// A song that can be shown: it is read, and all of its motions are known.
fn check(song: &str) -> Result<(), String> {
    let song = Song::from_toml(song).map_err(|e| e.to_string())?;
    let theme = Theme::from_toml(THEME).unwrap();
    let parts = (0..song.part.len()).map(Some);
    for part in [None].into_iter().chain(parts) {
        song.moves(&theme, part).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn every_example_can_be_read() {
    let examples: Vec<&str> = GUIDE
        .split("```toml\n")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    let (held, examples): (Vec<&str>, Vec<&str>) = examples
        .iter()
        .partition(|text| text.contains("\neverywhere = "));
    let (themes, songs): (Vec<&str>, Vec<&str>) =
        examples.iter().partition(|text| text.starts_with("[wall]"));
    let (calm, songs): (Vec<&str>, Vec<&str>) =
        songs.iter().partition(|text| text.starts_with("[calm]"));
    let count = (songs.len(), themes.len(), held.len(), calm.len());
    assert_eq!(count, (8, 1, 1, 1));
    for example in held {
        // The style itself is not in the example.
        let style = &THEME[THEME.find("[style]").unwrap()..];
        let theme = Theme::from_toml(&format!("{example}\n{style}"));
        let expected = [Property::Font, Property::Colour];
        assert_eq!(theme.unwrap().everywhere, expected.into(), "{example}");
    }
    for example in songs {
        assert_eq!(check(example), Ok(()), "{example}");
    }
    for example in themes {
        let theme = Theme::from_toml(&format!("{THEME}\n{example}"));
        assert_eq!(theme.unwrap().wall.height, 380, "{example}");
    }
    for example in calm {
        let theme = Theme::from_toml(&format!("{THEME}\n{example}"));
        // The guide says that these are the values without the lines.
        assert_eq!(theme.unwrap().calm, Calm::default(), "{example}");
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
