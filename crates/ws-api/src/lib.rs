//! What wall-songs says about itself: `GET /api/status` and every message of `GET /api/ws`.
//! The service fills it; the page and the tray read it.

use serde::{Deserialize, Serialize};

/// The port of the service unless its configuration says otherwise.
pub const DEFAULT_PORT: u16 = 8940;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub uptime_s: u64,
    pub engine: Engine,
    pub output: Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineState {
    #[default]
    Starting,
    Drawing,
    /// Not drawing; it is started again after a short pause.
    Failed,
}

/// The drawing. Counters and times are since the engine last started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Engine {
    pub state: EngineState,
    /// Why it does not draw.
    pub error: Option<String>,
    /// The graphics card and the interface it is driven through.
    pub adapter: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// The song that is loaded.
    pub song: Option<String>,
    /// What is on the picture now, by track.
    pub showing: Vec<String>,
    /// What the engine had to do differently than the song and the theme ask.
    pub notes: Vec<String>,
    /// Pictures drawn.
    pub pictures: u64,
    /// Pictures left out because the drawing itself came late.
    pub late: u64,
    /// Pictures left out because the output still held all the earlier ones.
    pub dropped: u64,
    /// The work of the drawing thread on one picture.
    pub draw: Spread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputState {
    #[default]
    Starting,
    Sending,
    /// Nothing is sent, for example because the NDI runtime is not installed.
    Unavailable,
}

/// The NDI stream. Counters and times are since the engine last started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Output {
    /// The name of the NDI source.
    pub name: String,
    pub state: OutputState,
    /// Why nothing is sent.
    pub error: Option<String>,
    /// The NDI runtime in use.
    pub runtime: Option<String>,
    /// How many programs receive the stream now.
    pub receivers: u32,
    pub sent: u64,
    /// From the moment a picture is due until it is handed to NDI.
    pub ready: Spread,
    /// The time NDI takes for one picture.
    pub send: Spread,
    /// The longest time between two pictures handed to NDI.
    pub longest_gap_ms: f32,
    /// How many of those times were over 50 ms (zbynekdrlik/wall-songs#2: there must be none).
    pub long_gaps: u64,
}

/// How a time is spread over many pictures, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Spread {
    pub p50: f32,
    pub p99: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// The picture is drawn and sent.
    Good,
    /// It is drawn, but it does not get out, or it is just starting.
    Attention,
    /// Nothing is drawn.
    Bad,
}

impl Status {
    pub fn health(&self) -> Health {
        match (self.engine.state, self.output.state) {
            (EngineState::Failed, _) => Health::Bad,
            (EngineState::Drawing, OutputState::Sending) => Health::Good,
            _ => Health::Attention,
        }
    }

    /// The state in one short line for the operator (Slovak, like the whole page).
    pub fn headline(&self) -> &'static str {
        match (self.engine.state, self.output.state) {
            (EngineState::Failed, _) => "Nekreslí sa",
            (EngineState::Starting, _) => "Spúšťa sa",
            (EngineState::Drawing, OutputState::Sending) => "Obraz sa vysiela",
            (EngineState::Drawing, OutputState::Starting) => "Kreslí, vysielanie sa spúšťa",
            (EngineState::Drawing, OutputState::Unavailable) => "Kreslí, ale nevysiela",
        }
    }

    /// The reasons behind a state that is not good.
    pub fn errors(&self) -> impl Iterator<Item = &str> {
        [&self.engine.error, &self.output.error]
            .into_iter()
            .filter_map(|error| error.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(engine: EngineState, output: OutputState) -> Status {
        Status {
            version: "1.2.3".into(),
            uptime_s: 5,
            engine: Engine {
                state: engine,
                ..Default::default()
            },
            output: Output {
                state: output,
                ..Default::default()
            },
        }
    }

    #[test]
    fn it_is_good_only_when_the_picture_gets_out() {
        use {EngineState as E, OutputState as O};
        let cases = [
            (E::Drawing, O::Sending, Health::Good, "Obraz sa vysiela"),
            (
                E::Drawing,
                O::Unavailable,
                Health::Attention,
                "Kreslí, ale nevysiela",
            ),
            (
                E::Drawing,
                O::Starting,
                Health::Attention,
                "Kreslí, vysielanie sa spúšťa",
            ),
            (E::Starting, O::Starting, Health::Attention, "Spúšťa sa"),
            (E::Failed, O::Sending, Health::Bad, "Nekreslí sa"),
        ];
        for (engine, output, health, headline) in cases {
            let status = status(engine, output);
            assert_eq!(status.health(), health, "{engine:?} {output:?}");
            assert_eq!(status.headline(), headline);
        }
    }

    #[test]
    fn both_errors_are_told() {
        let mut both = status(EngineState::Failed, OutputState::Unavailable);
        assert_eq!(both.errors().count(), 0);
        both.engine.error = Some("no card".into());
        both.output.error = Some("no NDI".into());
        assert_eq!(both.errors().collect::<Vec<_>>(), ["no card", "no NDI"]);
    }

    #[test]
    fn the_wire_format_is_what_the_readers_expect() {
        let status = status(EngineState::Drawing, OutputState::Sending);
        let json: serde_json::Value = serde_json::to_value(&status).unwrap();
        assert_eq!(json["version"], "1.2.3");
        assert_eq!(json["engine"]["state"], "drawing");
        assert_eq!(json["output"]["state"], "sending");
        assert_eq!(json["engine"]["draw"]["p99"], 0.0);
        assert_eq!(serde_json::from_value::<Status>(json).unwrap(), status);
    }
}
