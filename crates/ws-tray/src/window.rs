//! The operator's window: the page for the live control, without the bars of a browser.

use crate::address::local;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

/// The title of all our pages, which such a window has alone.
pub const TITLE: &str = "wall-songs";

/// What the title of the window of Resolume Arena begins with.
pub const ARENA: &str = "Resolume Arena - ";

/// After the window opened by itself, so long it still comes in front of an Arena that starts
/// slower.
const GREETS: Duration = Duration::from_secs(5 * 60);

pub fn page(port: u16) -> String {
    format!("{}live", local(port))
}

/// For Chrome or Edge. With a folder of its own it does not ask who uses the browser, and what is
/// open in the browser of the operator stays as it is.
pub fn arguments(page: &str, data: &Path) -> Vec<OsString> {
    let mut folder = OsString::from("--user-data-dir=");
    folder.push(data);
    vec![
        format!("--app={page}").into(),
        folder,
        "--start-maximized".into(),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
    ]
}

/// The window in front of all others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    Ours,
    Arena,
    Other,
}

impl Front {
    pub fn of(title: &str) -> Self {
        match title {
            TITLE => Self::Ours,
            _ if title.starts_with(ARENA) => Self::Arena,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Windows {
    pub front: Front,
    pub ours: bool,
    pub arena: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Open,
    Raise,
}

/// Opens the window by itself, once in a logon, and leaves it alone as soon as it was seen in
/// front of Arena.
#[derive(Debug)]
pub struct Greeting(State);

#[derive(Debug)]
enum State {
    Waits,
    Opened(Duration),
    Over,
}

impl Greeting {
    pub fn new(is_first_in_logon: bool) -> Self {
        Self(if is_first_in_logon {
            State::Waits
        } else {
            State::Over
        })
    }

    /// `now` is any clock that only goes forward.
    pub fn next(&mut self, answers: bool, windows: Windows, now: Duration) -> Step {
        match self.0 {
            State::Waits if answers => {
                self.0 = State::Opened(now);
                // The operator was faster.
                if windows.ours {
                    Step::Raise
                } else {
                    Step::Open
                }
            }
            State::Opened(at) => {
                let is_seen = windows.front == Front::Ours && windows.arena;
                if is_seen || now.saturating_sub(at) > GREETS {
                    self.0 = State::Over;
                } else if windows.front == Front::Arena && windows.ours {
                    return Step::Raise;
                }
                Step::Nothing
            }
            State::Waits | State::Over => Step::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY: Windows = Windows {
        front: Front::Other,
        ours: false,
        arena: false,
    };
    const OURS_ALONE: Windows = Windows {
        front: Front::Ours,
        ours: true,
        arena: false,
    };
    const ARENA_IN_FRONT: Windows = Windows {
        front: Front::Arena,
        ours: true,
        arena: true,
    };
    const OURS_IN_FRONT: Windows = Windows {
        front: Front::Ours,
        ..ARENA_IN_FRONT
    };

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn it_opens_once_when_the_service_answers() {
        let mut greeting = Greeting::new(true);
        assert_eq!(greeting.next(false, NOBODY, s(0)), Step::Nothing);
        assert_eq!(greeting.next(true, NOBODY, s(2)), Step::Open);
        assert_eq!(greeting.next(true, NOBODY, s(4)), Step::Nothing);
        assert_eq!(greeting.next(false, NOBODY, s(6)), Step::Nothing);
        assert_eq!(greeting.next(true, NOBODY, s(8)), Step::Nothing);
    }

    #[test]
    fn a_window_that_is_open_already_only_comes_to_the_front() {
        let mut greeting = Greeting::new(true);
        assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(0)), Step::Raise);
    }

    #[test]
    fn an_update_in_the_same_logon_opens_nothing() {
        let mut greeting = Greeting::new(false);
        assert_eq!(greeting.next(true, NOBODY, s(0)), Step::Nothing);
        assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(2)), Step::Nothing);
    }

    #[test]
    fn it_comes_in_front_of_an_arena_that_starts_slower() {
        let mut greeting = Greeting::new(true);
        assert_eq!(greeting.next(true, NOBODY, s(0)), Step::Open);
        assert_eq!(greeting.next(true, OURS_ALONE, s(2)), Step::Nothing);
        assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(40)), Step::Raise);
        // Windows may refuse it.
        assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(42)), Step::Raise);
        assert_eq!(greeting.next(true, OURS_IN_FRONT, s(44)), Step::Nothing);
    }

    #[test]
    fn who_goes_to_arena_after_that_stays_there() {
        let mut greeting = Greeting::new(true);
        greeting.next(true, NOBODY, s(0));
        greeting.next(true, OURS_IN_FRONT, s(2));
        assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(4)), Step::Nothing);
    }

    #[test]
    fn another_program_in_front_and_a_closed_window_are_left_alone() {
        let mut greeting = Greeting::new(true);
        greeting.next(true, NOBODY, s(0));
        let other = Windows {
            front: Front::Other,
            ..ARENA_IN_FRONT
        };
        assert_eq!(greeting.next(true, other, s(2)), Step::Nothing);
        let closed = Windows {
            ours: false,
            ..ARENA_IN_FRONT
        };
        assert_eq!(greeting.next(true, closed, s(4)), Step::Nothing);
    }

    #[test]
    fn an_arena_started_much_later_stays_in_front() {
        let late = |seconds| {
            let mut greeting = Greeting::new(true);
            greeting.next(true, NOBODY, s(10));
            greeting.next(true, ARENA_IN_FRONT, s(seconds))
        };
        assert_eq!(late(310), Step::Raise);
        assert_eq!(late(311), Step::Nothing);
    }

    #[test]
    fn the_window_in_front_is_known_by_its_title() {
        assert_eq!(Front::of("wall-songs"), Front::Ours);
        assert_eq!(
            Front::of("Resolume Arena - Example (1920 x 1080)"),
            Front::Arena
        );
        // A tab in a browser of somebody.
        assert_eq!(Front::of("wall-songs - Google Chrome"), Front::Other);
        assert_eq!(Front::of(""), Front::Other);
    }

    #[test]
    fn the_browser_gets_the_live_page_and_a_folder_of_its_own() {
        let page = page(9000);
        assert_eq!(page, "http://127.0.0.1:9000/live");
        let all = arguments(&page, Path::new("a folder"));
        assert!(all.contains(&"--app=http://127.0.0.1:9000/live".into()));
        assert!(all.contains(&"--user-data-dir=a folder".into()));
        assert!(all.contains(&"--start-maximized".into()));
    }
}
