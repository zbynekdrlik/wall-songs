use super::*;
use crate::SoundState;
use crate::{
    Backgrounds, Engine, Event, EventState, Lights, Link, Midi, Output, PowerState, Presenter,
    Recording, Show, Sound, Spout, Wall,
};

/// Everything as it should be.
fn fine() -> Status {
    let engine = Engine {
        state: EngineState::Drawing,
        fps: 60,
        ..Engine::default()
    };
    let output = Output {
        state: OutputState::Sending,
        rate: Some(60.0),
        ..Output::default()
    };
    let link = Link {
        with: "ableton:37000".into(),
        state: LinkState::Up,
        error: None,
    };
    let midi = Midi {
        state: MidiState::Open,
        link: Some(link),
        ..Midi::default()
    };
    let state = PresenterState::Connected;
    let presenter = Presenter {
        state,
        ..Presenter::default()
    };
    let sound = Sound {
        state: SoundState::Hearing,
        ..Sound::default()
    };
    Status {
        engine,
        output,
        midi,
        presenter,
        sound,
        ..Status::default()
    }
}

fn song(number: u16, readiness: Readiness) -> EventSong {
    EventSong {
        number,
        title: "Koleda".into(),
        bpm: Some(127.0),
        readiness,
    }
}

/// The weight and the sentence of everything that is wrong after this change.
fn after(change: impl FnOnce(&mut Status)) -> Vec<(Health, String)> {
    let mut status = fine();
    change(&mut status);
    let troubles = status.troubles();
    let first = troubles.first();
    assert_eq!(status.health(), first.map_or(Health::Ok, |t| t.health));
    let headline = first.map_or("Obraz sa vysiela", |trouble| trouble.what);
    assert_eq!(status.headline(), headline);
    let told = |trouble: &Trouble| (trouble.health, trouble.sentence());
    troubles.iter().map(told).collect()
}

fn one(health: Health, sentence: &str) -> Vec<(Health, String)> {
    vec![(health, sentence.into())]
}

#[test]
fn nothing_is_wrong_when_the_picture_goes_out_and_everything_can_come_in() {
    assert_eq!(after(|_| {}), []);
    // What the configuration does not ask for is no trouble.
    let nothing = after(|s| {
        s.midi.link = None;
        s.presenter = Presenter::default();
        s.sound.state = SoundState::Unset;
        s.event = Event::default();
    });
    assert_eq!(nothing, []);
}

#[test]
fn a_wall_without_its_background_still_has_its_texts() {
    let with = |change: fn(&mut Backgrounds)| {
        after(|status| {
            let mut behind = Backgrounds {
                state: EngineState::Drawing,
                output: status.output.clone(),
                ..Backgrounds::default()
            };
            change(&mut behind);
            status.backgrounds = Some(behind);
        })
    };
    let warn = |sentence: &str| one(Health::Warn, sentence);
    assert_eq!(with(|_| {}), []);
    assert_eq!(with(|b| b.output.rate = None), [], "it is just beginning");
    assert_eq!(with(|b| b.state = EngineState::Starting), []);
    assert_eq!(with(|b| b.output.rate = Some(57.0)), [], "a few are late");
    let slow = "Pozadia sa vysielajú pomaly: za sekundu odíde 56,9 obrázkov namiesto 60";
    assert_eq!(with(|b| b.output.rate = Some(56.9)), warn(slow));
    let refused = with(|b| {
        b.output.state = OutputState::Unavailable;
        b.output.error = Some("no NDI".into());
    });
    assert_eq!(refused, warn("Pozadia sa nevysielajú: no NDI"));
    for state in [EngineState::Starting, EngineState::Failed] {
        let failed = after(|status| {
            status.backgrounds = Some(Backgrounds {
                state,
                error: Some("no card".into()),
                ..Backgrounds::default()
            });
        });
        assert_eq!(failed, warn("Pozadia sa nekreslia: no card"));
    }
    let missing = with(|b| b.notes = vec!["a.mov: x".into(), "b.mov: y".into()]);
    assert_eq!(missing, warn("Pozadie skladby chýba: a.mov: x, b.mov: y"));
}

#[test]
fn without_a_picture_the_wall_is_dark() {
    use {EngineState as E, OutputState as O};
    let cases = [
        (
            E::Failed,
            O::Sending,
            Health::Bad,
            "Obraz sa nekreslí: no card",
        ),
        (
            E::Starting,
            O::Starting,
            Health::Bad,
            "Obraz sa nekreslí: no card",
        ),
        (
            E::Drawing,
            O::Unavailable,
            Health::Bad,
            "Obraz sa kreslí, ale nevysiela: no NDI",
        ),
        (
            E::Drawing,
            O::Starting,
            Health::Warn,
            "Obraz sa kreslí, vysielanie sa spúšťa",
        ),
        // Until the pictures are counted nobody knows whether they go out.
        (
            E::Drawing,
            O::Sending,
            Health::Warn,
            "Obraz sa kreslí, vysielanie sa spúšťa",
        ),
    ];
    for (engine, output, health, sentence) in cases {
        let told = after(|s| {
            (s.engine.state, s.output.state) = (engine, output);
            s.output.rate = None;
            s.engine.error = Some("no card".into());
            s.output.error = Some("no NDI".into());
        });
        assert_eq!(told, one(health, sentence), "{engine:?} {output:?}");
    }
    let told = after(|s| s.engine.state = E::Failed);
    assert_eq!(told, one(Health::Bad, "Obraz sa nekreslí"));
    let first = after(|s| s.engine.state = E::Starting);
    assert_eq!(first, one(Health::Warn, "Spúšťa sa"));
}

#[test]
fn a_resolume_beside_it_that_gets_nothing_is_told_with_the_name() {
    let spout = |name: &str, state| {
        Some(Spout {
            name: name.into(),
            state,
            ..Spout::default()
        })
    };
    let warn = |sentence: &str| one(Health::Warn, sentence);
    let texts = |state, rate, error: Option<&str>| {
        after(|s| {
            s.output.spout = spout("TXT", state);
            let spout = s.output.spout.as_mut().unwrap();
            (spout.rate, spout.error) = (rate, error.map(String::from));
        })
    };
    assert_eq!(texts(OutputState::Starting, None, None), []);
    assert_eq!(texts(OutputState::Sending, None, None), []);
    assert_eq!(texts(OutputState::Sending, Some(57.0), None), []);
    let slow = "Cez Spout sa vysiela pomaly: TXT: za sekundu odíde 56,9 obrázkov namiesto 60";
    assert_eq!(texts(OutputState::Sending, Some(56.9), None), warn(slow));
    let none = "Cez Spout sa nevysiela: TXT: no card";
    let told = texts(OutputState::Unavailable, None, Some("no card"));
    assert_eq!(told, warn(none));

    let behind = after(|s| {
        s.output.spout = spout("TXT", OutputState::Sending);
        let mut told = Backgrounds {
            state: EngineState::Drawing,
            ..Backgrounds::default()
        };
        told.output.state = OutputState::Sending;
        told.output.spout = spout("BG", OutputState::Unavailable);
        s.backgrounds = Some(told);
    });
    assert_eq!(behind, warn("Cez Spout sa nevysiela: BG: "));

    // What is slow everywhere is told once.
    let both = after(|s| {
        s.output.spout = spout("TXT", OutputState::Sending);
        s.output.spout.as_mut().unwrap().rate = Some(30.0);
        s.output.rate = Some(30.0);
    });
    assert_eq!(both.len(), 1, "{both:?}");
    assert_eq!(both[0].0, Health::Bad);
}

#[test]
fn a_picture_that_goes_out_too_slowly_is_as_bad_as_none() {
    for (rate, sentence) in [
        (0.0, Some("0,0")),
        (56.9, Some("56,9")),
        (57.0, None),
        (60.0, None),
    ] {
        let told = after(|s| s.output.rate = Some(rate));
        let expected = sentence.map_or(vec![], |rate| {
            let why = format!("za sekundu odíde {rate} obrázkov namiesto 60");
            one(Health::Bad, &format!("Obraz sa vysiela pomaly: {why}"))
        });
        assert_eq!(told, expected, "{rate}");
    }
    // The rate it is set to counts.
    let slower = after(|s| (s.engine.fps, s.output.rate) = (50, Some(47.6)));
    assert_eq!(slower, []);
}

#[test]
fn the_notes_need_the_port_and_the_computer_that_plays_into_it() {
    let (starting, off) = (MidiState::Starting, MidiState::Off);
    for state in [starting, off, MidiState::Replay, MidiState::Ended] {
        assert_eq!(after(|s| s.midi.state = state), [], "{state:?}");
    }
    let no_port = after(|s| {
        s.midi.state = MidiState::Missing;
        s.midi.error = Some("no port".into());
    });
    assert_eq!(no_port, one(Health::Bad, "Chýba MIDI port: no port"));

    let link = |state, error: Option<&str>| {
        after(|s| {
            let link = s.midi.link.as_mut().unwrap();
            (link.state, link.error) = (state, error.map(str::to_string));
        })
    };
    assert_eq!(link(LinkState::Starting, None), []);
    let down = "Počítač s Abletonom nie je pripojený: noty z ableton:37000 neprídu";
    assert_eq!(link(LinkState::Down, None), one(Health::Bad, down));
    let unknown = "Nevie sa, či je pripojený počítač s Abletonom";
    for (error, why) in [(Some("no name"), "no name"), (None, "ableton:37000")] {
        let expected = one(Health::Warn, &format!("{unknown}: {why}"));
        assert_eq!(link(LinkState::Unknown, error), expected);
    }
}

#[test]
fn a_lost_presenter_is_told_and_one_that_is_off_is_not() {
    for state in [PresenterState::Off, PresenterState::Connecting] {
        assert_eq!(after(|s| s.presenter.state = state), [], "{state:?}");
    }
    let lost = after(|s| {
        s.presenter.state = PresenterState::Lost;
        s.presenter.error = Some("no answer".into());
    });
    let expected = one(Health::Warn, "Presenter neodpovedá: no answer");
    assert_eq!(lost, expected);
}

#[test]
fn a_song_of_the_event_without_a_text_is_told() {
    let ready = || song(1, Readiness::Ready { compared: true });
    let told = |readiness: &Readiness, slides_error: Option<&str>| {
        after(|s| {
            let other = || song(54, readiness.clone());
            s.event.songs = vec![ready(), other(), ready(), other()];
            s.event.slides_error = slides_error.map(str::to_string);
        })
    };
    let expected = one(Health::Warn, "Skladba akcie nie je pripravená: 054 Koleda");
    let why = "x".to_string();
    for alarm in [
        Readiness::Broken { why },
        Readiness::Textless,
        Readiness::Deckless,
    ] {
        assert_eq!(told(&alarm, None), expected, "{alarm:?}");
    }
    let (added, missing) = (vec![], vec!["x".into()]);
    for usable in [
        Readiness::Slides,
        Readiness::Differs { added, missing },
        Readiness::Ready { compared: false },
    ] {
        assert_eq!(told(&usable, Some("no answer")), [], "{usable:?}");
    }
    // As long as nobody can say whether a song has slides, it may have no text.
    assert_eq!(told(&Readiness::Unknown, None), []);
    assert_eq!(told(&Readiness::Unknown, Some("no answer")), expected);
    let two = after(|s| {
        s.event.songs = vec![song(54, Readiness::Textless), song(7, Readiness::Textless)];
    });
    let both = "Skladba akcie nie je pripravená: 054 Koleda, 007 Koleda";
    assert_eq!(two, one(Health::Warn, both));
}

#[test]
fn an_event_that_nobody_knows_is_told() {
    let told = |state, link: LinkState| {
        after(|s| {
            (s.event.state, s.event.error) = (state, Some("no songs".into()));
            s.midi.link.as_mut().unwrap().state = link;
        })
    };
    let why = "AbleSet nedáva skladby akcie: no songs";
    assert_eq!(
        told(EventState::Lost, LinkState::Up),
        one(Health::Warn, why)
    );
    for state in [EventState::Off, EventState::Asking, EventState::Known] {
        assert_eq!(told(state, LinkState::Up), [], "{state:?}");
    }
    // Then AbleSet is away with it, and that is told already.
    let down = "Počítač s Abletonom nie je pripojený: noty z ableton:37000 neprídu";
    assert_eq!(
        told(EventState::Lost, LinkState::Down),
        one(Health::Bad, down)
    );
}

#[test]
fn words_that_cannot_be_right_are_told() {
    let told = after(|s| s.event.words_error = Some("over each other".into()));
    let expected = "Slová v Abletone nesedia, treba znova spustiť AbleSet: over each other";
    assert_eq!(told, one(Health::Warn, expected));
}

#[test]
fn a_band_that_is_not_heard_is_told() {
    use SoundState as S;
    let told = |state, error: Option<&str>| {
        after(|s| {
            s.sound.state = state;
            s.sound.error = error.map(str::to_string);
        })
    };
    // Songs have long parts without drums: hearing is no trouble however quiet it is.
    for state in [S::Starting, S::Unset, S::Hearing, S::File, S::MadeUp] {
        assert_eq!(told(state, None), [], "{state:?}");
    }
    for (state, fault) in [
        (S::Missing, "program, ktorý počúva kapelu, nebeží"),
        (S::Foreign, "program, ktorý počúva kapelu, je z inej verzie"),
        (S::Waiting, "čaká na sieťovú kartu siete Dante"),
        (S::Refused, "sieť Dante nepúšťa wall-songs dnu"),
        (S::Failed, "nedá sa spustiť, skúša sa znova"),
        (
            S::Unconnected,
            "v Dante Controlleri mu nikto neposiela zvuk",
        ),
    ] {
        let expected = one(Health::Warn, &format!("Nepočuť kapelu: {fault}"));
        assert_eq!(told(state, None), expected, "{state:?}");
    }
    let failed = "Nepočuť kapelu: nedá sa spustiť, skúša sa znova: no device";
    let expected = one(Health::Warn, failed);
    assert_eq!(told(S::Failed, Some("no device")), expected);
}

#[test]
fn a_recording_that_somebody_wants_and_does_not_get_is_told() {
    let told = |connected, until, error: Option<&str>| {
        after(|s| {
            s.sound.recording = Some(Recording {
                connected,
                until,
                file: None,
                error: error.map(str::to_string),
            });
        })
    };
    // Nobody wants it, or it goes.
    assert_eq!(told(false, None, None), []);
    assert_eq!(told(true, Some(7), None), []);
    let what = "Zvuk piesní sa nenahráva";
    let expected = |why| one(Health::Warn, &format!("{what}: {why}"));
    let nobody = expected("v Dante Controlleri ho nikto neposiela");
    assert_eq!(told(false, Some(7), None), nobody);
    for connected in [false, true] {
        assert_eq!(
            told(connected, Some(7), Some("no room")),
            expected("no room")
        );
    }
}

#[test]
fn who_wants_wall_songs_on_the_wall_and_does_not_get_it_is_told() {
    let on = |wall: Wall| after(|status| status.wall = Some(wall));
    let warn = |sentence: &str| one(Health::Warn, sentence);
    for (wish, shows) in [
        (Show::Resolume, Show::Resolume),
        (Show::WallSongs, Show::WallSongs),
        // The tap has just come.
        (Show::WallSongs, Show::Resolume),
    ] {
        let wall = Wall {
            wish,
            shows: Some(shows),
            ..Wall::default()
        };
        assert_eq!(on(wall), []);
    }
    let waits = Wall {
        wish: Show::WallSongs,
        waits: true,
        shows: Some(Show::Resolume),
        ..Wall::default()
    };
    let why = "wall-songs sa ukáže, keď bude 10 sekúnd vysielať bez prerušenia";
    assert_eq!(on(waits), warn(&format!("Na stene je Resolume: {why}")));
    // There is nothing to see after a tap back.
    for shows in [None, Some(Show::Resolume)] {
        let wall = Wall {
            shows,
            waits: true,
            resolume: Some(false),
            ..Wall::default()
        };
        let sentence = "Resolume neposiela obraz: Stena má len posledný obrázok";
        assert_eq!(on(wall), warn(sentence));
    }
    // It is off, which is no trouble as long as nobody chose it.
    let mut off = Wall {
        wish: Show::WallSongs,
        shows: Some(Show::WallSongs),
        resolume: Some(false),
        ..Wall::default()
    };
    assert_eq!(on(off.clone()), []);
    (off.wish, off.waits) = (Show::Resolume, true);
    let sentence = "Na stene je wall-songs: Resolume sa ukáže, keď začne vysielať";
    assert_eq!(on(off), warn(sentence));
    let words = Wall {
        textless: Some("x".into()),
        shows: Some(Show::Resolume),
        ..Wall::default()
    };
    assert_eq!(on(words), warn("Presenter neposiela texty do Resolume: x"));
    let hung = Wall {
        direct: true,
        resolume: Some(false),
        ..Wall::default()
    };
    let sentence = "Resolume neposiela obraz: Stena má len posledný obrázok";
    assert_eq!(on(hung), warn(sentence));
    // Nobody misses a Resolume that is not there on purpose.
    let mut alone = Wall {
        shows: Some(Show::Resolume),
        resolume: Some(false),
        start: Start::Never,
        ..Wall::default()
    };
    assert_eq!(on(alone.clone()), []);
    alone.shows = None;
    assert_eq!(on(alone.clone()), warn("Prepínač steny nebeží"));
    // Whoever has the names there is not the Resolume of the songs, so nobody has to rename it.
    alone.direct = true;
    let sentence =
        "Na stene nie je wall-songs: pod názvom steny vysiela iný program na tomto počítači";
    assert_eq!(on(alone), warn(sentence));
    let direct = Wall {
        direct: true,
        resolume: Some(true),
        ..Wall::default()
    };
    let why = "prepínač čaká, kým sa jeho výstupy premenujú na Resolume TXT a Resolume BG";
    let sentence = format!("Stena berie Resolume priamo: {why}");
    assert_eq!(on(direct), warn(&sentence));
    let nobody = Wall::default();
    assert_eq!(on(nobody), warn("Prepínač steny nebeží"));
    let broken = Wall {
        error: Some("no NDI".into()),
        ..Wall::default()
    };
    assert_eq!(on(broken), warn("Prepínač steny nefunguje: no NDI"));
}

#[test]
fn lights_that_are_not_there_are_a_trouble_only_while_the_songs_should_change_them() {
    let after = |on, error: Option<&str>| {
        after(|s| {
            s.lights = Some(Lights {
                on,
                error: error.map(String::from),
                ..Lights::default()
            });
        })
    };
    assert_eq!(after(true, None), []);
    assert_eq!(after(false, Some("refused")), []);
    let told = (Health::Warn, "Svetlá neodpovedajú: refused".to_string());
    assert_eq!(after(true, Some("refused")), [told]);
}

#[test]
fn the_worst_is_told_first_and_nothing_is_left_out() {
    let all = after(|s| {
        s.output.state = OutputState::Starting;
        s.midi.state = MidiState::Missing;
        s.midi.link.as_mut().unwrap().state = LinkState::Down;
        s.presenter.state = PresenterState::Lost;
        s.event.songs = vec![song(1, Readiness::Textless)];
        s.sound.state = SoundState::Missing;
    });
    use Health::{Bad, Warn};
    let expected = [
        (Bad, "Chýba MIDI port"),
        (
            Bad,
            "Počítač s Abletonom nie je pripojený: noty z ableton:37000 neprídu",
        ),
        (Warn, "Obraz sa kreslí, vysielanie sa spúšťa"),
        (Warn, "Presenter neodpovedá"),
        (Warn, "Skladba akcie nie je pripravená: 001 Koleda"),
        (Warn, "Nepočuť kapelu: program, ktorý počúva kapelu, nebeží"),
    ];
    let expected = expected.map(|(health, text)| (health, text.to_string()));
    assert_eq!(all, expected);
}

#[test]
fn the_weights_have_the_names_of_the_contract() {
    let names = [Health::Ok, Health::Warn, Health::Bad].map(|h| serde_json::json!(h));
    assert_eq!(names, ["ok", "warn", "bad"]);
}

#[test]
fn off_is_no_trouble() {
    let mut status = Status::default();
    assert_eq!(status.headline(), "Spúšťa sa");
    assert!(!status.is_off());
    status.state = PowerState::Off;
    assert!(status.is_off());
    assert_eq!((status.health(), status.troubles()), (Health::Ok, vec![]));
    assert_eq!(status.headline(), "Vypnuté");
}
