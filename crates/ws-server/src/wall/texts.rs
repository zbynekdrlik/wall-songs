//! The texts that Presenter writes into Resolume itself (zbynekdrlik/wall-songs#110). Presenter has
//! this computer in a list of its settings. While it is switched on there and Resolume is off,
//! everybody sees a fault that is none; while it is switched off and Resolume runs, the songs have
//! no words. So it follows whether Resolume runs, however that was started, and also while
//! wall-songs is turned off.
//!
//! Presenter is told once at every change: what somebody switches there afterwards stays.

use super::Wall;
use crate::config::Config;
use rig_service::Machine;
use std::convert::Infallible;
use std::time::{Duration, Instant};
use tokio::time::{MissedTickBehavior, interval, sleep};
use tracing::{info, warn};
use ws_rig::presenter::walls::Walls;

const PATIENCE: Patience = Patience {
    look: Duration::from_millis(500),
    gone: Duration::from_secs(30),
    again: Duration::from_secs(5),
};

#[derive(Debug, Clone, Copy)]
struct Patience {
    /// How often is looked whether Resolume runs.
    look: Duration,
    /// So long without a picture it is off. A short stop does not take its words away.
    gone: Duration,
    /// After Presenter has not taken it.
    again: Duration,
}

/// Where Presenter is, and what this computer is called in the network.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    presenter: String,
    here: Machine,
}

impl Place {
    /// `None` too when the songs have no Resolume here: what Presenter has under the name of this
    /// computer is somebody else's then, like the Arena of the LED wall.
    pub fn of(config: &Config) -> Option<Place> {
        if config.is_alone() {
            return None;
        }
        Some(Place {
            presenter: config.presenter.url.clone()?,
            here: config.machine.clone()?,
        })
    }

    /// `host` is the name of this computer, with or without its network, or one of its addresses.
    fn is_here(&self, host: &str) -> bool {
        let name = host.split_once('.').map_or(host, |(name, _)| name);
        let by_address = self.here.addresses.iter().any(|address| address == host);
        by_address || name.eq_ignore_ascii_case(&self.here.name)
    }

    /// Presenter writes into the Resolume of this computer from now on, or no more.
    async fn tell(&self, on: bool) -> Result<(), String> {
        let walls = Walls::new(&self.presenter)?;
        let all = walls.all().await?;
        let mut ours = all.iter().filter(|wall| self.is_here(&wall.host));
        let name = &self.here.name;
        let wall = match (ours.next(), ours.next()) {
            (Some(wall), None) => wall,
            // Nothing there can show a fault, or nobody knows which one is meant.
            _ if !on => return Ok(()),
            (None, _) => return Err(format!("nemá v nastaveniach počítač {name}")),
            (Some(_), Some(_)) => {
                return Err(format!("má v nastaveniach počítač {name} viackrát"));
            }
        };
        if wall.is_enabled != on {
            walls.turn(wall, on).await?;
            info!(on, wall.label, "whether Presenter writes into Resolume");
        }
        Ok(())
    }
}

/// Whether Resolume runs, for Presenter.
#[derive(Debug, Default)]
struct Runs {
    /// Since when no pictures of it come.
    gone: Option<Instant>,
    runs: Option<bool>,
}

impl Runs {
    /// `sends` is `None` when nobody can say it. Then everything stays.
    fn look(&mut self, sends: Option<bool>, now: Instant, gone: Duration) -> Option<bool> {
        self.gone = (sends == Some(false)).then(|| self.gone.unwrap_or(now));
        let is_gone = self.gone.is_some_and(|since| now - since >= gone);
        match sends {
            Some(true) => self.runs = Some(true),
            Some(false) if is_gone => self.runs = Some(false),
            _ => {}
        }
        self.runs
    }
}

/// Tells Presenter as long as the program runs.
pub async fn follow(wall: &Wall) -> Infallible {
    follow_with(wall, PATIENCE).await
}

async fn follow_with(wall: &Wall, patience: Patience) -> Infallible {
    let mut runs = Runs::default();
    // What Presenter took last, and whether it did not take the next one.
    let (mut taken, mut failed) = (None, false);
    let mut look = interval(patience.look);
    look.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        look.tick().await;
        let (place, sends) = wall.for_presenter();
        let on = runs.look(sends, Instant::now(), patience.gone);
        let wanted = place.zip(on);
        if wanted == taken && !failed {
            continue;
        }
        let told = match &wanted {
            Some((place, on)) => place.tell(*on).await,
            // The configuration has no Presenter any more.
            None => Ok(()),
        };
        let error = told.err();
        failed = error.is_some();
        // The same reason at every attempt is told once.
        if wall.textless(error.clone()) {
            warn!(?error, ?on, "whether Presenter hears about Resolume");
        }
        match failed {
            true => sleep(patience.again).await,
            false => taken = wanted,
        }
    }
}

#[cfg(test)]
mod tests;
