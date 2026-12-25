//! The style of the event in the text of its file, and that of one song in the text of the song.
//! Only the values that change are written.

use super::{Refused, read as song_of, remarks};
use crate::config::edit::set_written;
use std::collections::BTreeSet;
use ws_api::prepare as api;
use ws_model::{Colour, Property, Song, Style, Theme, Wall};

/// The text of a theme with this style instead of its own.
pub fn style(text: &str, now: &api::Style) -> Result<String, Refused> {
    let read = |text: &str| Theme::from_toml(text).map_err(|e| e.to_string());
    let before = read(text)?;
    let wanted = with(&before, now)?;
    let (old, new) = (values(&before.style), values(&wanted.style));
    let mut edits = Vec::new();
    for ((_, key, old), (_, _, new)) in old.into_iter().zip(new) {
        if old != new {
            edits.push((Some("style"), key, Some(new)));
        }
    }
    if before.everywhere != wanted.everywhere {
        let names = wanted.everywhere.iter();
        let names: Vec<String> = names.map(|one| format!("{:?}", name(*one))).collect();
        let list = (!names.is_empty()).then(|| format!("[{}]", names.join(", ")));
        edits.push((None, "everywhere", list));
    }
    let sizes = |wall: Wall| [("width", wall.width), ("height", wall.height)];
    for ((key, old), (_, new)) in sizes(before.wall).into_iter().zip(sizes(wanted.wall)) {
        // A wall is written whole: one side alone is no size.
        if before.wall != wanted.wall && (old != new || !has_wall(text)) {
            edits.push((Some("wall"), key, Some(new.to_string())));
        }
    }
    let elsewhere = || {
        let why = "the style is written in its file in a way that can only be changed there";
        Refused::Wrong(why.into())
    };
    let mut done = text.to_string();
    for (table, key, new) in edits {
        done = set_written(&done, table, key, new)?.ok_or_else(elsewhere)?;
    }
    if read(&done)? != wanted || remarks(&done) != remarks(text) {
        return Err(elsewhere());
    }
    Ok(done)
}

/// The text of a song file with this look of the song instead of the one it has. What it takes
/// from the event is not in its file. `seen` is the look that the page began with: what nobody has
/// changed since then stays as the file has it, also when the event is another one by now.
pub fn song(
    text: &str,
    theme: &Theme,
    now: &api::OwnLook,
    seen: Option<&api::Look>,
) -> Result<String, Refused> {
    let before = song_of(text)?;
    let own: BTreeSet<Property> = now.own.iter().map(|one| property(*one)).collect();
    let (had, was) = (before.style.sets(), theme.style.with(&before.style));
    let (now, seen) = (style_of(&now.look)?, seen.map(style_of).transpose()?);
    let is_same = |one: &&Property| {
        let of = |style: &Style| style.clone().only(&[**one].into());
        seen.as_ref().is_some_and(|seen| of(seen) == of(&now))
    };
    let kept = own.intersection(&had).filter(is_same).copied().collect();
    let kept = was.clone().only(&kept);
    let wanted = theme.style.with(&now.only(&own)).with(&kept);
    let checked = Theme {
        style: wanted.clone(),
        ..theme.clone()
    };
    checked.check().map_err(|e| e.to_string())?;
    let file: toml::Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
    let written = file.get("style").and_then(toml::Value::as_table);
    let mut done = text.to_string();
    for ((of, key, old), (_, _, new)) in values(&was).into_iter().zip(values(&wanted)) {
        let is_there = written.is_some_and(|written| written.contains_key(key));
        let new = match own.contains(&of) {
            true if had.contains(&of) && old == new => continue,
            true => Some(new),
            false if is_there => None,
            false => continue,
        };
        done = set_written(&done, Some("style"), key, new)?.ok_or(Refused::Look)?;
    }
    // What the song says itself, how it looks then, and everything else in the file.
    let whole = |mut song: Song| {
        let style = std::mem::take(&mut song.style);
        (style.sets(), theme.style.with(&style), song)
    };
    let mut expected = whole(before);
    (expected.0, expected.1) = (own, wanted);
    if whole(song_of(&done)?) != expected || remarks(&done) != remarks(text) {
        return Err(Refused::Look);
    }
    Ok(done)
}

/// The look of a song for the page.
pub fn own(theme: &Theme, song: &Song) -> api::OwnLook {
    api::OwnLook {
        look: look(&theme.style.with(&song.style)),
        own: named(&song.style.sets()),
    }
}

/// A theme with the style that the page asks for. The rest of it is not on the page.
pub fn with(theme: &Theme, now: &api::Style) -> Result<Theme, String> {
    let theme = Theme {
        style: style_of(&now.look)?,
        everywhere: now.everywhere.iter().map(|one| property(*one)).collect(),
        wall: Wall {
            width: now.wall.width,
            height: now.wall.height,
        },
        ..theme.clone()
    };
    theme.check().map_err(|e| e.to_string())?;
    Ok(theme)
}

fn style_of(look: &api::Look) -> Result<Style, String> {
    let colour = |text: &str| Colour::try_from(text.to_string()).map_err(|e| e.to_string());
    Ok(Style {
        font: look.font.clone(),
        weight: look.weight,
        size: look.size,
        capitals: look.capitals,
        colour: colour(&look.colour)?,
        glow: colour(&look.glow)?,
        accent: colour(&look.accent)?,
        outline: colour(&look.outline)?,
        shadow: look.shadow,
        shadow_colour: colour(&look.shadow_colour)?,
    })
}

/// The style of a theme for the page.
pub fn told(theme: &Theme) -> api::Style {
    api::Style {
        look: look(&theme.style),
        everywhere: named(&theme.everywhere),
        wall: api::Wall {
            width: theme.wall.width,
            height: theme.wall.height,
        },
    }
}

/// Whether the file says the size of the wall itself.
fn has_wall(text: &str) -> bool {
    text.parse::<toml::Table>()
        .is_ok_and(|file| file.contains_key("wall"))
}

fn look(style: &Style) -> api::Look {
    api::Look {
        font: style.font.clone(),
        weight: style.weight,
        size: style.size,
        capitals: style.capitals,
        colour: style.colour.to_string(),
        glow: style.glow.to_string(),
        accent: style.accent.to_string(),
        outline: style.outline.to_string(),
        shadow: style.shadow,
        shadow_colour: style.shadow_colour.to_string(),
    }
}

pub fn named(properties: &BTreeSet<Property>) -> BTreeSet<api::Property> {
    let named = properties.iter().map(|property| match property {
        Property::Font => api::Property::Font,
        Property::Size => api::Property::Size,
        Property::Capitals => api::Property::Capitals,
        Property::Colour => api::Property::Colour,
        Property::Glow => api::Property::Glow,
        Property::Accent => api::Property::Accent,
        Property::Outline => api::Property::Outline,
        Property::Shadow => api::Property::Shadow,
    });
    named.collect()
}

fn property(named: api::Property) -> Property {
    match named {
        api::Property::Font => Property::Font,
        api::Property::Size => Property::Size,
        api::Property::Capitals => Property::Capitals,
        api::Property::Colour => Property::Colour,
        api::Property::Glow => Property::Glow,
        api::Property::Accent => Property::Accent,
        api::Property::Outline => Property::Outline,
        api::Property::Shadow => Property::Shadow,
    }
}

/// As the file names it.
fn name(property: Property) -> &'static str {
    match property {
        Property::Font => "font",
        Property::Size => "size",
        Property::Capitals => "capitals",
        Property::Colour => "colour",
        Property::Glow => "glow",
        Property::Accent => "accent",
        Property::Outline => "outline",
        Property::Shadow => "shadow",
    }
}

/// Every field of a style as it stands in a file, and what it belongs to.
fn values(style: &Style) -> [(Property, &'static str, String); 10] {
    // The two formats write a text in the same way.
    let text = |text: &str| serde_json::Value::from(text).to_string();
    let colour = |colour: Colour| text(&colour.to_string());
    let number = |number: f32| format!("{number:?}");
    [
        (Property::Font, "font", text(&style.font)),
        (Property::Font, "weight", number(style.weight)),
        (Property::Size, "size", number(style.size)),
        (Property::Capitals, "capitals", style.capitals.to_string()),
        (Property::Colour, "colour", colour(style.colour)),
        (Property::Glow, "glow", colour(style.glow)),
        (Property::Accent, "accent", colour(style.accent)),
        (Property::Outline, "outline", colour(style.outline)),
        (Property::Shadow, "shadow", number(style.shadow)),
        (
            Property::Shadow,
            "shadow_colour",
            colour(style.shadow_colour),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::SAMPLE_THEME;

    const THEME: &str = r##"# For Christmas.
name = "Vianoce"   # every year

[style]
font = "Anton"   # the thick one
weight = 400
size = 1
capitals = true
colour = "#FFF4DC"
glow = "#ff9a2e"

[wall]   # the one in the hall
width = 2560
height = 380   # low
"##;

    fn style_of(text: &str) -> api::Style {
        told(&Theme::from_toml(text).unwrap())
    }

    #[test]
    fn the_same_style_changes_nothing() {
        for text in [THEME, SAMPLE_THEME] {
            assert_eq!(style(text, &style_of(text)).unwrap(), text);
        }
    }

    #[test]
    fn only_what_is_different_is_written() {
        let mut now = style_of(THEME);
        now.look.font = "Big Shoulders".into();
        now.look.weight = 700.0;
        now.look.shadow = 0.35;
        now.everywhere = [api::Property::Font, api::Property::Shadow].into();
        let written = style(THEME, &now).unwrap();
        let expected = THEME
            .replace("\"Anton\"", "\"Big Shoulders\"")
            .replace("weight = 400", "weight = 700.0")
            .replace(
                "glow = \"#ff9a2e\"\n",
                "glow = \"#ff9a2e\"\nshadow = 0.35\n",
            )
            .replace(
                "# every year\n",
                "# every year\neverywhere = [\"font\", \"shadow\"]\n",
            );
        assert_eq!(written, expected);
        assert_eq!(style_of(&written), now);
        now.everywhere.clear();
        let free = style(&written, &now).unwrap();
        assert_eq!(
            free,
            written.replace("everywhere = [\"font\", \"shadow\"]\n", "")
        );
    }

    #[test]
    fn every_value_and_every_name_finds_its_way() {
        let look = api::Look {
            font: "Písmo \"A\"".into(),
            weight: 900.0,
            size: 0.8,
            capitals: false,
            colour: "#010203".into(),
            glow: "#040506".into(),
            accent: "#070809".into(),
            outline: "#0a0b0c".into(),
            shadow: 1.0,
            shadow_colour: "#0d0e0f".into(),
        };
        let all = [
            api::Property::Font,
            api::Property::Size,
            api::Property::Capitals,
            api::Property::Colour,
            api::Property::Glow,
            api::Property::Accent,
            api::Property::Outline,
            api::Property::Shadow,
        ];
        for one in all {
            let now = api::Style {
                look: look.clone(),
                everywhere: [one].into(),
                ..style_of(THEME)
            };
            assert_eq!(style_of(&style(THEME, &now).unwrap()), now, "{one:?}");
        }
    }

    #[test]
    fn the_size_of_the_wall_is_written_where_it_stands() {
        let wall = |width, height| api::Wall { width, height };
        let with = |text: &str, wall| api::Style {
            wall,
            ..style_of(text)
        };
        assert_eq!(style_of(THEME).wall, wall(2560, 380));
        let higher = style(THEME, &with(THEME, wall(2560, 720))).unwrap();
        assert_eq!(
            higher,
            THEME.replace("height = 380   # low", "height = 720   # low")
        );
        // A file that does not say it yet gets both sides, also when one is the usual one.
        let bare = &THEME[..THEME.find("[wall]").unwrap()];
        assert_eq!(style_of(bare).wall, wall(1920, 1080));
        for new in [wall(2560, 380), wall(1920, 285), wall(3840, 1080)] {
            let written = style(bare, &with(bare, new)).unwrap();
            assert!(written.starts_with(bare), "{written}");
            assert_eq!(style_of(&written), with(bare, new), "{written}");
        }
        let Err(Refused::Wrong(why)) = style(THEME, &with(THEME, wall(2560, 0))) else {
            panic!("it was taken")
        };
        assert!(why.contains("2560 x 0"), "{why}");
    }

    #[test]
    fn what_is_no_style_is_refused() {
        let refused = |change: fn(&mut api::Look)| {
            let mut now = style_of(THEME);
            change(&mut now.look);
            let Err(Refused::Wrong(why)) = style(THEME, &now) else {
                panic!("it was taken")
            };
            why
        };
        assert!(refused(|look| look.glow = "red".into()).contains("\"red\""));
        assert!(refused(|look| look.size = 0.0).starts_with("`size`"));
        assert!(refused(|look| look.shadow = f32::NAN).starts_with("`shadow`"));
    }

    const SONG: &str = r##"# The one with the bells.
number = 900
title = "Koleda"
bpm = 90

[style]   # as on the poster
font = "Big Shoulders"
colour = "#0000FF"   # the night
shadow = 0.5

[[main]]
number = 1
text = "Radujme sa!"
lock = { glow = "#00ff00" }
"##;

    /// The look of the song after a change on the page, and its file with it.
    fn changed(text: &str, change: impl FnOnce(&mut api::OwnLook)) -> Result<String, Refused> {
        let theme = Theme::from_toml(THEME).unwrap();
        let mut now = own(&theme, &song_of(text).unwrap());
        change(&mut now);
        let written = song(text, &theme, &now, None)?;
        let after = own(&theme, &song_of(&written).unwrap());
        assert_eq!(after, now, "the page reads back what it has sent");
        Ok(written)
    }

    #[test]
    fn a_song_says_only_what_it_has_of_its_own() {
        let theme = Theme::from_toml(THEME).unwrap();
        let look = own(&theme, &song_of(SONG).unwrap());
        let expected = [
            api::Property::Font,
            api::Property::Colour,
            api::Property::Shadow,
        ];
        assert_eq!(look.own, expected.into());
        let told = (&*look.look.font, &*look.look.colour, look.look.shadow);
        assert_eq!(told, ("Big Shoulders", "#0000ff", 0.5));
        assert_eq!(look.look.glow, "#ff9a2e", "from the event");
        assert_eq!(changed(SONG, |_| {}).unwrap(), SONG);
    }

    #[test]
    fn the_look_of_a_song_is_changed_value_by_value() {
        let written = changed(SONG, |now| {
            now.look.colour = "#ffffff".into();
            now.look.shadow = 0.25;
            // It was that of the event.
            now.look.size = 1.2;
            now.own.insert(api::Property::Size);
        });
        let expected = SONG
            .replace("\"#0000FF\"", "\"#ffffff\"")
            .replace("shadow = 0.5\n", "shadow = 0.25\nsize = 1.2\n");
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn a_song_takes_something_of_the_event_as_its_own() {
        // The same values today, but the song keeps them when the event changes.
        let written = changed(SONG, |now| {
            now.own.insert(api::Property::Glow);
        });
        let expected = SONG.replace("shadow = 0.5\n", "shadow = 0.5\nglow = \"#ff9a2e\"\n");
        assert_eq!(written.unwrap(), expected);
    }

    #[test]
    fn a_song_gives_a_property_back_to_the_event() {
        let written = changed(SONG, |now| {
            now.own.remove(&api::Property::Font);
            (now.look.font, now.look.weight) = ("Anton".into(), 400.0);
        });
        let expected = SONG.replace("font = \"Big Shoulders\"\n", "");
        assert_eq!(written.unwrap(), expected);
        // What it says of the event does not matter: the event is not in this file.
        let theme = Theme::from_toml(THEME).unwrap();
        let mut now = own(&theme, &song_of(SONG).unwrap());
        now.look.glow = "#123456".into();
        assert_eq!(song(SONG, &theme, &now, None).unwrap(), SONG);
    }

    #[test]
    fn what_nobody_has_changed_is_not_taken_from_an_event_of_before() {
        let mut theme = Theme::from_toml(THEME).unwrap();
        let page = own(&theme, &song_of(SONG).unwrap());
        // Somebody makes the letters of the event fatter while the page of the song is open.
        theme.style.weight = 700.0;
        let mut now = page.clone();
        now.look.shadow = 0.25;
        let written = song(SONG, &theme, &now, Some(&page.look)).unwrap();
        assert_eq!(written, SONG.replace("shadow = 0.5", "shadow = 0.25"));
        // Whoever chooses a font chooses its weight as well.
        now.look.font = "Bevan".into();
        let written = song(SONG, &theme, &now, Some(&page.look)).unwrap();
        let after = own(&theme, &song_of(&written).unwrap()).look;
        assert_eq!((&*after.font, after.weight), ("Bevan", 400.0));
    }

    #[test]
    fn a_song_without_a_style_gets_one_and_can_lose_it_again() {
        let plain = SONG.replace("\nlock = { glow = \"#00ff00\" }", "");
        let (head, rest) = plain.split_at(plain.find("[style]").unwrap());
        let plain = head.to_string() + &rest[rest.find("[[main]]").unwrap()..];
        let written = changed(&plain, |now| {
            now.look.capitals = false;
            now.own.insert(api::Property::Capitals);
        });
        let written = written.unwrap();
        assert_eq!(written, plain.clone() + "\n[style]\ncapitals = false\n");
        let back = changed(&written, |now| {
            now.own.clear();
            now.look.capitals = true;
        });
        let theme = Theme::from_toml(THEME).unwrap();
        let back = song_of(&back.unwrap()).unwrap();
        assert_eq!(own(&theme, &back).own, [].into());
        assert_eq!(back, song_of(&plain).unwrap());
    }

    #[test]
    fn a_look_that_is_none_is_refused() {
        let refused = |change: fn(&mut api::OwnLook)| {
            let Err(Refused::Wrong(why)) = changed(SONG, change) else {
                panic!("it was taken")
            };
            why
        };
        assert!(refused(|now| now.look.colour = "red".into()).contains("\"red\""));
        assert!(refused(|now| now.look.shadow = 2.0).starts_with("`shadow`"));
    }

    #[test]
    fn a_style_in_a_way_of_its_own_is_left_to_its_file() {
        let braces = SONG.replace("[style]   # as on the poster\nfont = \"Big Shoulders\"\ncolour = \"#0000FF\"   # the night\nshadow = 0.5\n", "style = { colour = \"#0000FF\" }\n");
        let white = |now: &mut api::OwnLook| now.look.colour = "#ffffff".into();
        let written = changed(&braces, white).unwrap();
        assert_eq!(written, braces.replace("#0000FF", "#ffffff"));
        // Here a remark would go with what it is about.
        let told = "style = { font = \"Bevan\" # as on the poster\n , colour";
        let braces = braces.replace("style = { colour", told);
        let written = changed(&braces, |now| {
            now.own.remove(&api::Property::Font);
            (now.look.font, now.look.weight) = ("Anton".into(), 400.0);
        });
        assert_eq!(written, Err(Refused::Look));
    }
}
