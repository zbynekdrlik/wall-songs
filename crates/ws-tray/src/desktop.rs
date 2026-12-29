//! What the operator's window needs of Windows.
#![allow(unsafe_code)] // plain calls about windows and two keys of the registry

use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tracing::{info, warn};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW, WTSQuerySessionInformationW, WTSSessionInfo,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, NORMAL_PRIORITY_CLASS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, HWND_NOTOPMOST,
    HWND_TOPMOST, IsIconic, IsWindowVisible, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetWindowPos, ShowWindow,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};
use ws_tray::window::{Front, Windows, arguments, is_arena, is_ours};

/// The folder of the icon and its browser, and the one of the service.
pub fn folders() -> [PathBuf; 2] {
    ["LOCALAPPDATA", "ProgramData"].map(|name| {
        let folder = std::env::var_os(name).map_or_else(PathBuf::new, PathBuf::from);
        folder.join("wall-songs")
    })
}

/// How long ago the user of this session logged on.
pub fn since_logon() -> io::Result<Duration> {
    let (mut told, mut bytes) = (PWSTR::null(), 0);
    // SAFETY: Windows writes the place and the length of an answer of its own, which is read only
    // when it is long enough, and given back once.
    let (logon, now) = unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfo,
            &mut told,
            &mut bytes,
        )?;
        let is_whole = bytes as usize >= size_of::<WTSINFOW>();
        let info = is_whole.then(|| told.0.cast::<WTSINFOW>().read_unaligned());
        WTSFreeMemory(told.0.cast());
        let info = info.ok_or_else(|| io::Error::other("half an answer about the session"))?;
        (info.LogonTime, info.CurrentTime)
    };
    // In steps of 100 ns.
    match u64::try_from(now - logon) {
        Ok(steps) if logon > 0 => Ok(Duration::from_micros(steps / 10)),
        _ => Err(io::Error::other("the session has no time of a logon")),
    }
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
        // SAFETY: a plain call.
        ours: all
            .iter()
            .any(|(window, title)| is_ours(title) && !unsafe { IsIconic(*window) }.as_bool()),
        arena: all.iter().any(|(_, title)| is_arena(title)),
        untouched: untouched(),
    }
}

/// How long nobody has touched the keyboard or the mouse; no time when Windows does not say it.
fn untouched() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: plain calls; Windows writes into the place that is given with its length.
    let since = unsafe {
        let is_known = GetLastInputInfo(&mut last).as_bool();
        // Both count milliseconds in 32 bits and begin anew after 49 days.
        is_known.then(|| GetTickCount().wrapping_sub(last.dwTime))
    };
    Duration::from_millis(since.unwrap_or(0).into())
}

/// Puts the operator's window in front. Whether there is one.
pub fn raise() -> bool {
    let Some((window, _)) = all().into_iter().find(|(_, title)| is_ours(title)) else {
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
    // For minutes after a logon Windows gives the front to nobody who asks for it.
    let is_over = is_in_front || lay_over(window);
    info!(
        is_in_front,
        is_over, "the window of the operator is to be in front"
    );
    true
}

/// Lays a window over all the others; the keyboard stays where it is. Whether Windows did it.
fn lay_over(window: HWND) -> bool {
    [HWND_TOPMOST, HWND_NOTOPMOST].into_iter().all(|place| {
        let as_it_is = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: a plain call; a window that is gone meanwhile refuses it.
        let done = unsafe { SetWindowPos(window, Some(place), 0, 0, 0, 0, as_it_is) };
        done.inspect_err(|error| warn!(%error, "the window stays where it is"))
            .is_ok()
    })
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
    // The task of the icon has a lower one, which the browser would take over.
    command.creation_flags(NORMAL_PRIORITY_CLASS.0);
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
        .filter_map(|root| text(root, &key))
        .map(PathBuf::from)
        .find(|path| path.is_file())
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
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::time::Instant;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, PostMessageW, WINDOW_EX_STYLE, WM_CLOSE, WS_POPUP, WS_VISIBLE,
    };

    #[test]
    fn the_logon_was_before_this_test() {
        let since = since_logon().unwrap();
        assert!(since > Duration::ZERO && since < Duration::from_secs(366 * 86400));
    }

    #[test]
    fn a_browser_is_found_where_windows_says() {
        // Edge belongs to Windows.
        let edge = installed("msedge.exe").unwrap();
        assert!(edge.ends_with("msedge.exe"), "{}", edge.display());
        assert_eq!(installed("wall-songs-no-such-program.exe"), None);
    }

    fn until(what: &str, holds: impl Fn() -> bool) {
        let started = Instant::now();
        while !holds() {
            assert!(started.elapsed() < Duration::from_secs(60), "{what}");
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// A window over all the others, which ends with this thread.
    fn cover() -> HWND {
        // SAFETY: a plain call with a class that Windows has.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                &HSTRING::from("STATIC"),
                &HSTRING::from("somebody else"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                300,
                200,
                None,
                None,
                None,
                None,
            )
        };
        let window = window.unwrap();
        assert!(lay_over(window));
        window
    }

    /// In one test, because all of it is about the one window of this session.
    #[test]
    fn the_page_has_a_window_that_is_found_put_in_front_and_closed() {
        assert!(!windows().ours);
        assert!(!raise());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                let page = "<!doctype html><title>wall-songs</title>";
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                );
            }
        });
        let data = std::env::temp_dir().join(format!("wall-songs-tray-{}", std::process::id()));
        open(&ws_tray::window::page(port), &data);
        let ours = || all().into_iter().find(|(_, title)| title == "wall-songs");
        until("the page has a window with its title", || ours().is_some());
        assert!(windows().ours);
        assert!(raise());

        let (window, _) = ours().unwrap();
        // Another one covers it, and it comes over that one without being given the front.
        let other = cover();
        let place = |wanted| all().iter().position(|(window, _)| *window == wanted);
        assert!(place(other) < place(window));
        assert!(lay_over(window));
        assert!(place(window) < place(other));

        // SAFETY: a plain call.
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        until("it is closed", || !windows().ours);
        // The browser still writes into its folder for a moment.
        until("its folder is free", || {
            std::fs::remove_dir_all(&data).is_ok()
        });
    }
}
