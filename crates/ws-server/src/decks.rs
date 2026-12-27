//! Which song is in which deck of Arena: Ableton's notes know only decks. A song is in the deck
//! after its number; the table has those that are elsewhere.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

/// The decks that a note can ask for.
const NOTED: RangeInclusive<u16> = 2..=229;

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

    /// One deck with this song, which has the same number.
    pub fn only(song: u16) -> Decks {
        Decks(BTreeMap::from([(song, song)]))
    }

    /// Every deck with its song.
    pub fn iter(&self) -> impl Iterator<Item = (u16, u16)> {
        self.0.iter().map(|(deck, song)| (*deck, *song))
    }

    pub fn song(&self, deck: u16) -> Option<u16> {
        self.0.get(&deck).copied()
    }

    /// The song that belongs to a deck without a line.
    pub fn usual(&self, deck: u16) -> Option<u16> {
        let is_free = NOTED.contains(&deck) && !self.0.contains_key(&deck);
        let song = deck.checked_sub(1).filter(|_| is_free)?;
        (!self.is_named(song)).then_some(song)
    }

    /// The deck by which a note asks for this song.
    pub fn deck(&self, song: u16) -> Option<u16> {
        let named = self.iter().find(|(_, named)| *named == song);
        let usual = || {
            let deck = song.checked_add(1)?;
            (self.usual(deck) == Some(song)).then_some(deck)
        };
        named.map(|(deck, _)| deck).or_else(usual)
    }

    /// Whether a note can ask for this song.
    pub fn has(&self, song: u16) -> bool {
        self.deck(song).is_some()
    }

    fn is_named(&self, song: u16) -> bool {
        self.0.values().any(|named| *named == song)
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
        assert_eq!((decks.deck(900), decks.deck(54)), (Some(6), Some(7)));
        assert_eq!(Decks::parse("").unwrap(), Decks::default());
    }

    #[test]
    fn a_song_without_a_line_is_in_the_deck_after_its_number() {
        let decks = Decks::parse("6 = 900\n7 = 54\n").unwrap();
        assert_eq!(decks.usual(168), Some(167));
        assert!(decks.has(167));
        assert_eq!(decks.deck(167), Some(168));
        // Song 54 is in deck 7, so nobody knows what is in the deck where it would be.
        assert_eq!(decks.usual(55), None);
        // Another song has the deck of song 5, and no note can ask for it.
        assert_eq!(decks.usual(6), None);
        assert!(!decks.has(5));
        // The first and the last note.
        let none = Decks::default();
        let songs = [0, 1, 2, 229, 230].map(|deck| none.usual(deck));
        assert_eq!(songs, [None, None, Some(1), Some(228), None]);
        let can = [0, 1, 228, 229, u16::MAX].map(|song| none.has(song));
        assert_eq!(can, [false, true, true, false, false]);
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
