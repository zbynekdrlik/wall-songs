//! `GET /api/status`: what wall-songs says about itself in the form that every service of the rig
//! has (dcontroller, `docs/rig-service-contract.md`, version 2). dcontroller reads it before an
//! event and judges nothing itself.

use rig_service::{CONTRACT, Machine, PowerState};
use serde::Serialize;
use std::hash::{BuildHasher, RandomState};
use ws_api::{Health, Status};

/// What stays the same as long as the service runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Service {
    app: &'static str,
    /// Another one after every start.
    run_id: String,
    contract: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    machine: Option<Machine>,
    state: PowerState,
    /// It draws as long as it runs. Whoever does not want its picture takes another source.
    switchable: bool,
}

impl Service {
    pub fn new(machine: Option<Machine>) -> Service {
        // Every one of these begins with random numbers.
        let run = RandomState::new().hash_one(());
        Service {
            app: "wall-songs",
            run_id: format!("{run:016x}"),
            contract: CONTRACT,
            machine,
            state: PowerState::On,
            switchable: false,
        }
    }

    pub fn report(&self, status: Status) -> Report<'_> {
        let troubles = status.troubles();
        Report {
            service: self,
            health: status.health(),
            problems: troubles.iter().map(|t| t.sentence()).collect(),
            status,
        }
    }
}

/// The parts lie beside each other. `version`, which the contract asks for, is that of `status`.
#[derive(Debug, Serialize)]
pub struct Report<'a> {
    #[serde(flatten)]
    service: &'a Service,
    health: Health,
    problems: Vec<String>,
    #[serde(flatten)]
    status: Status,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use ws_api::{Engine, EngineState, Midi, MidiState, Output, OutputState};

    fn told(service: &Service, midi: MidiState) -> Value {
        let status = Status {
            version: "1.2.3".into(),
            engine: Engine {
                state: EngineState::Drawing,
                ..Engine::default()
            },
            output: Output {
                state: OutputState::Sending,
                rate: Some(60.0),
                ..Output::default()
            },
            midi: Midi {
                state: midi,
                error: Some("no port".into()),
                ..Midi::default()
            },
            ..Status::default()
        };
        let report = serde_json::to_value(service.report(status.clone())).unwrap();
        let read: Status = serde_json::from_value(report.clone()).unwrap();
        assert_eq!(read, status, "whoever read it before still can");
        report
    }

    #[test]
    fn it_has_everything_that_the_rig_asks_for() {
        let machine = Machine {
            name: "songs".into(),
            addresses: vec!["10.0.0.7".into()],
        };
        let service = Service::new(Some(machine));
        let fine = told(&service, MidiState::Open);
        for (key, value) in [
            ("app", json!("wall-songs")),
            ("version", json!("1.2.3")),
            ("contract", json!(2)),
            ("health", json!("ok")),
            ("problems", json!([])),
            (
                "machine",
                json!({"name": "songs", "addresses": ["10.0.0.7"]}),
            ),
            ("state", json!("on")),
            ("switchable", json!(false)),
        ] {
            assert_eq!(fine[key], value, "{key}");
        }
        let wrong = told(&service, MidiState::Missing);
        assert_eq!(wrong["health"], "bad");
        assert_eq!(wrong["problems"], json!(["Chýba MIDI port: no port"]));

        // One start has one id, the next one another.
        assert_eq!(fine["run_id"], wrong["run_id"]);
        assert_eq!(fine["run_id"].as_str().unwrap().len(), 16);
        let next = told(&Service::new(None), MidiState::Open);
        assert_ne!(next["run_id"], fine["run_id"]);
        assert_eq!(next.get("machine"), None, "nobody told its name");
    }
}
