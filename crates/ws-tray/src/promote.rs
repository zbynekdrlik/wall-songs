//! Keeping the icon out of the hidden overflow of the taskbar.
//!
//! Windows 11 has one entry per icon under `HKCU\Control Panel\NotifyIconSettings`, by the path
//! of the exe, and hides a new one. Every version of wall-songs lives in a folder of its own, so
//! after each update the icon would be hidden again. An entry with `IsPromoted = 1` is shown.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconEntry {
    pub key: String,
    /// `ExecutablePath`.
    pub path: String,
    /// `IsPromoted`; it is not there until somebody moves the icon.
    pub promoted: Option<u32>,
}

/// The keys of this exe's entries that are not shown yet. An entry the user has hidden by hand
/// (`IsPromoted = 0`) stays hidden.
pub fn to_promote<'a>(entries: &'a [IconEntry], exe: &str) -> Vec<&'a str> {
    let plain = |path: &str| path.replace('/', "\\").to_lowercase();
    entries
        .iter()
        .filter(|entry| plain(&entry.path) == plain(exe) && entry.promoted.is_none())
        .map(|entry| entry.key.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_entries_of_this_exe_are_shown() {
        let entry = |key: &str, path: &str, promoted| IconEntry {
            key: key.into(),
            path: path.into(),
            promoted,
        };
        let entries = [
            entry(
                "new",
                r"C:\ProgramData\wall-songs\app\0.2.0\wall-songs-tray.exe",
                None,
            ),
            entry(
                "old",
                r"C:\ProgramData\wall-songs\app\0.1.0\wall-songs-tray.exe",
                None,
            ),
            entry(
                "shown",
                r"c:\programdata\wall-songs\app\0.2.0\WALL-SONGS-TRAY.exe",
                Some(1),
            ),
            entry(
                "hidden",
                r"C:\ProgramData\wall-songs\app\0.2.0\wall-songs-tray.exe",
                Some(0),
            ),
            entry("other", r"C:\Windows\explorer.exe", None),
        ];
        let exe = r"C:/ProgramData/wall-songs/app/0.2.0/wall-songs-tray.exe";
        assert_eq!(to_promote(&entries, exe), ["new"]);
    }
}
