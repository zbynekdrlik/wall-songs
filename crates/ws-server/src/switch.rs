//! Turns wall-songs off and on and gives it another configuration, while the page stays: one
//! change at a time, and whoever comes meanwhile is sent away. Whether it is on is kept in a file
//! ([`power`]), so off lasts over a restart.

use crate::bench::Bench;
use crate::board::Board;
use crate::config::{Config, edit};
use crate::input::Inlet;
use crate::report::{Report, Service};
use crate::settings;
use crate::work::{Files, Work};
use rig_service::{etag, if_match_allows};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{Mutex as Turn, OwnedMutexGuard};
use tokio::task::spawn_blocking;
use tracing::{info, warn};
use ws_wire::file::replace;
use ws_wire::power::{self, PowerState};

/// Why something is not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Another change is being made.
    Busy,
    /// Nobody said which configuration the new one is for.
    Blind,
    /// The configuration is not the one that the new one is for.
    Stale,
    Wrong(String),
    /// It should have worked.
    Failed(String),
}

pub struct Switch {
    root: PathBuf,
    /// Played instead of the band, from the beginning every time it is turned on.
    files: Option<Files>,
    board: Arc<Board>,
    bench: Arc<Bench>,
    service: Arc<Service>,
    /// `None` while it is off. Whoever holds it is making a change.
    work: Arc<Turn<Option<Work>>>,
    /// The way into the work that runs now.
    way: Arc<Mutex<Option<Inlet>>>,
}

type Held = OwnedMutexGuard<Option<Work>>;

impl Switch {
    pub fn new(
        root: PathBuf,
        files: Option<Files>,
        board: Arc<Board>,
        bench: Arc<Bench>,
        service: Arc<Service>,
    ) -> Arc<Switch> {
        Arc::new(Switch {
            root,
            files,
            board,
            bench,
            service,
            work: Arc::default(),
            way: Arc::default(),
        })
    }

    /// For the page: it leads to the work that runs now, and nowhere while there is none.
    pub fn inlet(&self) -> Inlet {
        let way = self.way.clone();
        Arc::new(move |arrived| {
            let now = way.lock().unwrap_or_else(PoisonError::into_inner).clone();
            if let Some(inlet) = now {
                inlet(arrived);
            }
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn report(&self) -> Report<'_> {
        self.service.report(self.board.status())
    }

    /// The program starts: on or off as it was left.
    pub async fn begin(&self, config: Config) -> Result<(), String> {
        let mut work = self.work.lock().await;
        // The wall is worth more than the switch.
        let state = power::read(&self.root).unwrap_or_else(|e| {
            warn!(error = e, "it is on");
            PowerState::On
        });
        info!(state = state.name(), "wall-songs begins");
        match state {
            PowerState::On => self.start(&mut work, config).await,
            PowerState::Off => {
                self.stop(&mut work).await;
                Ok(())
            }
        }
    }

    /// The program ends; the state stays as it is.
    pub async fn end(&self) {
        let work = self.work.lock().await.take();
        if let Some(work) = work {
            work.stop().await;
        }
    }

    /// Turns it on or off.
    pub async fn turn(self: &Arc<Self>, to: PowerState, from: SocketAddr) -> Result<(), Refused> {
        let switch = self.clone();
        self.alone(|mut work| async move {
            match to {
                PowerState::On if work.is_none() => {
                    // With a file that cannot be read there would be no picture.
                    let config = Config::load(&switch.root).map_err(Refused::Wrong)?;
                    power::write(&switch.root, to).map_err(Refused::Failed)?;
                    switch.service.name(config.machine.clone());
                    switch
                        .start(&mut work, config)
                        .await
                        .map_err(Refused::Failed)?;
                }
                PowerState::On => power::write(&switch.root, to).map_err(Refused::Failed)?,
                PowerState::Off => {
                    power::write(&switch.root, to).map_err(Refused::Failed)?;
                    switch.stop(&mut work).await;
                }
            }
            info!(state = to.name(), %from, "wall-songs is switched");
            Ok(())
        })
        .await
    }

    /// Takes over the configuration that `body` says, made from the one with the tag `is_for`.
    /// Returns it as it is now.
    pub async fn configure(
        self: &Arc<Self>,
        body: Value,
        is_for: Option<String>,
        from: SocketAddr,
    ) -> Result<String, Refused> {
        let is_for = is_for.ok_or(Refused::Blind)?;
        let switch = self.clone();
        self.alone(|mut work| async move {
            let (text, before) = Config::written(&switch.root).map_err(Refused::Failed)?;
            let told = settings::told(&before).map_err(Refused::Failed)?;
            if !if_match_allows(&is_for, &etag(&told)) {
                return Err(Refused::Stale);
            }
            let config = settings::asked(&switch.root, &before, body).map_err(Refused::Wrong)?;
            let text = edit::apply(&text, &config).map_err(Refused::Failed)?;
            let file = switch.root.join(Config::FILE);
            replace(&file, &text)
                .map_err(|e| Refused::Failed(format!("{}: {e}", file.display())))?;
            let now = settings::told(&config).map_err(Refused::Failed)?;
            info!(before = told, now, %from, "the configuration is changed");

            let config = Config::load(&switch.root).map_err(Refused::Failed)?;
            switch.service.name(config.machine.clone());
            if work
                .as_ref()
                .is_some_and(|work| differs(work.config(), &config))
            {
                switch.halt(&mut work).await;
                switch
                    .start(&mut work, config)
                    .await
                    .map_err(Refused::Failed)?;
            }
            Ok(now)
        })
        .await
    }

    /// Makes a change when no other one is being made, and to its end: whoever asked for it may go
    /// away meanwhile.
    async fn alone<T, F>(&self, change: impl FnOnce(Held) -> F) -> Result<T, Refused>
    where
        T: Send + 'static,
        F: Future<Output = Result<T, Refused>> + Send + 'static,
    {
        let work = self.work.clone().try_lock_owned();
        let work = work.map_err(|_| Refused::Busy)?;
        let done = tokio::spawn(change(work)).await;
        done.map_err(|e| Refused::Failed(e.to_string()))?
    }

    async fn start(&self, work: &mut Option<Work>, config: Config) -> Result<(), String> {
        self.board.clear(PowerState::On);
        let (root, files, board) = (self.root.clone(), self.files.clone(), self.board.clone());
        let bench = self.bench.clone();
        let started = spawn_blocking(move || {
            bench.switch(PowerState::On);
            Work::start(&root, config, files.as_ref(), &board)
        });
        let started = started.await.map_err(|e| e.to_string()).flatten();
        let started = started.inspect_err(|e| self.board.failed(e.clone()))?;
        *self.way.lock().unwrap_or_else(PoisonError::into_inner) = Some(started.inlet());
        *work = Some(started);
        Ok(())
    }

    /// Everything is given back, the graphics card of the pictures for the AI too.
    async fn stop(&self, work: &mut Option<Work>) {
        self.halt(work).await;
        let bench = self.bench.clone();
        if let Err(e) = spawn_blocking(move || bench.switch(PowerState::Off)).await {
            warn!(error = %e, "the graphics card may still be open");
        }
        self.board.clear(PowerState::Off);
    }

    async fn halt(&self, work: &mut Option<Work>) {
        *self.way.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(work) = work.take() {
            work.stop().await;
        }
    }
}

/// Whether the work has to start again. The program that listens reads its part itself, and how
/// this computer is called has nothing to do with the picture.
fn differs(now: &Config, new: &Config) -> bool {
    let same = Config {
        sound: now.sound.clone(),
        machine: now.machine.clone(),
        ..new.clone()
    };
    same != *now
}

#[cfg(test)]
mod tests;
