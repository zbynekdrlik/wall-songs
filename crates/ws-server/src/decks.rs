//! The table that says which song is in which deck of Arena: Ableton's notes know only decks.

use std::collections::BTreeMap;

/// Deck -> song number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decks(BTreeMap<u16, u16>);

impl Decks {
    pub const FILE: &str = "decks.toml";

    /// One line a deck: `6 = 900`.
    pub fn parse(text: &str) -> Result<Decks, String> {
        let table: BTreeMap<String, u16> = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut decks = BTreeMap::new();
        for (deck, song) in table {
            let number = deck
                .parse()
                .map_err(|_| format!("{deck:?} is not a deck"))?;
            if decks.insert(number, song).is_some() {
                return Err(format!("deck {number} is there twice"));
            }
        }
        Ok(Decks(decks))
    }

    /// Every deck with its song.
    pub fn iter(&self) -> impl Iterator<Item = (u16, u16)> {
        self.0.iter().map(|(deck, song)| (*deck, *song))
    }

    pub fn song(&self, deck: u16) -> Option<u16> {
        self.0.get(&deck).copied()
    }

    /// Whether a note can ask for this song.
    pub fn has(&self, song: u16) -> bool {
        self.0.values().any(|known| *known == song)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_deck_and_its_song() {
        let decks = Decks::parse("# a remark\n6 = 900\n7 = 54 # another\n").unwrap();
        assert_eq!(decks.song(6), Some(900));
        assert_eq!(decks.song(7), Some(54));
        assert_eq!(decks.song(54), None);
        assert!(decks.has(900) && decks.has(54));
        assert!(!decks.has(6), "this is a deck");
        assert_eq!(Decks::parse("").unwrap(), Decks::default());
    }

    #[test]
    fn a_mistake_is_told() {
        for (text, reason) in [
            ("six = 900", "\"six\" is not a deck"),
            ("6 = 900\n6 = 901", "6"),
            ("6 = 900\n06 = 901", "deck 6 is there twice"),
            ("6 = \"900\"", "900"),
            ("6 = 054", "054"),
            ("70000 = 1", "\"70000\" is not a deck"),
        ] {
            let error = Decks::parse(text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }
}
