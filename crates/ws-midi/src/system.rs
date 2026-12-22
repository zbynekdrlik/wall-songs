//! The MIDI ports of this computer. This is the only place that touches them, and it is thin on
//! purpose: no test can run it without a port.

use crate::note::{Heard, Note, Sink};
use crate::port::Inputs;
use midir::{Ignore, MidiInput, MidiInputConnection};
use std::time::Instant;

/// How this program is called in the lists of MIDI programs (Linux shows it).
const CLIENT: &str = "wall-songs";

pub struct System;

impl Inputs for System {
    type Open = MidiInputConnection<()>;

    fn names(&mut self) -> Result<Vec<String>, String> {
        let input = input()?;
        let ports = input.ports();
        // A port can disappear between the two questions.
        Ok(ports
            .iter()
            .filter_map(|port| input.port_name(port).ok())
            .collect())
    }

    fn open(&mut self, name: &str, hear: Sink) -> Result<Self::Open, String> {
        let input = input()?;
        let port = input
            .ports()
            .into_iter()
            .find(|port| input.port_name(port).is_ok_and(|n| n == name))
            .ok_or("it disappeared")?;
        let heard = move |_: u64, message: &[u8], _: &mut ()| {
            let at = Instant::now();
            if let Some(note) = Note::from_message(message) {
                hear(Heard { at, note });
            }
        };
        input
            .connect(&port, CLIENT, heard, ())
            .map_err(|e| e.to_string())
    }
}

fn input() -> Result<MidiInput, String> {
    let mut input = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
    // The clock of Ableton is on the same port, 24 messages a beat.
    input.ignore(Ignore::All);
    Ok(input)
}
