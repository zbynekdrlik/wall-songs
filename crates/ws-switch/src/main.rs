//! `wall-songs-switch [--root DIR]`: makes the two NDI sources that the wall takes, for the texts
//! and for what is behind them, and points them to Resolume or to wall-songs. The service says
//! to which; without the service it is Resolume. It has no window and no console on Windows.
//!
//! No picture goes through it, and whoever receives one goes on when it ends (measured on #23).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod again;
mod pair;
mod talk;
mod wall;

use pair::Ndi;
use std::path::Path;
use std::process::ExitCode;
use tracing::{error, info};
use wall::Wall;
use ws_wire::program;

const NAME: &str = "wall-songs-switch";

fn main() -> ExitCode {
    program::main(NAME, run)
}

fn run(root: &Path) -> Result<(), String> {
    let (folder, version) = (root.join("logs"), env!("CARGO_PKG_VERSION"));
    let begun = wstack_log::start("switch", version, Some(&folder), "info");
    let _log = begun.map_err(|e| e.to_string())?;
    info!(root = %root.display(), "{NAME} starting");
    // On Windows nobody sees what it prints, so the reason goes into the log as well, which is
    // written only as long as `_log` lives.
    switch(root).inspect_err(|e| error!(error = e, "the switch ends"))
}

/// Works until the program is stopped or has to start again, which its task does.
fn switch(root: &Path) -> Result<(), String> {
    // A second one would make sources with other names, and nobody would know which is which.
    let _alone = program::alone(NAME, &root.join("switch.running"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut wall = Wall::new(root.into(), Ndi::default());
    Err(runtime
        .block_on(talk::follow(&mut wall, again::start))
        .into())
}
