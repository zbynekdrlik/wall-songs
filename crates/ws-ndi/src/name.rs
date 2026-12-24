//! The names of the sources.

/// The full name of the source `name` on the computer of the source `own`, which is a full name
/// as well: `COMPUTER (NAME)`.
pub fn beside(own: &str, name: &str) -> String {
    let computer = own.split_once(" (").map_or(own, |(computer, _)| computer);
    format!("{computer} ({name})")
}

/// What the program calls the source with this full name, when it is on `computer`.
pub fn on<'a>(computer: &str, full: &'a str) -> Option<&'a str> {
    let (its, name) = full.split_once(" (")?;
    let name = name.strip_suffix(')')?;
    its.eq_ignore_ascii_case(computer).then_some(name)
}

/// This computer, as NDI calls it apart from capital letters.
pub fn computer() -> String {
    let name = match cfg!(windows) {
        true => std::env::var("COMPUTERNAME").ok(),
        false => std::fs::read_to_string("/proc/sys/kernel/hostname").ok(),
    };
    name.unwrap_or_default().trim().into()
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

    #[test]
    fn a_source_of_another_computer_is_not_ours() {
        assert_eq!(on("songs", "SONGS (Arena - TXT)"), Some("Arena - TXT"));
        assert_eq!(on("SONGS", "SONGS (A (B))"), Some("A (B)"));
        for other in ["BRIDGE (TXT)", "SONGS2 (TXT)", "SONGS", "SONGS (TXT"] {
            assert_eq!(on("SONGS", other), None, "{other}");
        }
        let own = computer();
        assert!(
            !own.is_empty() && !own.contains(char::is_whitespace),
            "{own:?}"
        );
    }
}
