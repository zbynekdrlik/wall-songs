//! After a restart in the middle of a song: the notes that were recorded before it say what is on.

use crate::cues::{Cues, Want};
use crate::recording::dated;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use time::OffsetDateTime;
use tracing::{info, warn};
use ws_midi::{Heard, Note};

/// So long after the last note the song is over, and nothing goes on.
const OVER: Duration = Duration::from_secs(600);
const DAY: Duration = Duration::from_secs(24 * 3600);

/// The notes recorded in `root` as if this program had heard them; `now` and `date` are the same
/// moment. Empty when the last one is too old.
pub fn cues(root: &Path, now: Instant, date: SystemTime) -> Cues {
    let mut cues = Cues::default();
    let notes = recorded(root, date);
    // A note after `date` comes from a clock that was set back since.
    let age = |at: SystemTime| date.duration_since(at).unwrap_or_default();
    if notes.last().is_none_or(|(at, _)| age(*at) > OVER) {
        return cues;
    }
    // From the last one back. The clock of this program may not reach before the start of the
    // computer: what was earlier is then as old as it can be.
    let mut at = now;
    let mut heard = Vec::new();
    for (date, note) in notes.into_iter().rev() {
        at = now.checked_sub(age(date)).unwrap_or(at).min(at);
        heard.push(Heard { at, note });
    }
    for heard in heard.into_iter().rev() {
        cues.push(heard);
    }
    cues.advance(now);
    if let Want::Deck(deck) = cues.want() {
        info!(deck, "goes on with the song from before the start");
    }
    cues
}

/// The notes of the day before `date` and of its own day, in order. A line that cannot be read is
/// left out: the end of the program may have cut it.
fn recorded(root: &Path, date: SystemTime) -> Vec<(SystemTime, Note)> {
    let mut notes = Vec::new();
    for day in [date - DAY, date] {
        let day = OffsetDateTime::from(day).date();
        let file = root.join("logs").join(format!("notes.{day}.txt"));
        match std::fs::read_to_string(&file) {
            Ok(text) => notes.extend(text.lines().filter_map(dated)),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => warn!(file = %file.display(), error = %e, "what was on is not known"),
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use ws_model::{Song, Track};

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
                        [[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 2\ntext = \"b\"";

    /// What is on at a time of 22 December 2026 with these files of notes.
    fn at(time: &str, files: &[(&str, &str)]) -> (Cues, Instant) {
        let folder = Folder::new(&format!("resume-{}", time.replace([':', '.'], "-")));
        for (day, text) in files {
            folder.write(&format!("logs/notes.2026-12-{day}.txt"), text);
        }
        let (date, _) = dated(&format!("2026-12-22T{time}Z 1 1 1")).unwrap();
        let now = Instant::now();
        (cues(&folder.0, now, date), now)
    }

    #[test]
    fn the_song_goes_on_where_it_would_be_without_the_restart() {
        // An earlier song, then deck 7 with eight taps at 150 beats a minute and two phrases. One
        // line was cut by the end of the program.
        let mut text = "2026-12-22T18:00:00Z 12 4 100  # deck 6\n".to_string();
        for tap in 0..8 {
            text += &format!("2026-12-22T19:00:0{:.1}Z 1 69 100\n", f64::from(tap) * 0.4);
            if tap == 0 {
                text += "2026-12-22T19:00:00Z 12 5 100  # deck 7\n";
            }
        }
        text += "2026-12-22T19:00:10Z 14 0 100  # main 1\n2026-12-22T19:00:1\
                 2026-12-22T19:00:20Z 14 1 100  # main 2\n2026-12-22T19:00:20Z 14 99 100\n";
        let (cues, now) = at("19:00:24.0", &[("22", &text)]);
        assert_eq!(cues.want(), Want::Deck(7));
        assert!((cues.tempo().unwrap().bpm - 150.0).abs() < 1e-3);
        let song = Song::from_toml(SONG).unwrap();
        let [main, second] = cues.stage(&song, now);
        let main = main.unwrap();
        assert_eq!(
            (main.phrase, second),
            (0, None),
            "the cut line took phrase 2 along"
        );
        assert!((main.seconds - 14.0 * 1.25).abs() < 1e-3, "{main:?}");
        assert!(song.track(Track::Main).len() == 2);
    }

    #[test]
    fn a_song_over_midnight_is_in_two_files() {
        let files = [
            ("21", "2026-12-21T23:59:50Z 12 4 100\n"),
            ("22", "2026-12-22T00:00:05Z 14 1 100\n"),
        ];
        let (cues, now) = at("00:00:06", &files);
        assert_eq!(cues.want(), Want::Deck(6));
        let [main, _] = cues.stage(&Song::from_toml(SONG).unwrap(), now);
        assert_eq!(main.map(|main| main.phrase), Some(1));
        assert!((main.unwrap().seconds - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ten_minutes_after_the_last_note_nothing_goes_on() {
        let files = [("22", "2026-12-22T19:00:00Z 12 4 100\n")];
        assert_eq!(at("19:10:00", &files).0.want(), Want::Deck(6));
        assert_eq!(at("19:10:01", &files).0.want(), Want::Alone);
        assert_eq!(
            at("18:59:00", &files).0.want(),
            Want::Deck(6),
            "the clock went back"
        );
        assert_eq!(at("19:00:02", &[]).0.want(), Want::Alone);
        let unreadable = [("22", "# nothing\nsoon 12 4 100\n0 deck 6\n")];
        assert_eq!(at("19:00:03", &unreadable).0.want(), Want::Alone);
    }
}
