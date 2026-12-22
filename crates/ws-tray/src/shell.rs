//! The icon in the Windows taskbar.
#![allow(unsafe_code)] // the message loop and the browser are plain Win32 calls

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    SW_SHOWNORMAL, TranslateMessage,
};
use windows::core::{HSTRING, PCWSTR, w};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use ws_api::Status;
use ws_tray::address::{local, of_this_pc, port_of, shared};
use ws_tray::promote::{IconEntry, to_promote};
use ws_tray::view::{SIZE, View, icon, view};

const ASK_EVERY: Duration = Duration::from_secs(3);
const ASK_TIMEOUT: Duration = Duration::from_secs(2);
/// Right after the logon the taskbar may not be ready for an icon.
const ICON_AGAIN: Duration = Duration::from_secs(5);
/// Explorer writes the entry of a new icon some time after the icon appears.
const PROMOTE_EVERY: Duration = Duration::from_secs(10);
const ICON_SETTINGS: &str = r"Control Panel\NotifyIconSettings";

pub fn run() {
    let directory = std::env::var_os("LOCALAPPDATA").map_or_else(PathBuf::new, PathBuf::from);
    let directory = directory.join("wall-songs").join("logs");
    let files = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("tray")
        .filename_suffix("log")
        .max_log_files(30)
        .build(&directory);
    // Without a log the icon is still useful.
    if let Ok(files) = files {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(files))
            .init();
    }
    info!(version = env!("CARGO_PKG_VERSION"), "tray starting");
    // SAFETY: plain calls with valid arguments; the handle lives until the process ends.
    let mutex = unsafe { CreateMutexW(None, true, w!("Local\\wall-songs-tray")) };
    let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if let Err(e) = &mutex {
        warn!(error = %e, "cannot tell whether another tray runs");
    } else if taken {
        info!("another tray already runs in this session");
        return;
    }
    if let Err(e) = show() {
        error!(error = %e, "the tray ends");
    }
}

fn show() -> Result<(), Box<dyn std::error::Error>> {
    let state = MenuItem::new("wall-songs", false, None);
    let open = MenuItem::new("Otvoriť wall-songs", true, None);
    let copy = MenuItem::new("Kopírovať URL", true, None);
    let exit = MenuItem::new("Koniec (iba ikona)", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &state,
        &PredefinedMenuItem::separator(),
        &open,
        &copy,
        &PredefinedMenuItem::separator(),
        &exit,
    ])?;
    let mut shown = view(None);
    let tray = create(&menu, &shown)?;
    state.set_text(&shown.line);

    let states = ask();
    let exe = std::env::current_exe()?.display().to_string();
    let mut promoted: Option<Instant> = None;
    loop {
        pump();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *open.id() {
                open_in_browser(&local(port()));
            } else if event.id == *copy.id() {
                copy_text(&shared(of_this_pc(), port()));
            } else if event.id == *exit.id() {
                info!("exit from the menu, the service goes on");
                return Ok(());
            }
        }
        while let Ok(status) = states.try_recv() {
            let new = view(status.as_ref());
            if new != shown {
                info!(line = new.line, "the state changed");
                tray.set_icon(Some(picture(&new)?))?;
                tray.set_tooltip(Some(&new.line))?;
                state.set_text(&new.line);
                shown = new;
            }
        }
        if promoted.is_none_or(|last| last.elapsed() >= PROMOTE_EVERY) {
            promoted = Some(Instant::now());
            if let Err(e) = promote(&exe) {
                warn!(error = %e, "the icon may be hidden");
            }
        }
    }
}

fn picture(view: &View) -> Result<Icon, tray_icon::BadIcon> {
    Icon::from_rgba(icon(view.colour), SIZE, SIZE)
}

fn create(menu: &Menu, view: &View) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    loop {
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(&view.line)
            .with_icon(picture(view)?)
            .build();
        match tray {
            Ok(tray) => return Ok(tray),
            Err(e) => {
                warn!(error = %e, "no icon yet");
                std::thread::sleep(ICON_AGAIN);
            }
        }
    }
}

/// Handles what Windows has for the icon and its menu, then sleeps until there is more, at most
/// a tenth of a second.
fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` outlives the calls and no window of ours has to be valid for them.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        MsgWaitForMultipleObjects(None, false, 100, QS_ALLINPUT);
    }
}

/// The port of the service, read each time because the configuration can change.
fn port() -> u16 {
    let root = std::env::var_os("ProgramData").map_or_else(PathBuf::new, PathBuf::from);
    let config = std::fs::read_to_string(root.join("wall-songs").join("config.toml"));
    port_of(&config.unwrap_or_default())
}

/// Asks the service for its state on a thread of its own.
fn ask() -> mpsc::Receiver<Option<Status>> {
    let (states, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let config = ureq::Agent::config_builder().timeout_global(Some(ASK_TIMEOUT));
        let agent = ureq::Agent::new_with_config(config.build());
        let mut told = None;
        loop {
            let answer = agent
                .get(format!("{}api/status", local(port())))
                .call()
                .and_then(|mut answer| answer.body_mut().read_json::<Status>());
            let problem = answer.as_ref().err().map(ToString::to_string);
            if problem != told {
                if let Some(error) = &problem {
                    warn!(error, "no state from the service");
                }
                told = problem;
            }
            if states.send(answer.ok()).is_err() {
                return;
            }
            std::thread::sleep(ASK_EVERY);
        }
    });
    receiver
}

fn open_in_browser(url: &str) {
    let wide = HSTRING::from(url);
    // SAFETY: `wide` ends with a zero and outlives the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    // Windows: a value up to 32 is an error.
    let code = result.0 as isize;
    if code <= 32 {
        error!(url, code, "the browser did not open");
    }
}

fn copy_text(text: &str) {
    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
        error!(text, error = %e, "nothing was copied");
    }
}

/// Shows the icon in the taskbar when Windows has put it among the hidden ones.
fn promote(exe: &str) -> std::io::Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let settings = match user.open_subkey_with_flags(ICON_SETTINGS, KEY_READ) {
        Ok(settings) => settings,
        // Windows 10 has no such list.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let entries: Vec<IconEntry> = settings
        .enum_keys()
        .filter_map(Result::ok)
        .filter_map(|key| {
            let entry = settings.open_subkey_with_flags(&key, KEY_READ).ok()?;
            Some(IconEntry {
                path: entry.get_value("ExecutablePath").ok()?,
                promoted: entry.get_value("IsPromoted").ok(),
                key,
            })
        })
        .collect();
    for key in to_promote(&entries, exe) {
        settings
            .open_subkey_with_flags(key, KEY_SET_VALUE)?
            .set_value("IsPromoted", &1u32)?;
        info!(key, "the icon is shown in the taskbar");
    }
    Ok(())
}
