//! What the icon looks like and says.

use ws_api::{Health, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub colour: [u8; 3],
    /// The tooltip and the first line of the menu.
    pub line: String,
}

const GREEN: [u8; 3] = [0x2e, 0xa0, 0x5a];
const AMBER: [u8; 3] = [0xf2, 0xa9, 0x1c];
const RED: [u8; 3] = [0xe5, 0x48, 0x3f];
const GREY: [u8; 3] = [0x8a, 0x8a, 0x8a];

/// `None`: the service does not answer.
pub fn view(status: Option<&Status>) -> View {
    let Some(status) = status else {
        return View {
            colour: GREY,
            line: "wall-songs: služba neodpovedá".into(),
        };
    };
    View {
        colour: match status.health() {
            _ if status.is_off() => GREY,
            Health::Ok => GREEN,
            Health::Warn => AMBER,
            Health::Bad => RED,
        },
        line: format!("wall-songs v{}: {}", status.version, status.headline()),
    }
}

/// The width and height of the icon.
pub const SIZE: u32 = 16;

/// The icon: a letter T, as on the page, in the colour of the state.
pub fn icon(colour: [u8; 3]) -> Vec<u8> {
    let [r, g, b] = colour;
    (0..SIZE * SIZE)
        .flat_map(|i| {
            let (x, y) = (i % SIZE, i / SIZE);
            let bar = (2..=13).contains(&x) && (2..=5).contains(&y);
            let stem = (6..=9).contains(&x) && (6..=13).contains(&y);
            if bar || stem { [r, g, b, 255] } else { [0; 4] }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::{Engine, EngineState, Output, OutputState, PowerState};

    fn status(engine: EngineState, output: OutputState) -> Status {
        Status {
            version: "1.2.3".into(),
            engine: Engine {
                state: engine,
                ..Engine::default()
            },
            output: Output {
                state: output,
                rate: Some(60.0),
                ..Output::default()
            },
            ..Status::default()
        }
    }

    #[test]
    fn the_icon_tells_the_state_by_its_colour_and_in_words() {
        let of = |engine, output| view(Some(&status(engine, output)));
        let good = of(EngineState::Drawing, OutputState::Sending);
        assert_eq!(good.colour, GREEN);
        assert_eq!(good.line, "wall-songs v1.2.3: Obraz sa vysiela");
        assert_eq!(
            of(EngineState::Drawing, OutputState::Starting).colour,
            AMBER
        );
        assert_eq!(
            of(EngineState::Drawing, OutputState::Unavailable).colour,
            RED
        );
        assert_eq!(of(EngineState::Failed, OutputState::Starting).colour, RED);
        let mut off = status(EngineState::Starting, OutputState::Starting);
        off.state = PowerState::Off;
        let off = view(Some(&off));
        assert_eq!(off.colour, GREY);
        assert_eq!(off.line, "wall-songs v1.2.3: Vypnuté");
        let none = view(None);
        assert_eq!(none.colour, GREY);
        assert_eq!(none.line, "wall-songs: služba neodpovedá");
    }

    #[test]
    fn the_icon_is_a_t() {
        let icon = icon([1, 2, 3]);
        assert_eq!(icon.len(), (SIZE * SIZE * 4) as usize);
        let row = |y: usize| -> String {
            let row = &icon[y * 64..(y + 1) * 64];
            let (pixels, _) = row.as_chunks::<4>();
            let sign = |pixel: &[u8; 4]| if *pixel == [1, 2, 3, 255] { '#' } else { '.' };
            pixels.iter().map(sign).collect()
        };
        assert_eq!(row(0), "................");
        assert_eq!(row(3), "..############..");
        assert_eq!(row(10), "......####......");
        assert_eq!(row(14), "................");
    }
}
