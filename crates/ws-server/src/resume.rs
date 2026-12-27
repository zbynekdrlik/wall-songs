//! After a restart in the middle of a song: what was recorded before it says what is on.

use crate::input::{Arrived, Input};
use crate::recording::{DAY, Kept, kept};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use ws_rig::presenter::{Presentation, Slide};

/// So long after the last note or the last new slide the song is over, and nothing goes on.
const OVER: Duration = Duration::from_secs(600);

/// What was on when wall-songs ended.
#[derive(Debug, Default)]
pub struct Before {
    pub list: Vec<Arrived>,
    /// What is known of the presentation that was on last, until Presenter tells all of it.
    pub live: Option<Arc<Presentation>>,
}

/// What was recorded in `root` as if this program had heard it; `now` and `date` are the same
/// moment. Empty when the last new thing in it is too old.
pub fn before(root: &Path, now: Instant, date: SystemTime) -> Before {
    let Kept {
        list: recorded,
        mut texts,
        starts,
    } = kept(root, date - DAY, date);
    // What came after `date` comes from a clock that was set back since.
    let age = |at: SystemTime| date.duration_since(at).unwrap_or_default();
    // Where AbleSet is does not say that anything is on, and Presenter tells its slide again after
    // every start. When the last start is not known, every slide can be such a one.
    let (mut last, mut slide, mut is_after_start) = (None, None, false);
    for (i, (at, input)) in recorded.iter().enumerate() {
        is_after_start |= starts.contains(&i);
        let news = match input {
            Input::Place(_) | Input::Away => false,
            // Its id was not recorded.
            Input::Slide(Slide {
                presentation, text, ..
            }) => {
                let on = Some((presentation, text));
                let before = std::mem::replace(&mut slide, on);
                if std::mem::take(&mut is_after_start) {
                    before.is_some() && before != on && !text.is_empty()
                } else {
                    before != on || starts.first().is_some_and(|start| *start <= i)
                }
            }
            _ => true,
        };
        // What was recorded after it cannot be older: one of the two has the time of a wrong
        // clock. Rather nothing is on then than an old song.
        last = if news {
            Some(*at)
        } else {
            last.map(|last: SystemTime| last.min(*at))
        };
    }
    if last.is_none_or(|at| age(at) > OVER) {
        return Before::default();
    }
    let on = recorded.iter().rev().find_map(|(_, input)| match input {
        Input::Slide(slide) => slide.presentation.clone(),
        _ => None,
    });
    let live = texts.iter().position(|text| Some(&text.id) == on.as_ref());
    // From the last one back. The clock of this program may not reach before the start of the
    // computer: what was earlier is then as old as it can be.
    let mut at = now;
    let mut list = Vec::new();
    for (date, mut input) in recorded.into_iter().rev() {
        at = now.checked_sub(age(date)).unwrap_or(at).min(at);
        if let Input::Slide(slide) = &mut input {
            // Only its text was recorded.
            slide.id = None;
        }
        list.push(Arrived { at, input });
    }
    list.reverse();
    Before {
        list,
        live: live.map(|live| Arc::new(texts.swap_remove(live))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::{Cues, Want};
    use crate::decks::Decks;
    use crate::library::{InFile, Index, Key};
    use crate::recording::dated;
    use crate::testing::Folder;
    use ws_model::motion::Uses;
    use ws_model::{Playing, Song, Track};

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n\
                        [[main]]\nnumber = 1\ntext = \"a\"\n[[main]]\nnumber = 2\ntext = \"b\"";

    /// The songs 900 and 901 of the decks 6 and 7 have phrases.
    fn index() -> Index {
        let file = |number: u16| {
            let (key, has_phrases) = (Key::File(number.to_string().into()), true);
            (
                number,
                InFile {
                    key,
                    has_phrases,
                    backgrounds: Arc::default(),
                    course: Arc::default(),
                    colours: ws_model::Colours::default(),
                },
            )
        };
        Index {
            decks: Decks::parse("6 = 900\n7 = 901").unwrap(),
            songs: [file(900), file(901)].into(),
            ..Index::default()
        }
    }

    /// What there is at a time of 22 December 2026 with these files.
    fn read(time: &str, files: &[(&str, &str)]) -> (Before, Instant) {
        let folder = Folder::new(&format!("resume-{}", time.replace([':', '.'], "-")));
        for (day, text) in files {
            folder.write(&format!("logs/notes.2026-12-{day}.txt"), text);
        }
        let line = format!("2026-12-22T{time}Z 1 1 1");
        let (date, _) = dated(&line, &mut Vec::new()).unwrap();
        let now = Instant::now();
        (before(&folder.0, now, date), now)
    }

    /// The same as the engine makes of it.
    fn at(time: &str, files: &[(&str, &str)]) -> (Cues, Instant) {
        let (before, now) = read(time, files);
        let mut cues = Cues::default();
        for arrived in before.list {
            cues.push(arrived);
        }
        cues.advance(now, &index());
        (cues, now)
    }

    fn want(time: &str, files: &[(&str, &str)]) -> Want {
        at(time, files).0.want(&index())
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
        let want = cues.want(&index());
        assert_eq!(want, Want::Phrases(901));
        assert!((cues.tempo().unwrap().bpm - 150.0).abs() < 1e-3);
        let song = Song::from_toml(SONG).unwrap();
        let [main, second] = cues.stage(&want, &song, now);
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
        let want = cues.want(&index());
        assert_eq!(want, Want::Phrases(900));
        let [main, _] = cues.stage(&want, &Song::from_toml(SONG).unwrap(), now);
        assert_eq!(main.map(|main| main.phrase), Some(1));
        assert!((main.unwrap().seconds - 1.0).abs() < 1e-6);
    }

    #[test]
    fn ten_minutes_after_the_last_note_nothing_goes_on() {
        let files = [("22", "2026-12-22T19:00:00Z 12 4 100\n")];
        assert_eq!(want("19:10:00", &files), Want::Phrases(900));
        assert_eq!(want("19:10:01", &files), Want::Alone);
        assert_eq!(
            want("18:59:00", &files),
            Want::Phrases(900),
            "the clock went back"
        );
        assert_eq!(want("19:00:02", &[]), Want::Alone);
        let unreadable = [("22", "# nothing\nsoon 12 4 100\n0 deck 6\n")];
        assert_eq!(want("19:00:03", &unreadable), Want::Alone);
    }

    /// It tells it after every start, also long after the last song.
    #[test]
    fn what_presenter_tells_again_does_not_bring_an_old_song_back() {
        let before = "2026-12-22T18:00:00Z text 163 Haj\n2026-12-22T19:00:00Z 12 4 100\n\
                      # start\n2026-12-22T19:15:00Z text 163 ";
        let want = |text: &str| want("19:20:00", &[("22", &format!("{before}{text}\n"))]);
        assert_eq!(want("Haj"), Want::Alone);
        let (id, number) = (Some("163".to_string()), Some(163));
        assert_eq!(want("Radujme sa!"), Want::Text { id, number });
    }

    /// Versions before 1.1.3 did not write where they started.
    #[test]
    fn without_a_known_start_the_same_text_is_no_news() {
        let text = "2026-12-22T18:00:00Z text 163 Haj\n2026-12-22T19:00:00Z 12 4 100\n\
                    2026-12-22T19:15:00Z text 163 Haj\n# start\n";
        assert_eq!(want("19:20:00", &[("22", text)]), Want::Alone);
    }

    #[test]
    fn nothing_on_after_a_start_is_no_news() {
        let text = "2026-12-22T18:00:00Z text 163 Haj\n2026-12-22T19:00:00Z 12 4 100\n\
                    # start\n2026-12-22T19:15:00Z text -\n";
        assert_eq!(want("19:20:00", &[("22", text)]), Want::Alone);
    }

    #[test]
    fn the_same_text_once_more_is_a_new_slide_when_nobody_started() {
        let text =
            "# start\n2026-12-22T18:00:00Z text 163 Haj\n2026-12-22T19:15:00Z text 163 Haj\n";
        let (id, number) = (Some("163".to_string()), Some(163));
        assert_eq!(want("19:20:00", &[("22", text)]), Want::Text { id, number });
    }

    /// The slide before it can be older than what is read here.
    #[test]
    fn the_first_slide_after_a_start_is_no_news_when_none_is_known_before() {
        for slide in ["163 Haj", "-"] {
            let text = format!(
                "2026-12-22T19:00:00Z 12 4 100\n# start\n2026-12-22T19:15:00Z text {slide}\n"
            );
            assert_eq!(want("19:20:00", &[("22", &text)]), Want::Alone, "{slide}");
        }
    }

    #[test]
    fn a_clock_that_was_wrong_does_not_bring_an_old_song_back() {
        let text = "2026-12-22T21:59:00Z text 163 Haj\n2026-12-22T22:00:00Z 12 4 100\n\
                    # start\n2026-12-22T19:20:00Z text 163 Haj\n";
        assert_ne!(want("19:29:00", &[("22", text)]), Want::Alone);
        assert_eq!(want("19:40:00", &[("22", text)]), Want::Alone);
    }

    #[test]
    fn a_slide_goes_on_with_the_text_that_was_recorded() {
        let text = "2026-12-22T19:00:00Z text 163 Haj\n\
                    2026-12-22T19:00:05Z text oznam Vitajte\n\
                    2026-12-22T19:00:10Z text 163 Radujme sa!\\nVeseľme sa!\n\
                    2026-12-22T19:00:12Z tap off\n\
                    2026-12-22T19:00:13Z tap on\n\
                    2026-12-22T19:00:14Z tap text 163 Haj\n\
                    2026-12-22T19:00:15Z tap type 163 Silno\n";
        let (before, now) = read("19:00:16", &[("22", text)]);
        assert_eq!(before.list.len(), 7);
        let live = before.live.unwrap();
        assert_eq!((&*live.id, live.number), ("163", Some(163)));
        assert!(live.pages.iter().any(|page| page.text == "Haj"));
        let mut cues = Cues::default();
        for arrived in before.list {
            cues.push(arrived);
        }
        cues.advance(now, &index());
        let want = cues.want(&index());
        let (id, number) = (Some("163".to_string()), Some(163));
        assert_eq!(want, Want::Text { id, number });
        // Presenter tells after the restart what is on there, which is no news.
        let song = crate::texts::song_of(&live, None, &Uses::default(), &[], &[]);
        let on =
            |cues: &Cues, want: &Want, at| -> Option<Playing> { cues.stage(want, &song, at)[0] };
        let tapped = on(&cues, &want, now).unwrap();
        assert_eq!(song.main[tapped.phrase].text, "Haj");
        assert!((tapped.seconds - 2.0).abs() < 1e-6, "{tapped:?}");
        let mut tell = |seconds, id: &str, text: &str| {
            let at = now + Duration::from_secs(seconds);
            let slide = Slide {
                presentation: Some("a1".into()),
                number: Some(163),
                id: Some(id.into()),
                text: text.into(),
                ..Slide::default()
            };
            let input = Input::Slide(slide);
            cues.push(Arrived { at, input });
            cues.advance(at, &index());
            let on = on(&cues, &cues.want(&index()), at).unwrap();
            (song.main[on.phrase].text.clone(), on.seconds)
        };
        let (text, seconds) = tell(1, "s2", "Radujme sa!\nVeseľme sa!");
        assert_eq!(text, "Haj");
        assert!((seconds - 3.0).abs() < 1e-6, "{seconds}");
        // The next one is news, also the same one again.
        assert_eq!(tell(2, "s1", "Haj"), ("Haj".into(), 0.0));
    }

    #[test]
    fn where_ableset_was_is_known_but_does_not_make_a_song_last_longer() {
        let song = "2026-12-22T19:00:00Z 12 4 100\n2026-12-22T19:00:01Z at 900 8 120\n\
                    2026-12-22T19:00:02Z 14 0 100\n";
        let (cues, now) = at("19:00:03", &[("22", song)]);
        let part = ws_model::Part {
            from: 10.0,
            to: 11.0,
            motion: Uses::default(),
        };
        let song_with_part = Song {
            part: vec![part],
            ..Song::from_toml(SONG).unwrap()
        };
        let [on, _] = cues.stage(&Want::Phrases(900), &song_with_part, now);
        assert_eq!(on.unwrap().part, Some(0), "it began at beat 10");
        let later = format!("{song}2026-12-22T19:09:00Z at -\n");
        assert_eq!(want("19:11:00", &[("22", &later)]), Want::Alone);
    }
}
