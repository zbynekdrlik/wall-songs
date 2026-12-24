//! The names of the sources.

/// The full name of the source `name` on the computer of the source `own`, which is a full name
/// as well: `COMPUTER (NAME)`.
pub fn beside(own: &str, name: &str) -> String {
    let computer = own.split_once(" (").map_or(own, |(computer, _)| computer);
    format!("{computer} ({name})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_beside_another_one_is_on_the_same_computer() {
        let own = "SONGS (WALL TXT)";
        assert_eq!(beside(own, "Arena - TXT"), "SONGS (Arena - TXT)");
        assert_eq!(beside("SONGS (A (B))", "C (D)"), "SONGS (C (D))");
        assert_eq!(beside("SONGS", "TXT"), "SONGS (TXT)");
    }
}
