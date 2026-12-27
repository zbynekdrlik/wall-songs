//! The operator's window: the page for the live control, without the bars of a browser.

use crate::address::local;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

/// The title of all our pages, which such a window has alone.
pub const TITLE: &str = "wall-songs";

/// What the title of the window of Resolume Arena begins with.
pub const ARENA: &str = "Resolume Arena - ";

/// So long after a logon the window may still open by itself, and an Arena that starts slower is
/// expected.
pub const LOGON: Duration = Duration::from_secs(5 * 60);

/// So long after either window came the front is still being given out. Who puts Arena in front
/// later wants it there.
const SETTLES: Duration = Duration::from_secs(20);

/// While the page loads, or when it cannot be reached, the title is its address.
const LOADING: &str = "127.0.0.1";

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

pub fn is_ours(title: &str) -> bool {
    // A tab of an ordinary browser has the name of the browser behind it.
    title == TITLE || (title.starts_with(LOADING) && !title.contains(" - "))
}

pub fn is_arena(title: &str) -> bool {
    title.starts_with(ARENA)
}

impl Front {
    pub fn of(title: &str) -> Self {
        if is_ours(title) {
            Self::Ours
        } else if is_arena(title) {
            Self::Arena
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Windows {
    pub front: Front,
    /// It is there, and nobody made it small.
    pub ours: bool,
    pub arena: bool,
    /// So long nobody has touched the keyboard or the mouse.
    pub untouched: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Open,
    Raise,
}

/// Opens the window by itself after a logon, puts it in front of an Arena that starts at the same
/// time and of all that nobody has opened, and leaves the windows alone from then on.
#[derive(Debug)]
pub struct Greeting(State);

#[derive(Debug)]
enum State {
    /// For the first answer of the service.
    Waits,
    Opened {
        at: Duration,
        /// When the later one of the two windows came.
        came: Duration,
        is_arena_there: bool,
    },
    Over,
}

impl Greeting {
    /// `since_logon` is `None` when nobody knows it.
    pub fn new(since_logon: Option<Duration>) -> Self {
        let is_logon = since_logon.is_some_and(|since| since <= LOGON);
        Self(if is_logon { State::Waits } else { State::Over })
    }

    /// `now` is the time since the start of the icon.
    pub fn next(&mut self, answers: bool, windows: Windows, now: Duration) -> Step {
        match self.0 {
            State::Over => Step::Nothing,
            State::Waits if now > LOGON => self.end(),
            State::Waits if answers => {
                self.0 = State::Opened {
                    at: now,
                    came: now,
                    is_arena_there: windows.arena,
                };
                // The operator was faster.
                if windows.ours {
                    Step::Raise
                } else {
                    Step::Open
                }
            }
            State::Waits => Step::Nothing,
            State::Opened {
                at,
                came,
                is_arena_there,
            } => {
                let is_new = windows.arena && !is_arena_there;
                let came = if is_new { now } else { came };
                let is_arena_there = is_arena_there || is_new;
                if (is_arena_there && now.saturating_sub(came) > SETTLES) || now > LOGON {
                    return self.end();
                }
                self.0 = State::Opened {
                    at,
                    came,
                    is_arena_there,
                };
                let is_covered = match windows.front {
                    Front::Ours => false,
                    Front::Arena => true,
                    // It came by itself when nobody was there since.
                    Front::Other => windows.untouched >= now.saturating_sub(at),
                };
                if is_covered && windows.ours {
                    Step::Raise
                } else {
                    Step::Nothing
                }
            }
        }
    }

    fn end(&mut self) -> Step {
        self.0 = State::Over;
        Step::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOBODY: Windows = Windows {
        front: Front::Other,
        ours: false,
        arena: false,
        untouched: Duration::ZERO,
    };
    const OURS_ALONE: Windows = Windows {
        front: Front::Ours,
        ours: true,
        ..NOBODY
    };
    const ARENA_IN_FRONT: Windows = Windows {
        front: Front::Arena,
        ours: true,
        arena: true,
        ..NOBODY
    };
    const OURS_IN_FRONT: Windows = Windows {
        front: Front::Ours,
        ..ARENA_IN_FRONT
    };
    const OTHER_IN_FRONT: Windows = Windows {
        front: Front::Other,
        ..ARENA_IN_FRONT
    };

    fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    /// Goes through the looks, each with its second, and gives what is done at each of them.
    fn after_a_logon(looks: &[(u64, Windows)]) -> Vec<Step> {
        let mut greeting = Greeting::new(Some(s(10)));
        let step = |&(at, windows)| greeting.next(true, windows, s(at));
        looks.iter().map(step).collect()
    }

    use Step::{Nothing, Open, Raise};

    #[test]
    fn it_opens_once_when_the_service_answers() {
        let mut greeting = Greeting::new(Some(s(300)));
        assert_eq!(greeting.next(false, NOBODY, s(0)), Nothing);
        assert_eq!(greeting.next(true, NOBODY, s(2)), Open);
        assert_eq!(greeting.next(true, NOBODY, s(4)), Nothing);
        assert_eq!(greeting.next(false, NOBODY, s(6)), Nothing);
        assert_eq!(greeting.next(true, NOBODY, s(8)), Nothing);
    }

    #[test]
    fn without_a_logon_just_before_nothing_opens() {
        for since in [Some(s(301)), None] {
            let mut greeting = Greeting::new(since);
            assert_eq!(greeting.next(true, NOBODY, s(0)), Nothing);
            assert_eq!(greeting.next(true, ARENA_IN_FRONT, s(2)), Nothing);
        }
    }

    #[test]
    fn a_service_that_answers_much_later_opens_nothing() {
        let late = |at| Greeting::new(Some(s(10))).next(true, NOBODY, s(at));
        assert_eq!(late(300), Open);
        assert_eq!(late(301), Nothing);
        let mut greeting = Greeting::new(Some(s(10)));
        greeting.next(false, NOBODY, s(301));
        assert_eq!(greeting.next(true, NOBODY, s(302)), Nothing);
    }

    #[test]
    fn a_window_that_is_open_already_only_comes_to_the_front() {
        assert_eq!(after_a_logon(&[(0, ARENA_IN_FRONT)]), [Raise]);
    }

    #[test]
    fn it_comes_in_front_of_an_arena_that_was_there_first() {
        let looks = [(0, NOBODY), (4, ARENA_IN_FRONT), (6, OURS_IN_FRONT)];
        assert_eq!(after_a_logon(&looks), [Open, Raise, Nothing]);
    }

    #[test]
    fn it_comes_in_front_of_an_arena_that_starts_slower() {
        let looks = [
            (0, NOBODY),
            (2, OURS_ALONE),
            // Its window is there before it takes the front.
            (100, OURS_IN_FRONT),
            (104, ARENA_IN_FRONT),
            // Windows may refuse it.
            (106, ARENA_IN_FRONT),
            (108, OURS_IN_FRONT),
        ];
        let steps = [Open, Nothing, Nothing, Raise, Raise, Nothing];
        assert_eq!(after_a_logon(&looks), steps);
    }

    #[test]
    fn who_goes_to_arena_later_stays_there() {
        let looks = [
            (0, NOBODY),
            (4, OURS_ALONE),
            // To AbleSet, while Arena still starts.
            (40, OTHER_IN_FRONT),
            (61, ARENA_IN_FRONT),
            (63, ARENA_IN_FRONT),
        ];
        let steps = [Open, Nothing, Nothing, Nothing, Nothing];
        assert_eq!(after_a_logon(&looks), steps);
        let at = |at| after_a_logon(&[(0, NOBODY), (40, OTHER_IN_FRONT), (at, ARENA_IN_FRONT)])[2];
        assert_eq!(at(60), Raise);
        assert_eq!(at(61), Nothing);
    }

    /// Chrome asks who uses it, by itself, over a minute after the logon.
    #[test]
    fn what_nobody_has_opened_goes_behind_it() {
        let asks = |at, untouched| {
            let windows = Windows {
                untouched: s(untouched),
                ..OTHER_IN_FRONT
            };
            after_a_logon(&[(2, NOBODY), (4, OURS_ALONE), (at, windows)])[2]
        };
        assert_eq!(asks(70, 120), Raise);
        // Since it was opened nobody was there, or somebody was.
        assert_eq!(asks(70, 68), Raise);
        assert_eq!(asks(70, 67), Nothing);
        assert_eq!(asks(301, 400), Nothing);
    }

    #[test]
    fn a_window_that_is_closed_or_small_is_left_alone() {
        let gone = Windows {
            ours: false,
            ..ARENA_IN_FRONT
        };
        assert_eq!(after_a_logon(&[(0, NOBODY), (4, gone)]), [Open, Nothing]);
    }

    #[test]
    fn an_arena_started_long_after_the_logon_stays_in_front() {
        let late = |at| after_a_logon(&[(10, NOBODY), (at, ARENA_IN_FRONT)])[1];
        assert_eq!(late(300), Raise);
        assert_eq!(late(301), Nothing);
    }

    #[test]
    fn a_window_is_known_by_its_title() {
        assert_eq!(Front::of("wall-songs"), Front::Ours);
        assert_eq!(Front::of("127.0.0.1:8940/live"), Front::Ours);
        assert_eq!(
            Front::of("Resolume Arena - Example (1920 x 1080)"),
            Front::Arena
        );
        // Tabs in a browser of somebody.
        assert_eq!(Front::of("wall-songs - Google Chrome"), Front::Other);
        assert_eq!(Front::of("127.0.0.1 - Google Chrome"), Front::Other);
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
