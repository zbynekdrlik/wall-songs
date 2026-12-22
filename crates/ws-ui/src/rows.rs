//! The state in words and numbers for the operator.

use ws_api::{Spread, Status};

/// Name and value of every line of the table.
pub fn rows(status: &Status) -> Vec<(&'static str, String)> {
    let (engine, output) = (&status.engine, &status.output);
    let text = |text: &Option<String>| text.clone().unwrap_or_else(|| "–".into());
    let mut rows = vec![
        ("Skladba", text(&engine.song)),
        ("Na obraze", or_dash(engine.showing.join("\n"))),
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
        ("Odoslané", count(output.sent)),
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
    if !engine.notes.is_empty() {
        rows.insert(2, ("Upozornenia", engine.notes.join("\n")));
    }
    rows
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
    use ws_api::{Engine, Output};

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
    fn what_is_not_known_is_a_dash() {
        let status = Status {
            engine: Engine::default(),
            output: Output::default(),
            ..status()
        };
        for name in [
            "Skladba",
            "Na obraze",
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
