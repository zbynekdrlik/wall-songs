//! Which sources there are on this computer, whoever sends them.

use crate::name::{computer, on};
use crate::stream::{NdiError, start};
use grafton_ndi::{Finder, FinderOptions};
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
    finder: Finder,
    computer: String,
    since: Instant,
}

impl Sight {
    /// Begins to look. The runtime is `library` when given, otherwise the installed one.
    pub fn open(library: Option<&Path>) -> Result<Sight, NdiError> {
        let (ndi, _) = start(library)?;
        let finder = Finder::new(&ndi, &FinderOptions::new()).map_err(NdiError::Look)?;
        Ok(Sight {
            finder,
            computer: computer(),
            since: Instant::now(),
        })
    }

    /// All of them; `None` at the beginning, when some may be missing. One that has ended can stay
    /// in it for some seconds.
    pub fn here(&self) -> Result<Option<Vec<Seen>>, NdiError> {
        if self.since.elapsed() < FIRST_LOOK {
            return Ok(None);
        }
        let sources = self.finder.current_sources().map_err(NdiError::Look)?;
        let seen = sources.iter().filter_map(|source| {
            let name = on(&self.computer, source.name())?.into();
            let address = source.address().map_or("", |address| address.as_str());
            let address = address.into();
            Some(Seen { name, address })
        });
        Ok(Some(seen.collect()))
    }
}
