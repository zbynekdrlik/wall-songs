//! `GET /api/status`: what wall-songs says about itself in the form that every service of the rig
//! has (dcontroller, `docs/rig-service-contract.md`, version 2). dcontroller reads it before an
//! event and judges nothing itself.

use rig_service::{CONTRACT, Machine};
use serde::Serialize;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Mutex, PoisonError};
use ws_api::{Health, Status};

/// What is not on the board.
#[derive(Debug)]
pub struct Service {
    /// Another one after every start.
    run_id: String,
    /// As `config.toml` names it.
    machine: Mutex<Option<Machine>>,
}

impl Service {
    pub fn new(machine: Option<Machine>) -> Service {
        // Every one of these begins with random numbers.
        let run = RandomState::new().hash_one(());
        Service {
            run_id: format!("{run:016x}"),
            machine: Mutex::new(machine),
        }
    }

    /// The configuration names it differently now.
    pub fn name(&self, machine: Option<Machine>) {
        *self.machine.lock().unwrap_or_else(PoisonError::into_inner) = machine;
    }

    pub fn report(&self, status: Status) -> Report<'_> {
        let troubles = status.troubles();
        let machine = self.machine.lock().unwrap_or_else(PoisonError::into_inner);
        Report {
            app: "wall-songs",
            run_id: &self.run_id,
            contract: CONTRACT,
            machine: machine.clone(),
            switchable: true,
            health: status.health(),
            problems: troubles.iter().map(|t| t.sentence()).collect(),
            status,
        }
    }
}

/// The parts lie beside each other. `version` and `state`, which the contract asks for, are those
/// of `status`.
#[derive(Debug, Serialize)]
pub struct Report<'a> {
    app: &'static str,
    run_id: &'a str,
    contract: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    machine: Option<Machine>,
    /// It can be turned off and on ([`crate::switch`]).
    switchable: bool,
    health: Health,
    problems: Vec<String>,
    #[serde(flatten)]
    status: Status,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use ws_api::{Engine, EngineState, Midi, MidiState, Output, OutputState, PowerState};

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
            ("switchable", json!(true)),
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
        // Its name can change while it runs.
        service.name(None);
        assert_eq!(told(&service, MidiState::Open).get("machine"), None);

        let off = service.report(Status {
            state: PowerState::Off,
            ..Status::default()
        });
        let off = serde_json::to_value(off).unwrap();
        assert_eq!(
            (&off["state"], &off["health"]),
            (&json!("off"), &json!("ok"))
        );
    }
}
