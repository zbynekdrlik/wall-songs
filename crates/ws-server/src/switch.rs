//! Turns wall-songs off and on and gives it another configuration, while the page stays: one
//! change at a time, and whoever comes meanwhile is sent away. Whether it is on is kept in a file
//! ([`power`]), so off lasts over a restart.

use crate::bench::Bench;
use crate::board::Board;
use crate::config::{Config, edit};
use crate::input::Inlet;
use crate::report::{Report, Service};
use crate::settings;
use crate::wall::texts::Place;
use crate::work::{Files, Work};
use rig_service::{etag, if_match_allows};
use serde_json::Value;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{Mutex as Turn, Notify, OwnedMutexGuard};
use tokio::task::spawn_blocking;
use tracing::{info, warn};
use ws_api::EngineState;
use ws_wire::file::replace;
use ws_wire::power::{self, PowerState};

/// After a start that failed.
const AGAIN: Duration = Duration::from_secs(5);
/// How often is looked whether the wall is drawn.
const LOOK: Duration = Duration::from_millis(100);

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
    /// A page in a browser asked for more than it may.
    Page,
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
    /// It did not start.
    failed: Notify,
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
            failed: Notify::new(),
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

    /// What others than the work need from the configuration.
    fn known(&self, config: &Config) {
        self.service.name(config);
        let start = config.start_of_resolume();
        self.board.wall.alone(config.is_alone());
        self.board.wall.sources(config.names(), start);
        self.board.wall.place(Place::of(config));
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn report(&self) -> Report<'_> {
        self.service.report(self.board.status())
    }

    /// The program starts: on or off as it was left. What is played from files is always on:
    /// somebody wants to see it now.
    pub async fn begin(&self, config: Config) -> Result<(), String> {
        self.known(&config);
        let mut work = self.work.lock().await;
        let left = match self.files {
            Some(_) => Ok(PowerState::On),
            None => power::read(&self.root),
        };
        // The wall is worth more than the switch.
        let state = left.unwrap_or_else(|e| {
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

    /// Never returns. After a change that did not start, nothing is on the wall, and nobody may
    /// be there to see it: it is tried again until it works or somebody turns it off.
    pub async fn mend(&self) -> Infallible {
        loop {
            self.failed.notified().await;
            tokio::time::sleep(AGAIN).await;
            let mut work = self.work.lock().await;
            if !self.is_missing(&work) {
                continue;
            }
            let root = self.root.clone();
            let loaded = spawn_blocking(move || Config::load(&root)).await;
            let started = match loaded.map_err(|e| e.to_string()).flatten() {
                Ok(config) => {
                    self.known(&config);
                    self.start(&mut work, config).await
                }
                Err(e) => Err(self.broken(e)),
            };
            match started {
                Ok(()) => info!("it works again"),
                Err(e) => warn!(error = e, "it still does not start"),
            }
        }
    }

    /// Whether it is on and does not work.
    fn is_missing(&self, work: &Option<Work>) -> bool {
        work.is_none() && self.board.state() == PowerState::On
    }

    /// The program ends; the state stays as it is.
    pub async fn end(&self) {
        self.halt(&mut *self.work.lock().await).await;
    }

    /// Turns it on or off.
    pub async fn turn(self: &Arc<Self>, to: PowerState, from: SocketAddr) -> Result<(), Refused> {
        let switch = self.clone();
        self.alone(|mut work| async move {
            let root = switch.root.clone();
            let starts = to == PowerState::On && work.is_none();
            let config = aside(move || {
                // With a file that cannot be read there would be no picture.
                let config = starts.then(|| Config::load(&root)).transpose();
                let config = config.map_err(Refused::Wrong)?;
                power::write(&root, to).map_err(Refused::Failed)?;
                Ok(config)
            });
            let config = config.await?;
            info!(state = to.name(), %from, "wall-songs is switched");
            if let Some(config) = config {
                switch.known(&config);
                switch.bench(to).await;
                let started = switch.start(&mut work, config).await;
                started.map_err(Refused::Failed)?;
            }
            if to == PowerState::Off {
                switch.stop(&mut work).await;
            }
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
            let root = switch.root.clone();
            let (now, config) = aside(move || change(&root, body, &is_for, from)).await?;
            let other = work.as_ref().is_some_and(|w| differs(w.config(), &config));
            let other = other || switch.is_missing(&work);
            if other {
                // The wall leaves the streams by the names that they have now.
                switch.halt(&mut work).await;
            }
            switch.known(&config);
            if other {
                let started = switch.start(&mut work, config).await;
                started.map_err(Refused::Failed)?;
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
        let films = self.bench.films().clone();
        let start = move || Work::start(&root, config, files.as_ref(), &board, films);
        let started = spawn_blocking(start);
        let started = started.await.map_err(|e| e.to_string()).flatten();
        let started = started.map_err(|e| self.broken(e))?;
        *self.way.lock().unwrap_or_else(PoisonError::into_inner) = Some(started.inlet());
        *work = Some(started);
        tokio::spawn(get_ready(self.board.clone(), self.bench.clone()));
        Ok(())
    }

    /// The page tells why, and it is tried again.
    fn broken(&self, why: String) -> String {
        self.board.failed(why.clone());
        self.failed.notify_one();
        why
    }

    /// Everything is given back, the graphics card of the pictures for the AI too.
    async fn stop(&self, work: &mut Option<Work>) {
        self.halt(work).await;
        self.bench(PowerState::Off).await;
        self.board.clear(PowerState::Off);
    }

    /// It waits for a drawing that is being made. A change of the settings does not: the wall
    /// would be dark for as long.
    async fn bench(&self, state: PowerState) {
        let bench = self.bench.clone();
        if let Err(e) = spawn_blocking(move || bench.switch(state)).await {
            warn!(error = %e, "the drawings for the AI are not switched");
        }
    }

    async fn halt(&self, work: &mut Option<Work>) {
        *self.way.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if let Some(work) = work.take() {
            self.board.wall.leave().await;
            work.stop().await;
        }
    }
}

/// Opens the card for the pictures of the page once the wall is drawn: the wall comes first, and
/// two cards are never opened at the same time. Nobody waits for it.
async fn get_ready(board: Arc<Board>, bench: Arc<Bench>) {
    while board.status().engine.state != EngineState::Drawing {
        if board.state() == PowerState::Off {
            return;
        }
        tokio::time::sleep(LOOK).await;
    }
    let ready = spawn_blocking(move || bench.get_ready()).await;
    if let Err(e) = ready.map_err(|e| e.to_string()).flatten() {
        warn!(
            error = e,
            "the first drawing for the page will hold up the wall"
        );
    }
}

/// Files take their time: not on the threads of the page.
async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Refused> + Send + 'static,
) -> Result<T, Refused> {
    let done = spawn_blocking(work).await;
    done.map_err(|e| Refused::Failed(e.to_string()))?
}

/// Writes the configuration that `body` says into the file. Returns it as the rig sees it and as
/// it is used here.
fn change(
    root: &Path,
    body: Value,
    is_for: &str,
    from: SocketAddr,
) -> Result<(String, Config), Refused> {
    let (text, before) = Config::written(root).map_err(Refused::Failed)?;
    let told = settings::told(&before).map_err(Refused::Failed)?;
    if !if_match_allows(is_for, &etag(&told)) {
        return Err(Refused::Stale);
    }
    let config = settings::asked(root, &before, body).map_err(Refused::Wrong)?;
    let now = settings::told(&config).map_err(Refused::Failed)?;
    if config != before {
        let text = edit::apply(&text, &config).map_err(Refused::Failed)?;
        let file = root.join(Config::FILE);
        let written = replace(&file, &text);
        written.map_err(|e| Refused::Failed(format!("{}: {e}", file.display())))?;
        info!(before = told, now, %from, "the configuration is changed");
    }
    Ok((now, Config::load(root).map_err(Refused::Failed)?))
}

/// Whether the work has to start again. The programs that listen and that switch the wall read
/// their parts themselves, and how this computer and its page are called has nothing to do with
/// the picture.
fn differs(now: &Config, new: &Config) -> bool {
    let same = Config {
        sound: now.sound.clone(),
        machine: now.machine.clone(),
        tls: now.tls.clone(),
        wall: now.wall.clone(),
        ..new.clone()
    };
    same != *now
}

#[cfg(test)]
mod tests;
