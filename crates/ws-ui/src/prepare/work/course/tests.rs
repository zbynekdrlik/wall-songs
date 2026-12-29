use super::*;
use crate::prepare::work::is_timed;
use ws_api::prepare::course::{Heard, Passage};
use ws_api::prepare::sung::Words;
use ws_api::prepare::{Background, Lit, Phrase, Song, What};

const TEXTS: Row = Row::Texts;
const BELOW: Row = Row::Below;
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
        lights: None,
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
        ..Known::default()
    }
}

/// A row as `4 m1, 12 end, 20 s1`: the beat, and a phrase of the main or the second track, a
/// background or the end of a text.
fn told(steps: &[Step]) -> String {
    let one = |step: &Step| {
        let item = match step.item {
            Item::Phrase(Track::Main, number) => format!("m{number}"),
            Item::Phrase(Track::Second, number) => format!("s{number}"),
            Item::Background(number) => format!("b{number}"),
            Item::End => "end".into(),
            Item::Calm => "calm".into(),
        };
        format!("{} {item}", step.from)
    };
    steps.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn row(work: &Work, row: Row) -> String {
    told(&work.steps(&known(), row))
}

/// A song that has this course.
fn led(course: Course) -> Work {
    Work::new(Song { course, ..song() })
}

fn below() -> Work {
    Work::new(Song {
        second_below: true,
        ..song()
    })
}

#[test]
fn without_steps_of_its_own_a_song_shows_what_the_notes_began() {
    let work = Work::new(song());
    assert_eq!(row(&work, TEXTS), "4 m1, 12 m2, 16 end, 20 s1");
    assert_eq!(row(&work, BEHIND), "0 b1");
    assert!(!work.is_led(TEXTS) && !work.is_led(BEHIND));
    assert!(!work.unsaved() && work.draft().course.is_none());
    assert!(work.steps(&Known::default(), TEXTS).is_empty());
    assert_eq!(work.rows(), [BEHIND, TEXTS]);
}

#[test]
fn texts_that_take_turns_are_one_row_whatever_their_track() {
    let mut work = led(Course {
        main: vec![(4.0, 1), (12.0, 0), (16.0, 2), (24.0, 0), (30.0, 0)],
        second: vec![(8.0, 1), (16.0, 1), (24.0, 0)],
        ..Course::default()
    });
    // At 12 the main track is empty, and the second text goes on. At 16 both begin, and the
    // second one is seen; at 24 it goes.
    let expected = "4 m1, 8 s1, 16 m2, 16 s1, 24 end";
    assert_eq!(row(&work, TEXTS), expected);
    work.turn_into(&known(), TEXTS, 1, Item::Phrase(Track::Main, 5));
    let course = work.draft().course.unwrap();
    assert_eq!(course.main, [(4.0, 1), (8.0, 5), (16.0, 2)]);
    assert_eq!(course.second, [(16.0, 1), (24.0, 0)]);
    // The end of a text stands in the track of that text.
    work.turn_into(&known(), TEXTS, 3, Item::End);
    let course = work.draft().course.unwrap();
    assert_eq!(course.main[2..], [(16.0, 2), (16.0, 0), (24.0, 0)]);
    assert_eq!(course.second, []);
    // Where no text was before, it stands in the first one.
    work.turn_into(&known(), TEXTS, 0, Item::End);
    assert_eq!(work.draft().course.unwrap().main[0], (4.0, 0));
    assert!(row(&work, TEXTS).starts_with("4 end, 8 m5"));
}

#[test]
fn a_background_can_get_calm() {
    let known = known();
    let mut work = led(Course {
        background: vec![(0.0, 1), (40.0, 0)],
        ..Course::default()
    });
    assert_eq!(row(&work, BEHIND), "0 b1, 40 calm");
    assert!(
        !work.items(BEHIND).contains(&Item::Calm),
        "it is no background"
    );
    // What comes after the calm is the background after the one before it.
    assert_eq!(work.put(&known, BEHIND, 50.0), Some(2));
    assert_eq!(row(&work, BEHIND), "0 b1, 40 calm, 50 b2");
    work.turn_into(&known, BEHIND, 2, Item::Calm);
    work.drag(&known, BEHIND, 1, 36.1);
    let course = work.draft().course.unwrap();
    assert_eq!(course.background, [(0.0, 1), (36.0, 0), (50.0, 0)]);
    // It is not kept when there is nothing left to get calm.
    work.drop_background(1);
    assert!(!work.is_led(BEHIND));
    assert_eq!(work.draft().course.unwrap().background, []);
}

#[test]
fn a_song_with_a_strip_below_has_a_row_for_it() {
    let known = known();
    let mut work = below();
    assert_eq!(work.rows(), [BEHIND, TEXTS, BELOW]);
    assert_eq!(row(&work, TEXTS), "4 m1, 12 m2, 16 end");
    assert_eq!(row(&work, BELOW), "20 s1");
    assert_eq!(work.items(BELOW), [Item::Phrase(Track::Second, 1)]);
    assert_eq!(work.items(TEXTS).len(), 3);
    work.drag(&known, BELOW, 0, 21.0);
    let course = work.draft().course.unwrap();
    assert_eq!(course.main, [(4.0, 1), (12.0, 2), (16.0, 0)]);
    assert_eq!(course.second, [(21.0, 1)]);
    assert!(work.is_led(TEXTS) && work.is_led(BELOW));
    work.put(&known, BELOW, 30.0);
    work.turn_into(&known, BELOW, 1, Item::End);
    assert_eq!(work.draft().course.unwrap().second[1], (30.0, 0));
}

#[test]
fn the_first_change_takes_over_the_texts_or_the_backgrounds() {
    let known = known();
    let mut work = Work::new(song());
    work.drag(&known, TEXTS, 1, 13.0);
    let course = work.draft().course.unwrap();
    assert_eq!(course.main, [(4.0, 1), (13.0, 2), (16.0, 0)]);
    assert_eq!(course.second, [(20.0, 1)], "both tracks go together");
    assert!(
        course.background.is_empty(),
        "the notes still lead what is behind"
    );
    assert!(work.unsaved() && work.is_led(BELOW) && !work.is_led(BEHIND));
    // A film of a phrase is the same wherever it is in the song.
    assert_eq!(work.question(0, None).unwrap().draft.course, None);

    work.turn_into(&known, BEHIND, 0, Item::Background(2));
    assert_eq!(work.draft().course.unwrap().background, [(0.0, 2)]);
    work.leave(TEXTS);
    let course = work.draft().course.unwrap();
    assert_eq!((course.main.len(), course.second.len()), (0, 0));
    assert_eq!(row(&work, TEXTS), "4 m1, 12 m2, 16 end, 20 s1");
    work.leave(BEHIND);
    assert!(!work.unsaved());
}

#[test]
fn a_change_that_changes_nothing_leaves_the_song_to_the_notes() {
    let known = known();
    let mut work = Work::new(song());
    work.drag(&known, TEXTS, 1, 12.0);
    work.turn_into(&known, TEXTS, 1, Item::Phrase(Track::Main, 2));
    work.begin_at(&known, TEXTS, 1, 12.0);
    assert!(!work.is_led(TEXTS) && !work.unsaved());
}

#[test]
fn a_song_with_a_course_is_led_by_it() {
    let course = Course {
        second: vec![(2.0, 1)],
        ..Course::default()
    };
    let mut work = led(course.clone());
    assert_eq!(row(&work, TEXTS), "2 s1", "nothing of the notes is in it");
    work.drag(&known(), TEXTS, 0, 3.0);
    assert!(work.unsaved());
    work.restore_course();
    assert_eq!(work.course(&Known::default()), course);
    assert!(!work.unsaved());
}

#[test]
fn a_step_is_looked_at_when_its_text_has_come() {
    let item = Item::End;
    let steps = [4.0, 12.0, 16.0].map(|from| Step { from, item });
    let at = |place, stays| seen(&steps, place, stays, 3.0);
    let end = f64::INFINITY;
    assert_eq!([at(0, end), at(2, end)], [Some(7.0), Some(19.0)]);
    assert_eq!(at(1, end), Some(14.0), "half the way to the next one");
    assert_eq!(at(0, 2.0), Some(5.0), "or to where it ends by itself");
    assert_eq!(at(3, end), None);
}

#[test]
fn a_step_cannot_pass_the_ones_beside_it() {
    let item = Item::End;
    let steps = [4.0, 12.0, 16.0].map(|from| Step { from, item });
    let to = |place, to| dragged(&steps, TEXTS, place, to)[place].from;
    assert_eq!(to(1, 13.3), 13.25);
    assert_eq!(to(1, 13.32), 13.375, "an eighth of a beat for a text");
    assert_eq!(to(1, 1.0), 4.125);
    assert_eq!(to(1, 99.0), 15.875);
    assert_eq!(to(0, -5.0), 0.0);
    assert_eq!(to(2, 99.0), 99.0);
    assert_eq!(dragged(&steps, BEHIND, 1, 13.3)[1].from, 13.25);
    assert_eq!(dragged(&steps, BEHIND, 1, 1.0)[1].from, 4.25);
    assert_eq!(dragged(&steps, TEXTS, 7, 1.0), steps, "there is none");
    // The band can have begun three texts in one breath: the one between has nowhere to go.
    let close = [4.0, 4.05, 4.1].map(|from| Step { from, item });
    assert_eq!(dragged(&close, TEXTS, 1, 9.0), close);
}

#[test]
fn whoever_goes_along_with_the_singing_pushes_what_comes_next() {
    let known = known();
    let mut work = Work::new(song());
    assert_eq!(work.begin_at(&known, TEXTS, 0, 11.97), 0);
    assert_eq!(row(&work, TEXTS), "12 m1, 12.125 m2, 16 end, 20 s1");
    assert_eq!(work.begin_at(&known, TEXTS, 1, 17.0), 1);
    assert_eq!(row(&work, TEXTS), "12 m1, 17 m2, 17.125 end, 20 s1");
    work.begin_at(&known, TEXTS, 1, 3.0);
    let expected = "12 m1, 12.125 m2, 17.125 end, 20 s1";
    assert_eq!(
        row(&work, TEXTS),
        expected,
        "it does not go before the last one"
    );
    let before = work.clone();
    assert_eq!(work.begin_at(&known, TEXTS, 4, 3.0), 4);
    work.turn_into(&known, TEXTS, 4, Item::End);
    work.drop_step(&known, TEXTS, 4);
    assert_eq!(work, before, "there is none");
}

#[test]
fn a_step_that_goes_far_leaves_the_others_where_they_are() {
    let known = known();
    let mut work = Work::new(song());
    // Sixteen beats are not far yet.
    work.begin_at(&known, TEXTS, 0, 20.0);
    let expected = "20 m1, 20.125 m2, 20.25 end, 20.375 s1";
    assert_eq!(row(&work, TEXTS), expected);
    let mut work = Work::new(song());
    assert_eq!(work.begin_at(&known, TEXTS, 0, 60.0), 3);
    assert_eq!(row(&work, TEXTS), "12 m2, 16 end, 20 s1, 60 m1");
    assert_eq!(work.begin_at(&known, TEXTS, 3, 16.05), 2);
    // Beside another one it makes the same room as under a finger.
    assert_eq!(row(&work, TEXTS), "12 m2, 16 end, 16.125 m1, 20 s1");
}

#[test]
fn a_new_step_goes_on_with_the_next_text() {
    let known = known();
    let mut work = Work::new(song());
    let numbers = [1, 2, 5].map(|number| Item::Phrase(Track::Main, number));
    let second = Item::Phrase(Track::Second, 1);
    assert_eq!(work.items(TEXTS), [&numbers[..], &[second]].concat());
    // Beside another one there is no room: it is that one that is meant.
    assert_eq!(work.put(&known, TEXTS, 12.05), Some(1));
    assert!(!work.unsaved());
    assert_eq!(work.clone().put(&known, TEXTS, 12.125), Some(2));
    assert_eq!(work.put(&known, TEXTS, 18.0), Some(3));
    let expected = "4 m1, 12 m2, 16 end, 18 m5, 20 s1";
    assert_eq!(row(&work, TEXTS), expected, "after 2, which has ended");
    assert_eq!(work.put(&known, TEXTS, 24.0), Some(5));
    assert!(
        row(&work, TEXTS).ends_with("20 s1, 24 m1"),
        "from the first"
    );
    // As it followed before: after 1 came 2.
    assert_eq!(work.put(&known, TEXTS, 28.0), Some(6));
    assert!(row(&work, TEXTS).ends_with("24 m1, 28 m2"));
    assert_eq!(work.put(&known, TEXTS, 0.0), Some(0));
    assert!(row(&work, TEXTS).starts_with("0 m1, 4 m1"));
    assert_eq!(work.put(&known, BEHIND, 8.0), Some(1));
    assert_eq!(row(&work, BEHIND), "0 b1, 8 b2");
    let mut bare = Work::new(Song::default());
    assert_eq!(bare.put(&Known::default(), BEHIND, 8.0), None);
}

#[test]
fn the_last_step_stays_so_that_the_notes_do_not_lead_unasked() {
    let known = known();
    let mut work = below();
    for _ in 0..9 {
        work.drop_step(&known, TEXTS, 0);
    }
    assert_eq!(row(&work, TEXTS), "");
    work.drop_step(&known, BELOW, 0);
    assert_eq!(row(&work, BELOW), "20 s1");
    assert!(work.is_last_step(&known, TEXTS) && work.is_led(TEXTS));
    assert!(work.is_last_step(&known, BEHIND));
    work.drop_step(&known, BEHIND, 0);
    assert!(!work.is_led(BEHIND));
    let mut work = Work::new(song());
    for _ in 0..9 {
        work.drop_step(&known, TEXTS, 0);
    }
    assert_eq!(row(&work, TEXTS), "20 s1");
}

#[test]
fn a_phrase_can_end_before_the_next_step() {
    let mut song = song();
    song.phrases[1].beats = Some(3.0);
    let work = Work::new(song);
    assert_eq!(work.stays(Item::Phrase(Track::Main, 5)), Some(3.0));
    assert_eq!(work.stays(Item::Phrase(Track::Main, 1)), None);
    assert_eq!(work.stays(Item::Phrase(Track::Second, 5)), None);
    assert_eq!(
        (work.stays(Item::Background(1)), work.stays(Item::End)),
        (None, None)
    );
}

#[test]
fn the_page_says_when_the_song_was_played_and_why_there_is_no_sound() {
    let day = |zero: u64| format!("DAY {zero}");
    let heard = |wave: &[u8], foreign| Heard {
        zero: 7,
        wave: wave.to_vec(),
        foreign,
        ..Heard::default()
    };
    let told = |heard: Option<Heard>| played(heard.as_ref(), day);
    assert_eq!(told(Some(heard(&[1], false))), "Takto skladba hrala DAY 7.");
    let line = "Čiara ide v jej tempe.";
    let silent = format!("Skladba hrala naposledy DAY 7, zvuk z toho nie je. {line}");
    assert_eq!(told(Some(heard(&[], false))), silent);
    let foreign = told(Some(heard(&[], true)));
    assert!(foreign.starts_with("Skladba hrala DAY 7,") && foreign.ends_with(line));
    assert!(foreign.contains("iná hudba"), "{foreign}");
    let never = told(None);
    assert!(never.contains("30 dní nehrala") && never.ends_with(line));
}

#[test]
fn what_nobody_has_heard_is_named() {
    let passages = [
        ("Intro", 0.0),
        ("Verse", 8.0),
        ("Chorus", 24.0),
        ("End", 40.0),
    ];
    let passages = passages.map(|(name, beat)| Passage {
        name: name.into(),
        beat,
    });
    let names = |parts: &[(f64, f64)]| {
        let known = Known {
            passages: passages.to_vec(),
            heard: Some(Heard {
                parts: parts.to_vec(),
                ..Heard::default()
            }),
            ..Known::default()
        };
        let names = unheard(&known).into_iter().map(|one| one.name.clone());
        names.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&[(0.0, 60.0)]), "");
    assert_eq!(names(&[]), "Intro Verse Chorus End");
    // What was played up to its middle counts; the last one is as long as nobody knows.
    assert_eq!(names(&[(0.0, 16.0), (44.0, 45.0)]), "Chorus");
    assert_eq!(names(&[(3.0, 15.9), (32.0, 43.9)]), "Verse End");
    let nobody = Known {
        passages: passages.to_vec(),
        ..Known::default()
    };
    assert_eq!(unheard(&nobody).len(), 0, "that is said in another place");
}

#[test]
fn a_background_that_goes_is_taken_out_of_the_course() {
    let course = Course {
        background: vec![(0.0, 1), (8.0, 2), (16.0, 1)],
        ..Course::default()
    };
    let new = || led(course.clone());
    let steps = |work: &Work| work.course(&Known::default()).background;
    let mut work = new();
    work.drop_background(1);
    assert_eq!(steps(&work), [(8.0, 2)]);
    assert_eq!(work.draft().course.unwrap().background, [(8.0, 2)]);
    work.restore_backgrounds();
    assert_eq!(steps(&work), course.background);
    assert!(!work.unsaved());

    // The course as it was needs the background that is gone.
    work.drop_background(1);
    work.restore_course();
    assert_eq!(steps(&work), course.background);
    assert!(!work.unsaved());
    // Without that, other changes of the backgrounds stay.
    work.light(1, vec![Lit::default()]);
    work.restore_course();
    assert!(work.unsaved());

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
    let item = Item::Background(1);
    let steps = [4.0, 12.5].map(|from| Step { from, item });
    let on = [0.0, 4.0, 12.4, 12.5, 90.0].map(|beat| on(&steps, beat));
    assert_eq!(on, [None, Some(0), Some(0), Some(1), Some(1)]);
}

#[test]
fn the_wave_goes_up_and_down_from_the_middle() {
    assert_eq!(wave(&[0, 255, 51]), "0,100 1,0 2,80 2,120 1,200 0,100");
    assert_eq!(wave(&[]), "");
}

#[test]
fn the_texts_go_where_they_are_sung_and_the_backgrounds_stay() {
    let known = known();
    let mut work = Work::new(song());
    let asked = work.course(&known);
    let words = |track, number, count: usize| Words {
        track,
        number,
        sung: vec![0.5; count],
    };
    let timed = Timed {
        course: Course {
            main: vec![(3.5, 1), (12.25, 2), (16.0, 0)],
            second: vec![(19.75, 1)],
            background: Vec::new(),
        },
        unsure: Vec::new(),
        words: vec![
            words(Track::Main, 1, 2),
            // Somebody has written another text meanwhile, and one phrase is gone.
            words(Track::Main, 2, 3),
            words(Track::Main, 77, 2),
        ],
    };
    assert!(work.take_timed(&known, &asked, &timed));
    assert_eq!(row(&work, TEXTS), "3.5 m1, 12.25 m2, 16 end, 19.75 s1");
    assert_eq!(row(&work, BEHIND), "0 b1");
    assert!(work.is_led(TEXTS) && !work.is_led(BEHIND) && work.unsaved());
    let is_timed: Vec<bool> = work.phrases().iter().map(is_timed).collect();
    assert!(is_timed[0] && !is_timed[1..].contains(&true));
    let changes = work.draft().changes;
    assert_eq!((changes.len(), changes[0].number), (1, 1));
    assert_eq!(changes[0].sung, Some(vec![0.5, 0.5]));
    // What somebody has changed since he asked is not lost.
    work.drag(&known, TEXTS, 0, 5.0);
    let before = work.draft();
    assert!(!work.take_timed(&known, &asked, &timed));
    assert_eq!(work.draft(), before);
}

#[test]
fn a_text_that_was_not_heard_is_marked_until_somebody_moves_it() {
    let known = known();
    let mut work = below();
    let unsure = [
        (Track::Main, 4.0),
        (Track::Second, 20.0),
        (Track::Main, 16.0),
    ];
    let marked = |work: &Work, row| {
        let steps = work.steps(&known, row).into_iter();
        steps
            .map(|step| is_unsure(&step, &unsure))
            .collect::<Vec<_>>()
    };
    // An end is not sung.
    assert_eq!(marked(&work, TEXTS), [true, false, false]);
    assert_eq!(marked(&work, BELOW), [true]);
    let next = |work: &Work, beat| next_of(work, &known, &unsure, beat);
    assert_eq!(next(&work, 0.0), Some((TEXTS, 0)));
    assert_eq!(next(&work, 4.0), Some((BELOW, 0)));
    assert_eq!(
        next(&work, 20.0),
        Some((TEXTS, 0)),
        "from the beginning again"
    );
    work.drag(&known, TEXTS, 0, 5.0);
    assert_eq!(marked(&work, TEXTS), [false; 3]);
    assert_eq!(next(&work, 20.0), Some((BELOW, 0)));
    work.drag(&known, BELOW, 0, 21.0);
    assert_eq!(next(&work, 0.0), None);
}

#[test]
fn a_text_whose_time_is_in_the_band_s_set_stays_where_it_is() {
    let known = known();
    let mut song = song();
    song.course = Course {
        main: vec![(4.0, 1), (5.0, 2), (12.0, 0), (30.0, 2)],
        second: vec![(20.0, 1)],
        background: vec![(4.0, 1)],
    };
    song.by_set = Some(vec![(Track::Main, 5.0)]);
    let mut work = Work::new(song.clone());
    let by_set = |work: &Work, row| {
        let steps = work.steps(&known, row).into_iter();
        steps.map(|step| work.is_by_set(&step)).collect::<Vec<_>>()
    };
    assert_eq!(by_set(&work, TEXTS), [true, false, false, true, true]);
    assert_eq!(by_set(&work, BEHIND), [false], "only texts are sung");

    work.drag(&known, TEXTS, 0, 2.0);
    work.turn_into(&known, TEXTS, 4, Item::End);
    work.drop_step(&known, TEXTS, 3);
    // The one before it has no room to make.
    assert_eq!(work.begin_at(&known, TEXTS, 2, 20.0), 2);
    assert_eq!(work.begin_at(&known, TEXTS, 1, 20.0), 1);
    assert!(!work.unsaved());

    // The others move, and what is new belongs to nobody yet.
    assert_eq!(work.begin_at(&known, TEXTS, 1, 6.0), 1);
    assert_eq!(work.begin_at(&known, TEXTS, 2, 19.5), 2);
    work.drag(&known, BEHIND, 0, 0.0);
    assert_eq!(work.put(&known, TEXTS, 40.0), Some(5));
    let now = "4 m1, 6 m2, 19.5 end, 20 s1, 30 m2, 40 m5";
    assert_eq!(row(&work, TEXTS), now);
    assert_eq!(row(&work, BEHIND), "0 b1");
    assert_eq!(
        by_set(&work, TEXTS),
        [true, false, false, true, true, false]
    );

    // Without the course the notes lead the song, and nothing goes by the set.
    work.leave(TEXTS);
    song.course.main = known.heard.as_ref().unwrap().course.main.clone();
    assert!(!by_set(&work, TEXTS).contains(&true));
    song.by_set = None;
    assert!(!by_set(&Work::new(song), TEXTS).contains(&true));
}
