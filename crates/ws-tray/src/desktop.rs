//! What the operator's window needs of Windows.
#![allow(unsafe_code)] // plain calls about windows and two keys of the registry

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use tracing::{info, warn};
use windows::Win32::Foundation::{HWND, LPARAM, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_CREATE_KEY_DISPOSITION,
    REG_CREATED_NEW_KEY, REG_OPTION_VOLATILE, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegGetValueW,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
};
use windows::core::{BOOL, HSTRING, PCWSTR};
use ws_tray::window::{ARENA, Front, TITLE, Windows, arguments};

const GREETED: &str = r"Software\wall-songs\greeted";

/// Whether nobody asked before since the user logged on. Windows forgets a volatile key when the
/// session ends.
pub fn is_first_in_logon() -> io::Result<bool> {
    is_new(GREETED)
}

fn is_new(name: &str) -> io::Result<bool> {
    let (mut key, mut how) = (HKEY::default(), REG_CREATE_KEY_DISPOSITION::default());
    // SAFETY: the name and both places to write to live over the call, and the key is closed once.
    unsafe {
        told(RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(name),
            None,
            None,
            REG_OPTION_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            Some(&mut how),
        ))?;
        told(RegCloseKey(key))?;
    }
    Ok(how == REG_CREATED_NEW_KEY)
}

fn told(error: WIN32_ERROR) -> io::Result<()> {
    Ok(error.ok()?)
}

fn title(window: HWND) -> String {
    let mut text = [0; 256];
    // SAFETY: a plain call; a window that is gone has no title.
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
}

/// The titles of all windows that can be seen, the one in front first.
fn all() -> Vec<(HWND, String)> {
    unsafe extern "system" fn add(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: it is the list below, which lives over the enumeration.
        let found = unsafe { &mut *(found.0 as *mut Vec<(HWND, String)>) };
        // SAFETY: a plain call.
        if unsafe { IsWindowVisible(window) }.as_bool() {
            found.push((window, title(window)));
        }
        true.into()
    }
    let mut found = Vec::new();
    // SAFETY: `add` gets the list and is not called after the return.
    if let Err(error) = unsafe { EnumWindows(Some(add), LPARAM(&raw mut found as isize)) } {
        warn!(%error, "the windows are not known");
    }
    found
}

pub fn windows() -> Windows {
    let all = all();
    Windows {
        // SAFETY: a plain call.
        front: Front::of(&title(unsafe { GetForegroundWindow() })),
        ours: all.iter().any(|(_, title)| title == TITLE),
        arena: all.iter().any(|(_, title)| title.starts_with(ARENA)),
    }
}

/// Puts the operator's window in front. Whether there is one.
pub fn raise() -> bool {
    let Some((window, _)) = all().into_iter().find(|(_, title)| title == TITLE) else {
        return false;
    };
    // SAFETY: plain calls; a window that is gone meanwhile refuses them.
    let is_in_front = unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        // Windows gives the front only to a program that shares the input of the one that has it.
        let (own, other) = (
            GetCurrentThreadId(),
            GetWindowThreadProcessId(GetForegroundWindow(), None),
        );
        let is_shared = own != other && AttachThreadInput(own, other, true).as_bool();
        let _ = SetForegroundWindow(window);
        if is_shared {
            let _ = AttachThreadInput(own, other, false);
        }
        GetForegroundWindow() == window
    };
    info!(is_in_front, "the window of the operator is to be in front");
    true
}

/// Opens the page in a window of its own, or in the usual browser when neither Chrome nor Edge is
/// there.
pub fn open(page: &str, data: &Path) {
    let Some(browser) = ["chrome.exe", "msedge.exe"].into_iter().find_map(installed) else {
        warn!("neither Chrome nor Edge is installed");
        return wstack_tray::open(page);
    };
    let mut command = Command::new(&browser);
    command.args(arguments(page, data));
    // Not the folder of this version, which an update removes one day.
    if let Some(folder) = browser.parent() {
        command.current_dir(folder);
    }
    match command.spawn() {
        Ok(_) => info!(page, browser = %browser.display(), "opened"),
        Err(error) => {
            warn!(%error, browser = %browser.display(), "it does not start");
            wstack_tray::open(page);
        }
    }
}

/// Where Windows says a program is.
fn installed(name: &str) -> Option<PathBuf> {
    let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}");
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER]
        .into_iter()
        .find_map(|root| text(root, &key))
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

/// The unnamed value of a key.
fn text(root: HKEY, key: &str) -> Option<String> {
    let mut text = [0_u16; 1024];
    let mut bytes = u32::try_from(size_of_val(&text)).ok()?;
    // SAFETY: the names live over the call, and Windows writes at most `bytes`.
    let read = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    read.ok().ok()?;
    let length = text.iter().position(|&unit| unit == 0)?;
    Some(String::from_utf16_lossy(&text[..length]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Registry::RegDeleteKeyW;

    #[test]
    fn only_the_first_who_asks_in_a_logon_is_the_first() {
        let name = format!(r"Software\wall-songs-test-{}", std::process::id());
        assert!(is_new(&name).unwrap());
        assert!(!is_new(&name).unwrap());
        // SAFETY: the name lives over the call.
        told(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(&name)) }).unwrap();
    }

    #[test]
    fn a_browser_is_found_where_windows_says() {
        // Edge belongs to Windows.
        let edge = installed("msedge.exe").unwrap();
        assert!(edge.ends_with("msedge.exe"), "{}", edge.display());
        assert_eq!(installed("wall-songs-no-such-program.exe"), None);
    }

    #[test]
    fn without_a_window_of_ours_nothing_comes_to_the_front() {
        assert!(!windows().ours);
        assert!(!raise());
    }
}
