//! Which sources there are on this computer, whoever sends them.

use crate::name::{computer, on};
use crate::stream::{NdiError, start};
use grafton_ndi::{Finder, FinderOptions};
use std::path::Path;
use std::time::{Duration, Instant};

/// The sources answer one after the other, all of them within a second (measured on #23).
const FIRST_LOOK: Duration = Duration::from_secs(2);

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

    /// Their names, as their programs call them; `None` at the beginning, when some may be
    /// missing.
    pub fn here(&self) -> Result<Option<Vec<String>>, NdiError> {
        if self.since.elapsed() < FIRST_LOOK {
            return Ok(None);
        }
        let sources = self.finder.current_sources().map_err(NdiError::Look)?;
        let names = sources.iter().filter_map(|s| on(&self.computer, s.name()));
        Ok(Some(names.map(Into::into).collect()))
    }
}
