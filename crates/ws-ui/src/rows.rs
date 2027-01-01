//! The state in words and numbers for the operator.

use ws_api::{
    Asks, Backgrounds, LastNote, Lead, Link, LinkState, Midi, MidiState, Output, OutputState,
    Presenter, PresenterState, Show, Songs, Sound, SoundState, Spout, Spread, Status, Tempo, Wall,
};

/// Name and value of every line of the table.
pub fn rows(status: &Status) -> Vec<(&'static str, String)> {
    let (engine, output) = (&status.engine, &status.output);
    let text = |text: &Option<String>| text.clone().unwrap_or_else(|| "–".into());
    let mut rows = vec![
        ("Skladba", text(&engine.song)),
        ("Tempo", engine.tempo.as_ref().map_or("–".into(), tempo)),
        ("Na obraze", or_dash(engine.showing.join("\n"))),
        ("Riadi", lead(engine.lead).into()),
        ("MIDI", midi(&status.midi)),
        (
            "Posledná nota",
            status.midi.last.as_ref().map_or("–".into(), last_note),
        ),
        ("Zvuk", sound(&status.sound)),
        ("Presenter", presenter(&status.presenter)),
        ("Pripravené skladby", ready(&status.songs)),
        (
            "Obraz",
            format!(
                "{} × {}, {} za sekundu",
                engine.width, engine.height, engine.fps
            ),
        ),
        ("Grafická karta", text(&engine.adapter)),
        ("Nakreslené", count(engine.pictures)),
        (
            "Vynechané",
            format!(
                "{} pre meškanie, {} pre plný výstup",
                count(engine.late),
                count(engine.dropped)
            ),
        ),
        ("Kreslenie", spread(&engine.draw)),
        ("NDI zdroj", or_dash(output.name.clone())),
        ("Prijímače", count(output.receivers.into())),
        ("Odoslané", sent(output)),
        ("Hotové po termíne o", spread(&output.ready)),
        ("Odoslanie", spread(&output.send)),
        (
            "Najdlhšia medzera",
            format!(
                "{} ms, nad 50 ms: {}",
                number(output.longest_gap_ms),
                count(output.long_gaps)
            ),
        ),
        ("NDI runtime", text(&output.runtime)),
        ("Beží", uptime(status.uptime_s)),
    ];
    if let Some(over_spout) = &output.spout {
        rows.push(("Spout zdroj", spout(over_spout)));
    }
    if let Some(behind) = &status.backgrounds {
        let output = &behind.output;
        let missed = format!(
            "{} pre meškanie, {} pre plný výstup, {} pre disk",
            count(behind.late),
            count(behind.dropped),
            count(behind.missed)
        );
        rows.extend([
            ("Pozadie", background(behind)),
            ("NDI zdroj pozadí", or_dash(output.name.clone())),
            ("Prijímače pozadí", count(output.receivers.into())),
            ("Odoslané pozadia", sent(output)),
            ("Vynechané z pozadí", missed),
        ]);
        if let Some(over_spout) = &output.spout {
            rows.push(("Spout zdroj pozadí", spout(over_spout)));
        }
    }
    if let Some(wall) = &status.wall {
        rows.push(("Na stene", on_the_wall(wall)));
    }
    if let Some(link) = &status.midi.link {
        rows.insert(5, ("Počítač s Abletonom", computer(link)));
    }
    if !engine.notes.is_empty() {
        rows.insert(2, ("Upozornenia", engine.notes.join("\n")));
    }
    if !status.songs.broken.is_empty() {
        rows.insert(2, ("Chybné súbory", status.songs.broken.join("\n")));
    }
    rows
}

fn on_the_wall(wall: &Wall) -> String {
    let shows = match wall.shows {
        Some(Show::Resolume) => "Resolume",
        Some(Show::WallSongs) => "wall-songs",
        None => return "nevie sa, prepínač nebeží".into(),
    };
    let [texts, behind] = wall.receivers;
    format!("{shows}, prijímače textu: {texts}, pozadia: {behind}")
}

fn background(behind: &Backgrounds) -> String {
    let Some((song, number)) = behind.song.zip(behind.number) else {
        return "žiadne, čaká sa na prvú notu".into();
    };
    let loops = or_dash(behind.loops.join(" + "));
    format!("{number} skladby {song}: {loops}")
}

fn tempo(tempo: &Tempo) -> String {
    let bpm = |value: f64| number(value as f32);
    match (tempo.tapped.map(bpm), tempo.file.map(bpm)) {
        (None, None) => "neznáme, Ableton ho ešte neudal".into(),
        (None, Some(file)) => format!("{file} zo súboru skladby"),
        (Some(tapped), Some(file)) if tempo.differs() => {
            format!("{tapped} podľa Abletonu, ale v súbore skladby je {file}")
        }
        (Some(tapped), _) => format!("{tapped} podľa Abletonu"),
    }
}

fn lead(lead: Lead) -> &'static str {
    match lead {
        Lead::Waiting => "nikto, čaká sa na prvú notu",
        Lead::Alone => "nikto, skladba hrá sama do prvej noty",
        Lead::Notes => "noty",
        Lead::Presenter => "Presenter",
    }
}

fn presenter(presenter: &Presenter) -> String {
    let name = presenter.presentation.as_deref();
    match presenter.state {
        PresenterState::Off => "nesleduje sa".into(),
        PresenterState::Connecting => "pripája sa".into(),
        PresenterState::Connected => format!("pripojený, {}", name.unwrap_or("nič nie je vybraté")),
        PresenterState::Lost => "neodpovedá, skúša sa znova".into(),
    }
}

fn midi(midi: &Midi) -> String {
    let port = midi.port.as_deref().unwrap_or("–");
    let notes = count(midi.notes);
    match midi.state {
        MidiState::Starting => format!("{port}, otvára sa"),
        MidiState::Off => "vypnuté".into(),
        MidiState::Open => format!("{port}, počúva, noty: {notes}"),
        MidiState::Missing => format!("{port}, port chýba, skúša sa znova"),
        MidiState::Replay => format!("{port}, prehráva sa záznam, noty: {notes}"),
        MidiState::Ended => format!("{port}, záznam dohral, noty: {notes}"),
    }
}

fn computer(link: &Link) -> String {
    let state = match link.state {
        LinkState::Starting => "zisťuje sa",
        LinkState::Up => "pripojený",
        LinkState::Down => "nepripojený",
        LinkState::Unknown => "nevie sa",
    };
    format!("{}, {state}", link.with)
}

fn sent(output: &Output) -> String {
    with_rate(output.sent, output.rate)
}

fn with_rate(sent: u64, rate: Option<f32>) -> String {
    let all = count(sent);
    match rate {
        Some(rate) => format!("{all}, teraz {} za sekundu", number(rate)),
        None => all,
    }
}

fn spout(spout: &Spout) -> String {
    let state = match (spout.state, &spout.error) {
        (OutputState::Sending, _) => {
            let sent = with_rate(spout.sent, spout.rate);
            format!("odoslané: {sent}, {}", spread(&spout.send))
        }
        (OutputState::Unavailable, Some(error)) => format!("nevysiela sa: {error}"),
        (OutputState::Unavailable, None) => "nevysiela sa".into(),
        (OutputState::Starting, _) => "spúšťa sa".into(),
    };
    format!("{}, {state}", spout.name)
}

/// How the listening goes, and whether the real sound of the songs is recorded.
fn sound(sound: &Sound) -> String {
    let recorded = sound.recording.as_ref().is_some_and(|r| r.file.is_some());
    let more = if recorded {
        ", nahráva sa zvuk piesní"
    } else {
        ""
    };
    listening(sound) + more
}

/// Where the sound comes from, whether it runs and how strong it is now.
fn listening(sound: &Sound) -> String {
    let device = |state: &str| match &sound.source {
        Some(name) => format!("{name}, {state}"),
        None => state.into(),
    };
    let heard = |from: &str, more: &str| {
        let percent = (sound.level * 100.0).round();
        let level = if percent < 1.0 {
            "teraz ticho".into()
        } else {
            format!("sila {percent} %")
        };
        device(&format!("{from}, {level}{more}"))
    };
    if let Some(fault) = sound.state.fault() {
        return device(fault);
    }
    match sound.state {
        SoundState::Starting => "spúšťa sa".into(),
        SoundState::MadeUp => "bez záznamu, namiesto kapely vymyslený bubon".into(),
        SoundState::File => heard("prehráva sa záznam", ""),
        SoundState::Hearing => heard("počúva kapelu", drives(sound)),
        _ => "nenastavený, texty sa hýbu bez neho".into(),
    }
}

/// Which of the two sounds of the band moves the wall, when there are two.
fn drives(sound: &Sound) -> &'static str {
    match sound.own {
        None => "",
        Some(own) if own.drives => ", pohyby riadi jej vlastná stopa",
        Some(own) if own.connected => ", pohyby riadia bicie",
        Some(_) => ", pohyby riadia bicie, jej vlastnú stopu nikto neposiela",
    }
}

fn last_note(last: &LastNote) -> String {
    let asks = match last.asks {
        Asks::Deck(deck) => format!("skladba v decku {deck}"),
        Asks::Main(number) => format!("fráza {number} hlavného textu"),
        Asks::Second(number) => format!("fráza {number} druhého textu"),
        Asks::Background(number) => format!("pozadie {number}"),
    };
    format!(
        "{asks}, pred {} (kanál {}, nota {})",
        uptime(last.ago_s),
        last.channel,
        last.note
    )
}

fn ready(songs: &Songs) -> String {
    let numbers: Vec<_> = songs.ready.iter().map(u16::to_string).collect();
    let mut text = or_dash(numbers.join(", "));
    if !songs.texts.is_empty() {
        text.push_str("\ntexty z Presentera: ");
        text.push_str(&songs.texts.join(", "));
    }
    if songs.preparing {
        text.push_str("\nďalšie sa pripravujú");
    }
    text
}

fn or_dash(text: String) -> String {
    if text.is_empty() { "–".into() } else { text }
}

fn spread(times: &Spread) -> String {
    format!(
        "bežne {} ms, 99 % do {} ms, najviac {} ms",
        number(times.p50),
        number(times.p99),
        number(times.max)
    )
}

/// One decimal place, with a comma.
fn number(value: f32) -> String {
    format!("{value:.1}").replace('.', ",")
}

/// Thousands apart, so that a long number can be read.
fn count(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push('\u{a0}');
        }
        text.push(digit);
    }
    text
}

fn uptime(seconds: u64) -> String {
    let (minutes, hours) = (seconds / 60, seconds / 3600);
    match (hours / 24, hours % 24, minutes % 60) {
        (0, 0, 0) => format!("{seconds} s"),
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::{Engine, Output, Own, Recording};

    fn status() -> Status {
        Status {
            version: "0.1.0".into(),
            uptime_s: 61,
            engine: Engine {
                song: Some("900 Ukážka".into()),
                showing: vec!["Radujme sa!".into(), "Nám, nám".into()],
                width: 1920,
                height: 1080,
                fps: 60,
                pictures: 1_234_567,
                late: 3,
                draw: Spread {
                    p50: 0.25,
                    p99: 1.0,
                    max: 12.34,
                },
                ..Engine::default()
            },
            output: Output {
                name: "TXT".into(),
                longest_gap_ms: 19.16,
                ..Output::default()
            },
            ..Status::default()
        }
    }

    fn value(status: &Status, name: &str) -> String {
        let row = rows(status).into_iter().find(|row| row.0 == name);
        row.unwrap_or_else(|| panic!("no row {name}")).1
    }

    #[test]
    fn the_operator_reads_what_is_on_and_how_it_goes_out() {
        let status = status();
        assert_eq!(value(&status, "Skladba"), "900 Ukážka");
        assert_eq!(value(&status, "Na obraze"), "Radujme sa!\nNám, nám");
        assert_eq!(value(&status, "Obraz"), "1920 × 1080, 60 za sekundu");
        assert_eq!(value(&status, "NDI zdroj"), "TXT");
        assert_eq!(value(&status, "Najdlhšia medzera"), "19,2 ms, nad 50 ms: 0");
        let missed = "3 pre meškanie, 0 pre plný výstup";
        assert_eq!(value(&status, "Vynechané"), missed);
        let draw = value(&status, "Kreslenie");
        assert!(draw.ends_with("99 % do 1,0 ms, najviac 12,3 ms"), "{draw}");
    }

    #[test]
    fn the_background_is_there_when_there_are_any() {
        let mut status = status();
        assert!(rows(&status).iter().all(|row| row.0 != "Pozadie"));
        let mut behind = Backgrounds::default();
        behind.output.name = "BG".into();
        (behind.late, behind.dropped, behind.missed) = (1, 2, 3);
        status.backgrounds = Some(behind.clone());
        let none = "žiadne, čaká sa na prvú notu";
        assert_eq!(value(&status, "Pozadie"), none);
        assert_eq!(value(&status, "NDI zdroj pozadí"), "BG");
        let missed = "1 pre meškanie, 2 pre plný výstup, 3 pre disk";
        assert_eq!(value(&status, "Vynechané z pozadí"), missed);
        (behind.song, behind.number) = (Some(900), Some(2));
        status.backgrounds = Some(behind.clone());
        assert_eq!(value(&status, "Pozadie"), "2 skladby 900: –");
        behind.loops = vec!["a.mov".into(), "b.mov".into()];
        status.backgrounds = Some(behind);
        assert_eq!(value(&status, "Pozadie"), "2 skladby 900: a.mov + b.mov");
    }

    #[test]
    fn the_sources_of_spout_are_there_when_somebody_asked_for_them() {
        let mut status = status();
        status.backgrounds = Some(Backgrounds::default());
        assert!(
            rows(&status)
                .iter()
                .all(|(name, _)| !name.contains("Spout"))
        );
        let mut spout = Spout {
            name: "wall-songs TXT".into(),
            ..Spout::default()
        };
        let mut told = |spout: &Spout| {
            status.output.spout = Some(spout.clone());
            status.backgrounds.as_mut().unwrap().output.spout = Some(Spout {
                name: "wall-songs BG".into(),
                ..Spout::default()
            });
            assert_eq!(
                value(&status, "Spout zdroj pozadí"),
                "wall-songs BG, spúšťa sa"
            );
            value(&status, "Spout zdroj")
        };
        assert_eq!(told(&spout), "wall-songs TXT, spúšťa sa");
        (spout.state, spout.sent) = (OutputState::Sending, 1234);
        (spout.rate, spout.send.p50) = (Some(59.9), 1.25);
        assert_eq!(
            told(&spout),
            "wall-songs TXT, odoslané: 1\u{a0}234, teraz 59,9 za sekundu, \
             bežne 1,2 ms, 99 % do 0,0 ms, najviac 0,0 ms"
        );
        spout.state = OutputState::Unavailable;
        assert_eq!(told(&spout), "wall-songs TXT, nevysiela sa");
        spout.error = Some("no card".into());
        assert_eq!(told(&spout), "wall-songs TXT, nevysiela sa: no card");
    }

    #[test]
    fn what_the_wall_shows_is_there_when_it_can_be_switched() {
        let mut status = status();
        assert!(rows(&status).iter().all(|(name, _)| *name != "Na stene"));
        for (shows, text) in [
            (None, "nevie sa, prepínač nebeží"),
            (
                Some(Show::Resolume),
                "Resolume, prijímače textu: 2, pozadia: 1",
            ),
            (
                Some(Show::WallSongs),
                "wall-songs, prijímače textu: 2, pozadia: 1",
            ),
        ] {
            status.wall = Some(Wall {
                shows,
                receivers: [2, 1],
                ..Wall::default()
            });
            assert_eq!(value(&status, "Na stene"), text);
        }
    }

    #[test]
    fn what_is_not_known_is_a_dash() {
        let status = Status {
            engine: Engine::default(),
            output: Output::default(),
            ..status()
        };
        for name in [
            "Skladba",
            "Tempo",
            "Na obraze",
            "Posledná nota",
            "Pripravené skladby",
            "Grafická karta",
            "NDI zdroj",
            "NDI runtime",
        ] {
            assert_eq!(value(&status, name), "–", "{name}");
        }
    }

    #[test]
    fn notes_are_shown_only_when_there_are_some() {
        let mut status = status();
        assert!(rows(&status).iter().all(|row| row.0 != "Upozornenia"));
        status.engine.notes = vec!["a".into(), "b".into()];
        assert_eq!(value(&status, "Upozornenia"), "a\nb");
    }

    #[test]
    fn the_tempo_says_where_it_comes_from() {
        let mut status = status();
        let mut told = |file, tapped| {
            status.engine.tempo = Some(Tempo { file, tapped });
            value(&status, "Tempo")
        };
        let file = Some(81.0);
        assert_eq!(told(file, None), "81,0 zo súboru skladby");
        assert_eq!(told(file, Some(80.99)), "81,0 podľa Abletonu");
        assert_eq!(
            told(file, Some(90.0)),
            "90,0 podľa Abletonu, ale v súbore skladby je 81,0"
        );
        assert_eq!(told(None, Some(90.0)), "90,0 podľa Abletonu");
        assert_eq!(told(None, None), "neznáme, Ableton ho ešte neudal");
    }

    #[test]
    fn who_leads_is_told_in_words() {
        let mut status = status();
        assert!(value(&status, "Riadi").contains("čaká sa"));
        status.engine.lead = Lead::Alone;
        assert!(value(&status, "Riadi").contains("hrá sama"));
        status.engine.lead = Lead::Notes;
        assert_eq!(value(&status, "Riadi"), "noty");
        status.engine.lead = Lead::Presenter;
        assert_eq!(value(&status, "Riadi"), "Presenter");
    }

    #[test]
    fn presenter_is_told_with_its_state() {
        let mut status = status();
        assert_eq!(value(&status, "Presenter"), "nesleduje sa");
        status.presenter.state = PresenterState::Connecting;
        assert_eq!(value(&status, "Presenter"), "pripája sa");
        status.presenter.state = PresenterState::Connected;
        assert_eq!(value(&status, "Presenter"), "pripojený, nič nie je vybraté");
        status.presenter.presentation = Some("020 Koleda".into());
        assert_eq!(value(&status, "Presenter"), "pripojený, 020 Koleda");
        status.presenter.state = PresenterState::Lost;
        assert_eq!(value(&status, "Presenter"), "neodpovedá, skúša sa znova");
    }

    #[test]
    fn the_midi_port_is_told_with_its_state() {
        let mut status = status();
        assert_eq!(value(&status, "MIDI"), "–, otvára sa");
        (status.midi.port, status.midi.notes) = (Some("FOH".into()), 1234);
        for (state, text) in [
            (MidiState::Open, "FOH, počúva, noty: 1\u{a0}234"),
            (MidiState::Missing, "FOH, port chýba, skúša sa znova"),
            (
                MidiState::Replay,
                "FOH, prehráva sa záznam, noty: 1\u{a0}234",
            ),
            (MidiState::Ended, "FOH, záznam dohral, noty: 1\u{a0}234"),
            (MidiState::Off, "vypnuté"),
        ] {
            status.midi.state = state;
            assert_eq!(value(&status, "MIDI"), text);
        }
    }

    #[test]
    fn the_computer_with_ableton_is_told_when_it_is_watched() {
        let mut status = status();
        let name = "Počítač s Abletonom";
        assert!(rows(&status).iter().all(|row| row.0 != name));
        for (state, text) in [
            (LinkState::Starting, "foh:37000, zisťuje sa"),
            (LinkState::Up, "foh:37000, pripojený"),
            (LinkState::Down, "foh:37000, nepripojený"),
            (LinkState::Unknown, "foh:37000, nevie sa"),
        ] {
            let (with, error) = ("foh:37000".into(), None);
            status.midi.link = Some(Link { with, state, error });
            assert_eq!(value(&status, name), text);
        }
        let names: Vec<_> = rows(&status).iter().map(|row| row.0).collect();
        let midi = names.iter().position(|name| *name == "MIDI").unwrap();
        assert_eq!(names[midi + 1], name, "beside the port");
    }

    #[test]
    fn the_rate_is_told_when_it_is_known() {
        let mut status = status();
        status.output.sent = 1234;
        assert_eq!(value(&status, "Odoslané"), "1\u{a0}234");
        status.output.rate = Some(59.94);
        let told = "1\u{a0}234, teraz 59,9 za sekundu";
        assert_eq!(value(&status, "Odoslané"), told);
    }

    #[test]
    fn the_sound_is_told_with_its_source_and_strength() {
        let mut status = status();
        for (state, text) in [
            (SoundState::Starting, "spúšťa sa"),
            (SoundState::Unset, "nenastavený, texty sa hýbu bez neho"),
            (SoundState::Missing, "program, ktorý počúva kapelu, nebeží"),
            (
                SoundState::Foreign,
                "program, ktorý počúva kapelu, je z inej verzie",
            ),
            (
                SoundState::MadeUp,
                "bez záznamu, namiesto kapely vymyslený bubon",
            ),
            (SoundState::File, "prehráva sa záznam, teraz ticho"),
        ] {
            status.sound.state = state;
            assert_eq!(value(&status, "Zvuk"), text);
        }
        status.sound.source = Some("wall".into());
        for (state, level, text) in [
            (
                SoundState::Waiting,
                0.0,
                "wall, čaká na sieťovú kartu siete Dante",
            ),
            (
                SoundState::Refused,
                0.0,
                "wall, sieť Dante nepúšťa wall-songs dnu",
            ),
            (
                SoundState::Failed,
                0.0,
                "wall, nedá sa spustiť, skúša sa znova",
            ),
            (
                SoundState::Unconnected,
                0.0,
                "wall, v Dante Controlleri mu nikto neposiela zvuk",
            ),
            (
                SoundState::Hearing,
                0.004,
                "wall, počúva kapelu, teraz ticho",
            ),
            (SoundState::Hearing, 0.005, "wall, počúva kapelu, sila 1 %"),
            (SoundState::Hearing, 0.65, "wall, počúva kapelu, sila 65 %"),
        ] {
            (status.sound.state, status.sound.level) = (state, level);
            assert_eq!(value(&status, "Zvuk"), text);
        }
        for (connected, drives, text) in [
            (true, true, "pohyby riadi jej vlastná stopa"),
            (true, false, "pohyby riadia bicie"),
            (
                false,
                false,
                "pohyby riadia bicie, jej vlastnú stopu nikto neposiela",
            ),
        ] {
            status.sound.own = Some(Own { connected, drives });
            let text = format!("wall, počúva kapelu, sila 65 %, {text}");
            assert_eq!(value(&status, "Zvuk"), text);
        }
        status.sound.own = None;
        status.sound.recording = Some(Recording::default());
        let text = "wall, počúva kapelu, sila 65 %";
        assert_eq!(value(&status, "Zvuk"), text, "nobody wants it");
        status.sound.recording = Some(Recording {
            file: Some("x.wav".into()),
            ..Recording::default()
        });
        let text = format!("{text}, nahráva sa zvuk piesní");
        assert_eq!(value(&status, "Zvuk"), text);
    }

    #[test]
    fn the_last_note_says_what_it_asked_for() {
        let mut status = status();
        for (asks, text) in [
            (Asks::Deck(6), "skladba v decku 6"),
            (Asks::Main(3), "fráza 3 hlavného textu"),
            (Asks::Second(2), "fráza 2 druhého textu"),
            (Asks::Background(3), "pozadie 3"),
        ] {
            status.midi.last = Some(LastNote {
                channel: 12,
                note: 4,
                asks,
                ago_s: 5,
            });
            let expected = format!("{text}, pred 5 s (kanál 12, nota 4)");
            assert_eq!(value(&status, "Posledná nota"), expected);
        }
    }

    #[test]
    fn the_songs_are_listed_and_the_broken_files_named() {
        let mut status = status();
        assert!(rows(&status).iter().all(|row| row.0 != "Chybné súbory"));
        status.songs = Songs {
            ready: vec![54, 900],
            texts: vec![],
            preparing: true,
            broken: vec!["songs/7.toml: a".into(), "decks.toml: b".into()],
        };
        assert_eq!(
            value(&status, "Pripravené skladby"),
            "54, 900\nďalšie sa pripravujú"
        );
        status.songs.preparing = false;
        assert_eq!(value(&status, "Pripravené skladby"), "54, 900");
        status.songs.texts = vec!["020 Koleda".into(), "Oznam".into()];
        assert_eq!(
            value(&status, "Pripravené skladby"),
            "54, 900\ntexty z Presentera: 020 Koleda, Oznam"
        );
        assert_eq!(
            value(&status, "Chybné súbory"),
            "songs/7.toml: a\ndecks.toml: b"
        );
    }

    #[test]
    fn numbers_and_times_are_readable() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1000), "1\u{a0}000");
        assert_eq!(count(1_234_567), "1\u{a0}234\u{a0}567");
        assert_eq!(uptime(59), "59 s");
        assert_eq!(uptime(61), "1 min");
        assert_eq!(uptime(3600), "1 h 0 min");
        assert_eq!(uptime(3 * 86_400 + 2 * 3600 + 59), "3 d 2 h");
    }
}
