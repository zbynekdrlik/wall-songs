//! The name of a loop as the page and an AI say it.

/// What a person calls a loop: without the kind of the file, its size and its pace, which those who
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
