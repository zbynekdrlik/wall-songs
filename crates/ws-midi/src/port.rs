//! One MIDI port, found by the start of its name. Nobody tells us that a port is gone, so the
//! list of ports is looked at again and again.

use crate::class::Class;
use crate::note::Sink;
use crate::worker::Worker;
use std::time::Duration;

/// How often the list of ports is looked at.
const LOOK: Duration = Duration::from_secs(1);

/// The MIDI inputs of a computer.
pub trait Inputs: Send + 'static {
    /// An open port. It is closed when this is dropped.
    type Open;

    fn names(&mut self) -> Result<Vec<String>, String>;

    fn open(&mut self, name: &str, hear: Sink) -> Result<Self::Open, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Port {
    /// Open, with its full name.
    Open(String),
    /// Not open, with the reason. It is tried again.
    Closed(String),
}

/// Listens to the first port whose name starts with `wanted`, opens it again when it comes back,
/// and tells every change. It listens until the returned value is dropped.
pub fn listen<I: Inputs>(
    inputs: I,
    wanted: String,
    hear: Sink,
    mut told: impl FnMut(Port) + Send + 'static,
) -> std::io::Result<Worker> {
    let class = Class::now();
    Worker::spawn("midi", move |stop| {
        let mut watch = Watch {
            inputs,
            wanted,
            hear,
            open: None,
            last: None,
        };
        loop {
            // The library changes it on a thread of its own, some time after a port was opened.
            class.keep();
            if let Some(news) = watch.look() {
                told(news);
            }
            if stop.after(LOOK) {
                return;
            }
        }
    })
}

struct Watch<I: Inputs> {
    inputs: I,
    wanted: String,
    hear: Sink,
    open: Option<(String, I::Open)>,
    last: Option<Port>,
}

impl<I: Inputs> Watch<I> {
    /// Looks at the ports once; returns what changed.
    fn look(&mut self) -> Option<Port> {
        let now = self.port();
        if self.last.as_ref() == Some(&now) {
            return None;
        }
        self.last = Some(now.clone());
        Some(now)
    }

    fn port(&mut self) -> Port {
        let names = match self.inputs.names() {
            Ok(names) => names,
            Err(e) => {
                self.open = None;
                return Port::Closed(e);
            }
        };
        if let Some((name, _)) = &self.open
            && names.contains(name)
        {
            return Port::Open(name.clone());
        }
        // The old one is closed before the new one is opened.
        self.open = None;
        let Some(name) = names.iter().find(|name| name.starts_with(&self.wanted)) else {
            let there = if names.is_empty() {
                "there is none at all".into()
            } else {
                format!("there are: {}", names.join(", "))
            };
            return Port::Closed(format!(
                "no MIDI input starts with {:?}, {there}",
                self.wanted
            ));
        };
        match self.inputs.open(name, self.hear.clone()) {
            Ok(open) => {
                self.open = Some((name.clone(), open));
                Port::Open(name.clone())
            }
            Err(e) => Port::Closed(format!("{name}: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{Heard, Note};
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    /// The ports of a computer that does not exist, seen from outside.
    #[derive(Default)]
    struct Computer {
        names: Vec<String>,
        broken: Option<String>,
        refuses: bool,
        /// Who listens now, by port.
        open: Vec<(String, Sink)>,
        opened: usize,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Computer>>);

    struct Opened {
        computer: Fake,
        name: String,
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            let mut computer = self.computer.0.lock().unwrap();
            computer.open.retain(|(name, _)| *name != self.name);
        }
    }

    impl Inputs for Fake {
        type Open = Opened;

        fn names(&mut self) -> Result<Vec<String>, String> {
            let computer = self.0.lock().unwrap();
            match &computer.broken {
                Some(why) => Err(why.clone()),
                None => Ok(computer.names.clone()),
            }
        }

        fn open(&mut self, name: &str, hear: Sink) -> Result<Opened, String> {
            let mut computer = self.0.lock().unwrap();
            if computer.refuses {
                return Err("in use".into());
            }
            assert!(computer.open.is_empty(), "one port at a time");
            computer.open.push((name.into(), hear));
            computer.opened += 1;
            Ok(Opened {
                computer: self.clone(),
                name: name.into(),
            })
        }
    }

    impl Fake {
        fn set(&self, change: impl FnOnce(&mut Computer)) {
            change(&mut self.0.lock().unwrap());
        }

        fn plug(&self, names: &[&str]) {
            self.set(|c| c.names = names.iter().map(|n| n.to_string()).collect());
        }

        fn press(&self, note: Note) {
            let open = self.0.lock().unwrap().open.clone();
            for (_, hear) in open {
                let at = Instant::now();
                hear(Heard { at, note });
            }
        }
    }

    fn watch(fake: &Fake) -> Watch<Fake> {
        Watch {
            inputs: fake.clone(),
            wanted: "Ableton-FOH".into(),
            hear: Arc::new(|_| {}),
            open: None,
            last: None,
        }
    }

    fn closed(news: Option<Port>) -> String {
        match news {
            Some(Port::Closed(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_port_is_found_by_the_start_of_its_name() {
        let fake = Fake::default();
        fake.plug(&["Not Ableton-FOH", "Ableton-FOH 2", "Ableton-FOH"]);
        let mut watch = watch(&fake);
        assert_eq!(watch.look(), Some(Port::Open("Ableton-FOH 2".into())));
        assert_eq!(watch.look(), None, "nothing new");
        fake.set(|c| assert_eq!((c.opened, c.open.len()), (1, 1)));
    }

    #[test]
    fn a_missing_port_is_told_once_with_those_that_are_there() {
        let fake = Fake::default();
        let mut watch = watch(&fake);
        let why = closed(watch.look());
        assert!(
            why.contains("\"Ableton-FOH\"") && why.contains("none"),
            "{why}"
        );
        assert_eq!(watch.look(), None);
        fake.plug(&["Piano", "Drums"]);
        assert!(closed(watch.look()).contains("Piano, Drums"));
    }

    #[test]
    fn a_port_that_comes_back_is_opened_again() {
        let fake = Fake::default();
        fake.plug(&["Ableton-FOH"]);
        let mut watch = watch(&fake);
        watch.look();
        fake.plug(&[]);
        closed(watch.look());
        fake.set(|c| assert!(c.open.is_empty(), "the lost port is closed"));
        fake.plug(&["Ableton-FOH"]);
        assert_eq!(watch.look(), Some(Port::Open("Ableton-FOH".into())));
        fake.set(|c| assert_eq!((c.opened, c.open.len()), (2, 1)));
    }

    #[test]
    fn a_port_that_cannot_be_opened_is_tried_again() {
        let fake = Fake::default();
        fake.plug(&["Ableton-FOH"]);
        fake.set(|c| c.refuses = true);
        let mut watch = watch(&fake);
        assert_eq!(closed(watch.look()), "Ableton-FOH: in use");
        fake.set(|c| c.refuses = false);
        assert_eq!(watch.look(), Some(Port::Open("Ableton-FOH".into())));
    }

    #[test]
    fn without_midi_on_the_computer_the_reason_is_told_and_the_port_closed() {
        let fake = Fake::default();
        fake.plug(&["Ableton-FOH"]);
        let mut watch = watch(&fake);
        watch.look();
        fake.set(|c| c.broken = Some("no MIDI here".into()));
        assert_eq!(closed(watch.look()), "no MIDI here");
        fake.set(|c| assert!(c.open.is_empty()));
    }

    #[test]
    fn notes_come_through_until_the_listener_is_dropped() {
        let fake = Fake::default();
        fake.plug(&["Ableton-FOH"]);
        let (hear, heard) = channel();
        let (tell, told) = channel();
        let sink: Sink = Arc::new(move |note| hear.send(note).unwrap());
        let listener = listen(fake.clone(), "Ableton".into(), sink, move |port| {
            tell.send(port).unwrap()
        });
        let patience = Duration::from_secs(30);
        let port = told.recv_timeout(patience).unwrap();
        assert_eq!(port, Port::Open("Ableton-FOH".into()));
        let note = Note {
            channel: 12,
            number: 4,
            velocity: 100,
        };
        let before = Instant::now();
        fake.press(note);
        let got = heard.recv_timeout(patience).unwrap();
        assert_eq!(got.note, note);
        assert!(got.at >= before);
        drop(listener);
        fake.set(|c| assert!(c.open.is_empty(), "the port is closed"));
        assert!(heard.recv().is_err(), "nobody can send any more");
    }
}
