//! Which sources there are on this computer, whoever sends them.

use crate::name::{computer, on};
use crate::pulse::Pulse;
use crate::stream::{NdiError, start};
use grafton_ndi::{Finder, FinderOptions, Ndi, Source};
use std::path::Path;
use std::time::{Duration, Instant};

/// The sources answer one after the other, all of them within a second (measured on #23).
const FIRST_LOOK: Duration = Duration::from_secs(2);

/// A source of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// As its program calls it.
    pub name: String,
    /// Where it is. A source that is made again has another one than before, or the same name twice.
    pub address: String,
}

pub struct Sight {
    ndi: Ndi,
    finder: Finder,
    computer: String,
    since: Instant,
    pulses: Vec<Pulse>,
}

impl Sight {
    /// Begins to look. The runtime is `library` when given, otherwise the installed one.
    pub fn open(library: Option<&Path>) -> Result<Sight, NdiError> {
        let (ndi, _) = start(library)?;
        let finder = Finder::new(&ndi, &FinderOptions::new()).map_err(NdiError::Look)?;
        Ok(Sight {
            ndi,
            finder,
            computer: computer(),
            since: Instant::now(),
            pulses: Vec::new(),
        })
    }

    /// All of them; `None` at the beginning, when some may be missing. One that has ended can stay
    /// in it for some seconds.
    pub fn here(&self) -> Result<Option<Vec<Seen>>, NdiError> {
        if self.since.elapsed() < FIRST_LOOK {
            return Ok(None);
        }
        let sources = self.finder.current_sources().map_err(NdiError::Look)?;
        let seen = sources.iter().filter_map(|source| self.seen(source));
        Ok(Some(seen.collect()))
    }

    fn seen(&self, source: &Source) -> Option<Seen> {
        let name = on(&self.computer, source.name())?.into();
        let address = source.address().map_or("", |address| address.as_str());
        let address = address.into();
        Some(Seen { name, address })
    }

    /// Whether pictures of these come, `None` where that is not known yet. Each has a receiver from
    /// here for as long as it is asked for, the others of before have none any more.
    pub fn moves<const N: usize>(
        &mut self,
        sources: [Option<&Seen>; N],
    ) -> Result<[Option<bool>; N], NdiError> {
        let mut before = std::mem::take(&mut self.pulses);
        let mut moves = [None; N];
        for (moves, of) in moves.iter_mut().zip(sources) {
            let Some(of) = of else { continue };
            let pulse = match before.iter().position(|pulse| pulse.is_of(of)) {
                Some(at) => Some(before.swap_remove(at)),
                None => self.pulse(of)?,
            };
            if let Some(mut pulse) = pulse {
                *moves = pulse.moves();
                self.pulses.push(pulse);
            }
        }
        Ok(moves)
    }

    fn pulse(&self, of: &Seen) -> Result<Option<Pulse>, NdiError> {
        let sources = self.finder.current_sources().map_err(NdiError::Look)?;
        let mut sources = sources.into_iter();
        let source = sources.find(|source| self.seen(source).as_ref() == Some(of));
        source
            .map(|source| Pulse::feel(&self.ndi, source, of))
            .transpose()
    }
}
