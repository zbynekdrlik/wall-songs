//! The words of a text as people hear them, so that a slide and a phrase can be compared: without
//! the case, the punctuation and the line breaks.

use unicode_normalization::UnicodeNormalization;

/// In the order of the text.
pub fn of(text: &str) -> Vec<String> {
    // An accent can be a letter of its own.
    let text = text.nfc().collect::<String>().to_lowercase();
    // "don't" is one word, however its apostrophe is written.
    let text = text.replace(['\'', '’', '‘', '`', '´'], "");
    let words = text.split(|letter: char| !letter.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_words_and_their_order_count() {
        let expected = ["radujme", "sa", "haj", "dont", "pán"];
        assert_eq!(of("Radujme sa!\nHaj, haj…").len(), 4);
        assert_eq!(of("RADUJME  sa -\n(haj) don’t pán"), expected);
        assert_eq!(of("radujme sa haj don't Pa\u{301}n"), expected);
        assert_ne!(of("sa radujme haj don't pán"), expected);
        assert!(of(" …\n").is_empty());
    }
}
