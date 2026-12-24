//! The style of the event in the text of its file. Only the values that change are written.

use super::{Refused, remarks};
use crate::config::edit::set_written;
use std::collections::BTreeSet;
use ws_api::prepare as api;
use ws_model::{Colour, Property, Style, Theme};

/// The text of a theme with this style instead of its own.
pub fn style(text: &str, now: &api::Style) -> Result<String, Refused> {
    let read = |text: &str| Theme::from_toml(text).map_err(|e| e.to_string());
    let before = read(text)?;
    let wanted = with(&before, now)?;
    let (old, new) = (values(&before.style), values(&wanted.style));
    let mut edits = Vec::new();
    for ((key, old), (_, new)) in old.into_iter().zip(new) {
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

/// A theme with the style that the page asks for. The rest of it is not on the page.
pub fn with(theme: &Theme, now: &api::Style) -> Result<Theme, String> {
    let colour = |text: &str| Colour::try_from(text.to_string()).map_err(|e| e.to_string());
    let look = &now.look;
    let style = Style {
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
    };
    let theme = Theme {
        style,
        everywhere: now.everywhere.iter().map(|one| property(*one)).collect(),
        ..theme.clone()
    };
    theme.check().map_err(|e| e.to_string())?;
    Ok(theme)
}

/// The style of a theme for the page.
pub fn told(theme: &Theme) -> api::Style {
    let style = &theme.style;
    api::Style {
        look: api::Look {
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
        },
        everywhere: named(&theme.everywhere),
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

/// Every field of a style as it stands in a file.
fn values(style: &Style) -> [(&'static str, String); 10] {
    // The two formats write a text in the same way.
    let text = |text: &str| serde_json::Value::from(text).to_string();
    let colour = |colour: Colour| text(&colour.to_string());
    let number = |number: f32| format!("{number:?}");
    [
        ("font", text(&style.font)),
        ("weight", number(style.weight)),
        ("size", number(style.size)),
        ("capitals", style.capitals.to_string()),
        ("colour", colour(style.colour)),
        ("glow", colour(style.glow)),
        ("accent", colour(style.accent)),
        ("outline", colour(style.outline)),
        ("shadow", number(style.shadow)),
        ("shadow_colour", colour(style.shadow_colour)),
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

[area]
top = 300   # the lower part of the wall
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
            };
            assert_eq!(style_of(&style(THEME, &now).unwrap()), now, "{one:?}");
        }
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
}
