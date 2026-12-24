//! The loops and drawings that a person chooses a background from.

use ws_api::prepare::{Colours, LoopFile, Loops, Pace, Shade, What};
use ws_model::Drawing;

/// What somebody looks for. Without anything it is every loop.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Search {
    /// Parts of the name, in any order.
    pub words: String,
    pub pace: Option<Pace>,
    pub shade: Option<Shade>,
}

impl Search {
    pub fn of(&self, loops: &Loops) -> Vec<LoopFile> {
        let words = self.words.to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let fits = |file: &&LoopFile| {
            let name = file.name.to_lowercase();
            words.iter().all(|word| name.contains(word))
                && (self.pace.is_none() || file.pace == self.pace)
                && (self.shade.is_none() || file.shade == self.shade)
        };
        loops.files.iter().filter(fits).cloned().collect()
    }
}

/// What a person calls a light of a background.
pub fn name(what: &What) -> &str {
    match what {
        What::File(file) => short(file),
        What::Live(name) => match Drawing::named(name) {
            Some(drawing) => drawing.label(),
            None => name,
        },
    }
}

/// Where the small picture of a drawing in these colours is.
pub fn drawn(name: &str, colours: &Colours) -> String {
    let Colours {
        light,
        second,
        letters,
    } = colours;
    let [name, light, second, letters] = [name, light, second, letters].map(encoded);
    let version = env!("CARGO_PKG_VERSION");
    format!(
        "/api/prepare/drawings/{name}?light={light}&second={second}&letters={letters}&v={version}"
    )
}

/// The file with this name, in whatever letters.
pub fn find<'a>(loops: &'a Loops, name: &str) -> Option<&'a LoopFile> {
    let name = name.to_lowercase();
    loops
        .files
        .iter()
        .find(|file| file.name.to_lowercase() == name)
}

/// Where the small picture of a loop is. `None` while there is none.
pub fn picture(file: &LoopFile) -> Option<String> {
    let version = file.version.as_ref().filter(|_| file.trouble.is_none())?;
    let name = encoded(&file.name);
    Some(format!("/api/prepare/loops/{name}?v={version}"))
}

/// A name as a part of an address.
fn encoded(name: impl AsRef<str>) -> String {
    let byte = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(byte).into(),
        _ => format!("%{byte:02X}"),
    };
    name.as_ref().bytes().map(byte).collect()
}

/// What a person calls it: without the kind of the file, its size and its pace, which those who
/// sell loops write behind the name.
pub fn short(name: &str) -> &str {
    let end = name.find(".mov").or_else(|| name.rfind('.'));
    let name = end.map_or(name, |end| &name[..end]);
    let mut short = name;
    while let Some((before, last)) = short.rsplit_once(" - ") {
        let mut words = last.split_whitespace();
        let first = words.next().unwrap_or_default().to_lowercase();
        let known = [
            "subtle", "slow", "medium", "fast", "hyper", "hd", "4k", "4k.mp4", "prores",
        ];
        let is_known = known.iter().any(|one| first.starts_with(one));
        if !is_known || before.trim().is_empty() {
            break;
        }
        short = before;
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, pace: Option<Pace>, shade: Option<Shade>) -> LoopFile {
        LoopFile {
            name: name.into(),
            pace,
            shade,
            version: Some("a1".into()),
            trouble: None,
        }
    }

    #[test]
    fn a_loop_is_found_by_words_pace_and_colour() {
        let loops = Loops {
            files: vec![
                file(
                    "Glitter Gold 02 - Slow.mov",
                    Some(Pace::Slow),
                    Some(Shade::Gold),
                ),
                file(
                    "Glitter Blue - Fast.mov",
                    Some(Pace::Fast),
                    Some(Shade::Blue),
                ),
                file("011.mov", None, None),
            ],
            ..Loops::default()
        };
        let found = |words: &str, pace, shade| {
            let search = Search {
                words: words.into(),
                pace,
                shade,
            };
            let found = search.of(&loops).into_iter();
            found.map(|file| file.name).collect::<Vec<_>>().join(", ")
        };
        let (gold, blue) = ("Glitter Gold 02 - Slow.mov", "Glitter Blue - Fast.mov");
        assert_eq!(found(" ", None, None), format!("{gold}, {blue}, 011.mov"));
        assert_eq!(found("gold GLITTER", None, None), gold);
        assert_eq!(found("glitter", Some(Pace::Fast), None), blue);
        assert_eq!(found("", None, Some(Shade::Gold)), gold);
        assert_eq!(found("gold", Some(Pace::Fast), None), "");
        assert_eq!(found("", Some(Pace::Slow), Some(Shade::Blue)), "");
        let one = find(&loops, "GLITTER blue - fast.MOV").unwrap();
        assert_eq!(one.name, blue);
        assert_eq!(find(&loops, "glitter"), None);
    }

    #[test]
    fn a_light_has_a_name_that_a_person_knows() {
        let file = What::File("Glitter Gold 02 - Slow.mov".into());
        assert_eq!(name(&file), "Glitter Gold 02");
        assert_eq!(name(&What::Live("rays".into())), "Lúče");
        assert_eq!(name(&What::Live("newer".into())), "newer");
        let colours = Colours {
            light: "#0010ff".into(),
            second: "#ff0000".into(),
            letters: "#ffffff".into(),
        };
        let address =
            "/api/prepare/drawings/rays?light=%230010ff&second=%23ff0000&letters=%23ffffff&v=";
        let drawn = drawn("rays", &colours);
        assert!(drawn.starts_with(address) && drawn.len() > address.len());
    }

    #[test]
    fn a_picture_has_an_address_when_there_is_one() {
        let mut neon = file("Neon 50% (č)-1_a.mov", None, None);
        let address = "/api/prepare/loops/Neon%2050%25%20%28%C4%8D%29-1_a.mov?v=a1";
        assert_eq!(picture(&neon).unwrap(), address);
        neon.trouble = Some("broken".into());
        assert_eq!(picture(&neon), None);
        neon = LoopFile {
            version: None,
            trouble: None,
            ..neon
        };
        assert_eq!(picture(&neon), None);
    }

    #[test]
    fn a_loop_has_a_short_name() {
        for (name, expected) in [
            (
                "Gradient Clouds 13 - Medium - HD 1080.mov",
                "Gradient Clouds 13",
            ),
            ("Neon Spin 16 - Hyper - 4K.mp4_Custom.mov", "Neon Spin 16"),
            ("Film Noise 08 - Fast - HD 1080 (2).mov", "Film Noise 08"),
            ("Retro Glow - Medium - ProRes LT.mov", "Retro Glow"),
            ("Abstract - 26722.mov", "Abstract - 26722"),
            ("011.mov", "011"),
            ("Logo.png", "Logo"),
            (" - Slow.mov", " - Slow"),
            ("no end", "no end"),
        ] {
            assert_eq!(short(name), expected, "{name}");
        }
    }
}
