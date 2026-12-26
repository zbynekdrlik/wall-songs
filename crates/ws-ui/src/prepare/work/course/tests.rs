use super::*;
use ws_api::prepare::course::{Heard, Passage};
use ws_api::prepare::{Background, Lit, Phrase, Song, What};

const MAIN: Row = Row::Text(Track::Main);
const SECOND: Row = Row::Text(Track::Second);
const BEHIND: Row = Row::Background;

/// Phrases 1, 2 and 5 on the main track and 1 on the second one, backgrounds 1 and 2.
fn song() -> Song {
    let phrase = |track, number| Phrase {
        track,
        number,
        text: "Radujme sa!".into(),
        ..Phrase::default()
    };
    let background = |number| Background {
        number,
        loops: vec![Lit {
            what: What::Live("rays".into()),
            ..Lit::default()
        }],
    };
    Song {
        number: 900,
        phrases: vec![
            phrase(Track::Main, 1),
            phrase(Track::Main, 5),
            phrase(Track::Main, 2),
            phrase(Track::Second, 1),
        ],
        backgrounds: vec![background(1), background(2)],
        ..Song::default()
    }
}

/// The song was played once; one text and one background of that time are not there any more.
fn known() -> Known {
    Known {
        passages: vec![
            Passage {
                name: "Sloha".into(),
                beat: 0.0,
            },
            Passage {
                name: "Refrén".into(),
                beat: 32.0,
            },
        ],
        heard: Some(Heard {
            to: 60.5,
            course: Course {
                main: vec![(4.0, 1), (8.0, 7), (12.0, 2), (16.0, 0)],
                second: vec![(20.0, 1)],
                background: vec![(0.0, 1), (32.0, 9)],
            },
            ..Heard::default()
        }),
    }
}

fn main_of(work: &Work) -> Vec<Step> {
    work.steps(&known(), MAIN)
}

#[test]
fn without_steps_of_its_own_a_song_shows_what_the_notes_began() {
    let work = Work::new(song());
    assert_eq!(main_of(&work), [(4.0, 1), (12.0, 2), (16.0, 0)]);
    let all = work.course(&known());
    assert_eq!(all.second, [(20.0, 1)]);
    assert_eq!(all.background, [(0.0, 1)]);
    assert!(!work.is_led(MAIN) && !work.is_led(BEHIND));
    assert!(!work.unsaved() && work.draft().course.is_none());
    assert!(work.steps(&Known::default(), MAIN).is_empty());
}

#[test]
fn the_first_change_takes_over_the_texts_or_the_backgrounds() {
    let known = known();
    let mut work = Work::new(song());
    work.drag(&known, MAIN, 1, 13.0);
    let course = work.draft().course.unwrap();
    assert_eq!(course.main, [(4.0, 1), (13.0, 2), (16.0, 0)]);
    assert_eq!(
        course.second,
        [(20.0, 1)],
        "both kinds of texts go together"
    );
    assert!(
        course.background.is_empty(),
        "the notes still lead what is behind"
    );
    assert!(work.unsaved() && work.is_led(SECOND) && !work.is_led(BEHIND));
    // A film of a phrase is the same wherever it is in the song.
    assert_eq!(work.question(0, None).unwrap().draft.course, None);

    work.turn_into(&known, BEHIND, 0, 2);
    assert_eq!(work.draft().course.unwrap().background, [(0.0, 2)]);
    work.leave_to_notes(SECOND);
    let course = work.draft().course.unwrap();
    assert_eq!((course.main.len(), course.second.len()), (0, 0));
    assert_eq!(main_of(&work)[1], (12.0, 2), "as the notes began it");
    work.leave_to_notes(BEHIND);
    assert!(!work.unsaved());
}

#[test]
fn a_song_with_a_course_is_led_by_it() {
    let course = Course {
        second: vec![(2.0, 1)],
        ..Course::default()
    };
    let mut work = Work::new(Song {
        course: course.clone(),
        ..song()
    });
    assert!(work.is_led(MAIN));
    assert!(
        main_of(&work).is_empty(),
        "nothing of the notes is mixed into it"
    );
    work.drag(&known(), SECOND, 0, 3.0);
    assert!(work.unsaved());
    work.restore_course();
    assert_eq!(work.course(&Known::default()), course);
    assert!(!work.unsaved());
}

#[test]
fn a_step_cannot_pass_the_ones_beside_it() {
    let steps = [(4.0, 1), (12.0, 2), (16.0, 0)];
    let to = |place, to| dragged(&steps, MAIN, place, to)[place].0;
    assert_eq!(to(1, 13.3), 13.25);
    assert_eq!(to(1, 13.32), 13.375, "an eighth of a beat for a text");
    assert_eq!(to(1, 1.0), 4.125);
    assert_eq!(to(1, 99.0), 15.875);
    assert_eq!(to(0, -5.0), 0.0);
    assert_eq!(to(2, 99.0), 99.0);
    assert_eq!(dragged(&steps, BEHIND, 1, 13.3)[1].0, 13.25);
    assert_eq!(dragged(&steps, BEHIND, 1, 1.0)[1].0, 4.25);
    assert_eq!(dragged(&steps, MAIN, 7, 1.0), steps, "there is none");
    // The band can have begun three texts in one breath: the one between has nowhere to go.
    let close = [(4.0, 1), (4.05, 2), (4.1, 5)];
    assert_eq!(dragged(&close, MAIN, 1, 9.0), close);
}

#[test]
fn whoever_goes_along_with_the_singing_pushes_what_comes_next() {
    let known = known();
    let mut work = Work::new(song());
    work.begin_at(&known, MAIN, 0, 11.97);
    assert_eq!(main_of(&work), [(12.0, 1), (12.125, 2), (16.0, 0)]);
    work.begin_at(&known, MAIN, 1, 17.0);
    assert_eq!(main_of(&work), [(12.0, 1), (17.0, 2), (17.125, 0)]);
    work.begin_at(&known, MAIN, 1, 3.0);
    assert_eq!(
        main_of(&work)[1],
        (12.125, 2),
        "it does not go before the last one"
    );
    let before = work.clone();
    work.begin_at(&known, MAIN, 3, 3.0);
    work.turn_into(&known, MAIN, 3, 1);
    work.drop_step(&known, MAIN, 3);
    assert_eq!(work, before, "there is none");
}

#[test]
fn a_new_step_goes_on_with_the_next_text() {
    let known = known();
    let mut work = Work::new(song());
    assert_eq!(work.numbers(MAIN), [1, 2, 5]);
    // Beside another one there is no room: it is that one that is meant.
    assert_eq!(work.put(&known, MAIN, 12.05), Some(1));
    assert!(!work.unsaved());
    assert_eq!(work.put(&known, MAIN, 18.0), Some(3));
    let expected = [(4.0, 1), (12.0, 2), (16.0, 0), (18.0, 5)];
    assert_eq!(main_of(&work), expected, "after 2, which 0 took away");
    assert_eq!(work.put(&known, MAIN, 24.0), Some(4));
    assert_eq!(main_of(&work)[4], (24.0, 1), "and again from the first one");
    assert_eq!(work.put(&known, MAIN, 0.0), Some(0));
    assert_eq!(main_of(&work)[0], (0.0, 1));
    assert_eq!(work.put(&known, BEHIND, 8.0), Some(1));
    assert_eq!(work.steps(&known, BEHIND), [(0.0, 1), (8.0, 2)]);
    let mut bare = Work::new(Song::default());
    assert_eq!(bare.put(&Known::default(), BEHIND, 8.0), None);
}

#[test]
fn the_last_step_stays_so_that_the_notes_do_not_lead_unasked() {
    let known = known();
    let mut work = Work::new(song());
    for _ in 0..9 {
        work.drop_step(&known, MAIN, 0);
    }
    assert!(main_of(&work).is_empty());
    work.drop_step(&known, SECOND, 0);
    assert_eq!(work.steps(&known, SECOND), [(20.0, 1)]);
    assert!(work.is_last_step(&known, MAIN) && work.is_led(MAIN));
    assert!(work.is_last_step(&known, BEHIND));
    work.drop_step(&known, BEHIND, 0);
    assert!(!work.is_led(BEHIND));
}

#[test]
fn a_background_that_goes_is_taken_out_of_the_course() {
    let course = Course {
        background: vec![(0.0, 1), (8.0, 2), (16.0, 1)],
        ..Course::default()
    };
    let new = || {
        Work::new(Song {
            course: course.clone(),
            ..song()
        })
    };
    let steps = |work: &Work| work.course(&Known::default()).background;
    let mut work = new();
    work.drop_background(1);
    assert_eq!(steps(&work), [(8.0, 2)]);
    assert_eq!(work.draft().course.unwrap().background, [(8.0, 2)]);
    work.restore_course();
    assert_eq!(steps(&work), [(8.0, 2)], "it would begin nothing there");
    work.restore_backgrounds();
    assert_eq!(steps(&work), course.background);
    assert!(!work.unsaved());

    let mut work = new();
    work.take_down(2, 0);
    assert_eq!(steps(&work), [(0.0, 1), (16.0, 1)]);
    let mut work = new();
    work.light(1, vec![Lit::default()]);
    assert_eq!(steps(&work), course.background, "it has only other lights");
    work.light(1, Vec::new());
    assert_eq!(steps(&work), [(8.0, 2)]);
}

#[test]
fn a_person_reads_where_in_the_song_something_is() {
    assert_eq!(time(0.0, 120.0), "0:00,0");
    assert_eq!(time(144.9, 120.0), "1:12,5");
    assert_eq!(time(119.95, 120.0), "1:00,0", "never sixty seconds");
    let known = known();
    assert_eq!(passage(&known, 31.9), Some("Sloha"));
    assert_eq!(passage(&known, 32.0), Some("Refrén"));
    assert_eq!(passage(&Known::default(), 32.0), None);
}

#[test]
fn all_that_is_known_of_a_song_has_room() {
    let none = Course::default();
    assert_eq!(whole(&Known::default(), &none), 64.0);
    assert_eq!(whole(&known(), &none), 61.0);
    let long = Course {
        second: vec![(90.0, 1)],
        ..none.clone()
    };
    assert_eq!(whole(&known(), &long), 98.0);
    let mut later = known();
    later.passages[1].beat = 80.0;
    assert_eq!(whole(&later, &none), 96.0);
}

#[test]
fn a_step_is_on_until_the_next_one() {
    let steps = [(4.0, 1), (12.5, 2)];
    let on = [0.0, 4.0, 12.4, 12.5, 90.0].map(|beat| on(&steps, beat));
    assert_eq!(on, [None, Some(0), Some(0), Some(1), Some(1)]);
}

#[test]
fn the_wave_goes_up_and_down_from_the_middle() {
    assert_eq!(wave(&[0, 255, 51]), "0,100 1,0 2,80 2,120 1,200 0,100");
    assert_eq!(wave(&[]), "");
}
