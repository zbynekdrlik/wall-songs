//! When each phrase and each background of a song begins, in beats of the song in AbleSet.
//!
//! A song that has a course is led by its place in AbleSet. When the band goes back to the chorus,
//! the place goes back too, and what stands there in the course is on again.

use crate::background::Background;
use crate::song::Track;
use serde::Deserialize;

/// Beats of a song: more than anybody plays, so that a slip of the finger is found.
const MOST: f64 = 10_000.0;

/// `main = [[0, 1], [12.5, 3]]`: at beat 0 begins phrase 1, at beat 12.5 phrase 3. Each list goes
/// up. The number 0 takes away what is on in that track, and lets the background that is on get
/// [calm](crate::Calm).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Course {
    pub main: Vec<Step>,
    pub second: Vec<Step>,
    pub background: Vec<Step>,
}

/// What begins at a beat.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(from = "(f64, u16)")]
pub struct Step {
    pub beat: f64,
    pub number: u16,
}

impl From<(f64, u16)> for Step {
    fn from((beat, number): (f64, u16)) -> Step {
        Step { beat, number }
    }
}

impl Course {
    pub fn track(&self, track: Track) -> &[Step] {
        match track {
            Track::Main => &self.main,
            Track::Second => &self.second,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.background.is_empty() && !self.has_texts()
    }

    /// The background with which a song begins that has these: the first one in its course, from
    /// the first beat on, or else the one with the lowest number.
    pub fn first_background(&self, has: &[Background]) -> Option<u16> {
        let mut named = self.background.iter().map(|step| step.number);
        let first = named.find(|number| *number > 0);
        first.or_else(|| has.iter().map(|one| one.number).min())
    }

    /// Whether it leads the phrases. Those of both tracks go together.
    pub fn has_texts(&self) -> bool {
        !(self.main.is_empty() && self.second.is_empty())
    }

    /// What is wrong with it in a song that has these phrases and backgrounds.
    pub(crate) fn problem(&self, has: impl Fn(Option<Track>, u16) -> bool) -> Option<String> {
        let lists = [
            ("main", Some(Track::Main), &self.main),
            ("second", Some(Track::Second), &self.second),
            ("background", None, &self.background),
        ];
        lists.into_iter().find_map(|(name, track, steps)| {
            let mut before = None;
            steps.iter().find_map(|Step { beat, number }| {
                let place = format!("the course, {name} at beat {beat}");
                if !(0.0..=MOST).contains(beat) {
                    return Some(format!("{place}: a beat is from 0 to {MOST}"));
                }
                if before.replace(*beat).is_some_and(|before| before >= *beat) {
                    return Some(format!("{place}: the beats have to go up"));
                }
                if *number != 0 && !has(track, *number) {
                    return Some(format!("{place}: the song has no number {number} there"));
                }
                None
            })
        })
    }
}

/// How many of the steps have begun at this beat.
pub fn begun(steps: &[Step], beat: f64) -> usize {
    steps.partition_point(|step| step.beat <= beat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Song;

    const SONG: &str = "number = 900\ntitle = \"x\"\nbpm = 120\n[[main]]\nnumber = 1\ntext = \"a\"\n\
        [[main]]\nnumber = 3\ntext = \"b\"\n[[second]]\nnumber = 2\ntext = \"c\"\n\
        [[background]]\nnumber = 4\nloops = [{ live = \"waves\" }]\n[course]\n";

    fn course(lines: &str) -> Result<Course, String> {
        let song = Song::from_toml(&format!("{SONG}{lines}"));
        song.map(|song| song.course).map_err(|e| e.to_string())
    }

    #[test]
    fn a_song_begins_with_the_first_background_of_its_course_or_the_lowest_it_has() {
        let has = [4, 3, 7].map(|number| Background {
            number,
            loops: Vec::new(),
            lights: None,
        });
        let first = |steps: &[(f64, u16)]| {
            let background = steps.iter().copied().map(Step::from).collect();
            let course = Course {
                background,
                ..Course::default()
            };
            course.first_background(&has)
        };
        assert_eq!(first(&[(0.0, 7), (8.0, 3)]), Some(7));
        assert_eq!(first(&[(0.0, 0), (8.0, 4), (16.0, 3)]), Some(4), "calm");
        assert_eq!(first(&[(312.0, 0)]), Some(3));
        assert_eq!(first(&[]), Some(3));
        assert_eq!(Course::default().first_background(&[]), None);
    }

    #[test]
    fn a_song_that_the_slides_lead_can_have_a_course_too() {
        let song = SONG.replace("[[second]]\nnumber = 2\ntext = \"c\"\n", "");
        let course = |lines: &str| {
            let song = Song::from_toml(&format!("led_by = \"presenter\"\n{song}{lines}"));
            song.map(|song| (song.course.is_empty(), song.course.has_texts()))
                .map_err(|e| e.to_string())
        };
        assert_eq!(course(""), Ok((true, false)));
        assert_eq!(course("background = [[0, 4]]"), Ok((false, false)));
        assert_eq!(course("main = [[0, 1], [4, 0]]"), Ok((false, true)));
        assert!(course("second = [[0, 2]]").is_err());
    }

    #[test]
    fn a_course_says_what_begins_at_which_beat() {
        let lines = "main = [[0, 1], [12.5, 3], [16, 0], [20, 1]]\nsecond = [[14.25, 2]]\n\
                     background = [[0, 4]]";
        let course = course(lines).unwrap();
        let step = |beat, number| Step { beat, number };
        let main = [step(0.0, 1), step(12.5, 3), step(16.0, 0), step(20.0, 1)];
        assert_eq!(course.track(Track::Main), main);
        assert_eq!(course.track(Track::Second), [step(14.25, 2)]);
        assert_eq!(course.background, [step(0.0, 4)]);
        assert!(!course.is_empty());
    }

    #[test]
    fn the_texts_of_one_track_are_enough() {
        let has_texts = |lines| course(lines).unwrap().has_texts();
        assert!(has_texts("main = [[0, 1]]") && has_texts("second = [[0, 2]]"));
        assert!(!has_texts("background = [[0, 4]]"));
    }

    #[test]
    fn a_background_gets_calm_and_comes_back() {
        let steps = course("background = [[0, 4], [40.5, 0], [48, 4]]").unwrap();
        let expected = [(0.0, 4), (40.5, 0), (48.0, 4)].map(Step::from);
        assert_eq!(steps.background, expected);
    }

    #[test]
    fn a_song_without_a_course_has_an_empty_one() {
        assert!(course("").unwrap().is_empty());
        let without = SONG.replace("[course]", "");
        assert!(Song::from_toml(&without).unwrap().course.is_empty());
        for lines in [
            "main = [[0, 1]]",
            "second = [[0, 2]]",
            "background = [[0, 4]]",
        ] {
            assert!(!course(lines).unwrap().is_empty(), "{lines}");
        }
    }

    #[test]
    fn a_step_has_begun_from_its_beat_on() {
        let steps = course("main = [[4, 1], [12.5, 3]]").unwrap().main;
        let begun = [3.9, 4.0, 12.4, 12.5, 900.0].map(|beat| begun(&steps, beat));
        assert_eq!(begun, [0, 1, 1, 2, 2]);
    }

    #[test]
    fn what_could_not_be_played_is_refused() {
        let refused = |lines: &str| course(lines).unwrap_err();
        let cases = [
            (
                "main = [[4, 1], [4, 3]]",
                "song 900: the course, main at beat 4: the beats have to go up",
            ),
            (
                "main = [[4, 1], [3, 3]]",
                "song 900: the course, main at beat 3: the beats have to go up",
            ),
            (
                "main = [[0, 1], [4, 2]]",
                "song 900: the course, main at beat 4: the song has no number 2 there",
            ),
            (
                "second = [[1.5, 1]]",
                "song 900: the course, second at beat 1.5: the song has no number 1 there",
            ),
            (
                "background = [[0, 4], [8, 1]]",
                "song 900: the course, background at beat 8: the song has no number 1 there",
            ),
            (
                "main = [[-1, 1]]",
                "song 900: the course, main at beat -1: a beat is from 0 to 10000",
            ),
            (
                "main = [[nan, 1]]",
                "song 900: the course, main at beat NaN: a beat is from 0 to 10000",
            ),
        ];
        for (lines, expected) in cases {
            assert_eq!(refused(lines), expected);
        }
        assert!(course("main = [[10000, 1]]").is_ok());
        assert!(refused("other = []").contains("unknown field"));
    }
}
