//! What the operator's window needs of Linux. A desktop there tells no program about the windows of
//! others, so it is opened and then left to the person.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tracing::{info, warn};
use ws_tray::window::{Front, Windows, arguments};

/// The folder of the icon and its browser, and the one of the service (`installer/linux`).
pub fn folders() -> [PathBuf; 2] {
    let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
    [
        home.join(".local/share/wall-songs"),
        "/var/lib/wall-songs".into(),
    ]
}

/// The logon itself starts the icon.
#[expect(clippy::unnecessary_wraps, reason = "Windows may not know it")]
pub fn since_logon() -> io::Result<Duration> {
    Ok(Duration::ZERO)
}

/// Nobody has to be brought to the front.
pub fn windows() -> Windows {
    Windows {
        front: Front::Ours,
        ours: false,
        arena: false,
        untouched: Duration::ZERO,
    }
}

/// Whether the operator's window is in front now. It is opened anew instead.
pub fn raise() -> bool {
    false
}

/// Opens the page in a window of its own, or in the usual browser without Chrome.
pub fn open(page: &str, data: &Path) {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(browser) = chrome(&path, Path::is_file) else {
        return wstack_tray::open(page);
    };
    match Command::new(&browser).args(arguments(page, data)).spawn() {
        Ok(mut child) => {
            info!(page, browser = %browser.display(), "opened");
            // Somebody has to take note of its end.
            std::thread::spawn(move || child.wait());
        }
        Err(error) => {
            warn!(%error, browser = %browser.display(), "it does not start");
            wstack_tray::open(page);
        }
    }
}

/// Chrome or Edge. Chromium is not one of them: as a snap it may not use a folder that we give it.
fn chrome(path: &OsStr, is_there: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    ["google-chrome", "microsoft-edge"]
        .into_iter()
        .flat_map(|name| std::env::split_paths(path).map(move |folder| folder.join(name)))
        .find(|program| is_there(program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_is_taken_before_edge_and_nothing_else() {
        let found = |there: &[&str]| {
            let is_there = |program: &Path| there.iter().any(|one| program == Path::new(one));
            chrome("/usr/bin:/opt/bin".as_ref(), is_there)
        };
        let (chrome, edge) = ("/opt/bin/google-chrome", "/usr/bin/microsoft-edge");
        assert_eq!(found(&[edge, chrome]), Some(chrome.into()));
        assert_eq!(found(&[edge]), Some(edge.into()));
        assert_eq!(found(&["/usr/bin/chromium", "/bin/google-chrome"]), None);
    }
}
