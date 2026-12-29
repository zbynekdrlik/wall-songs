//! The configuration as the rig sees and changes it: JSON with a schema, and lists of what can be
//! chosen. It is kept in `config.toml`, which people write as well.

use crate::config::Config;
use serde::Serialize;
use serde_json::{Map, Value};
use std::io::ErrorKind;
use std::path::{Component, Path};
use ws_model::Theme;
use ws_wire::{EARLIEST, SLOTS};

/// Its titles are what a person reads in the form of dcontroller, so they are Slovak.
pub const SCHEMA: &str = include_str!("config.schema.json");

/// The meaning of the JSON. dcontroller gives a saved configuration back only while it is the
/// same, so it changes only with the meaning, not with every version.
const SHAPE: u32 = 1;

/// The rates that a Dante network can have.
const RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];

#[derive(Serialize)]
struct Told<'a> {
    version: u32,
    #[serde(flatten)]
    config: &'a Config,
}

/// All of it as JSON, with everything that the file leaves out.
pub fn told(config: &Config) -> Result<String, String> {
    let version = SHAPE;
    serde_json::to_string(&Told { version, config }).map_err(|e| e.to_string())
}

/// The configuration that `body` asks for instead of `now`, or what is wrong with it: the key
/// first. Paths are those of the file, seen from `root`.
pub fn asked(root: &Path, now: &Config, body: Value) -> Result<Config, String> {
    let Value::Object(mut body) = body else {
        return Err("the configuration is not an object".into());
    };
    let before: Value = serde_json::from_str(&told(now)?).map_err(|e| e.to_string())?;
    if let Some(key) = missing(&before, &body) {
        // A part alone would set everything else back.
        return Err(format!(
            "{key} is missing, the whole configuration is needed"
        ));
    }
    let version = body.remove("version").unwrap_or_default();
    if version != SHAPE {
        return Err(format!("version = {version} is not {SHAPE}"));
    }
    let config: Config = serde_path_to_error::deserialize(Value::Object(body))
        .map_err(|e| format!("{}: {}", e.path(), e.inner()))?;
    config.check()?;
    sensible(now, &config)?;
    allowed(root, now, &config)?;
    Ok(config)
}

/// The first key that is there now and not in `new`.
fn missing(now: &Value, new: &Map<String, Value>) -> Option<String> {
    let now = now.as_object()?;
    now.iter().find_map(|(key, now)| match new.get(key) {
        None => Some(key.clone()),
        Some(Value::Object(new)) => missing(now, new).map(|inner| format!("{key}.{inner}")),
        Some(_) => None,
    })
}

/// What would only be a slip in a form. The file may say it: the wall is worth more than the
/// sound, so nothing of this keeps the picture away, nor another change.
fn sensible(now: &Config, new: &Config) -> Result<(), String> {
    let blank = |text: &str| text.trim().is_empty();
    if new.ndi.name != now.ndi.name && blank(&new.ndi.name) {
        return Err("ndi.name: the stream has no name".into());
    }
    if new.backgrounds.name != now.backgrounds.name && blank(&new.backgrounds.name) {
        return Err("backgrounds.name: the stream has no name".into());
    }
    let Some(sound) = new.sound.as_ref().filter(|_| new.sound != now.sound) else {
        return Ok(());
    };
    if blank(&sound.device) {
        return Err("sound.device: the device has no name".into());
    }
    if blank(&sound.interface) {
        return Err("sound.interface: the network card has no name".into());
    }
    if sound.channels.is_empty() || sound.channels.iter().any(|name| blank(name)) {
        return Err("sound.channels: there is no channel, or one has no name".into());
    }
    let names = sound.channels.iter().chain(&sound.record);
    let mut names: Vec<_> = names.chain(&sound.own).collect();
    names.sort();
    if names.iter().any(|name| blank(name)) || names.windows(2).any(|two| two[0] == two[1]) {
        return Err("sound.record: a channel has no name, or two have the same".into());
    }
    if !RATES.contains(&sound.rate) {
        return Err(format!(
            "sound.rate = {} is not one of {RATES:?}",
            sound.rate
        ));
    }
    if sound.early_ms.is_some() && sound.own.is_empty() {
        return Err("sound.early_ms: there is no channel in own that could be early".into());
    }
    if let Some(early) = sound.early_ms.filter(|early| *early > EARLIEST) {
        return Err(format!("sound.early_ms = {early} is over {EARLIEST}"));
    }
    match sound.slot {
        Some(slot) if slot >= SLOTS => Err(format!("sound.slot = {slot} is not under {SLOTS}")),
        _ => Ok(()),
    }
}

/// What can be changed only in the file, and which files can be named from outside.
fn allowed(root: &Path, now: &Config, new: &Config) -> Result<(), String> {
    if new.port != now.port {
        return Err("port is read only: this page would go away".into());
    }
    if new.tls != now.tls {
        let port = |config: &Config| config.tls.as_ref().map(|tls| tls.port);
        let key = match port(new) == port(now) {
            true => "name",
            false => "port",
        };
        return Err(format!("tls.{key} is read only: this page would go away"));
    }
    if new.ai.address != now.ai.address {
        return Err("ai.address is read only: the key goes there".into());
    }
    if new.ndi.runtime != now.ndi.runtime {
        return Err("ndi.runtime is read only: it is a program that is run".into());
    }
    // Without `[wall]` nothing is left to run.
    if new.wall.is_some() && new.start_of_resolume() != now.start_of_resolume() {
        return Err("wall.start is read only: it is a program that is run".into());
    }
    if new.backgrounds.folders != now.backgrounds.folders {
        return Err("backgrounds.folders is read only: they are anywhere on the computer".into());
    }
    for (key, now, new) in [
        ("song", &now.song, &new.song),
        ("theme", &now.theme, &new.theme),
    ] {
        let Some(new) = new.as_ref().filter(|_| new != now) else {
            continue;
        };
        let mut parts = new.components().peekable();
        if parts.peek().is_none() || parts.any(|part| !matches!(part, Component::Normal(_))) {
            return Err(format!("{key}: {new:?} is not in the folder of wall-songs"));
        }
        if key == "theme" {
            // Without a theme that can be used there is no picture at all.
            let told = |e: String| format!("theme: {}: {e}", new.display());
            let text = std::fs::read_to_string(root.join(new)).map_err(|e| told(e.to_string()))?;
            Theme::from_toml(&text).map_err(|e| told(e.to_string()))?;
        }
    }
    Ok(())
}

/// What a form offers, by the names in `x-options` of the schema.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Sources {
    midi_ports: Vec<String>,
    themes: Vec<String>,
    errors: Vec<String>,
}

pub fn sources(root: &Path, ports: Result<Vec<String>, String>) -> Sources {
    let mut errors = Vec::new();
    let mut or_none = |list: Result<Vec<String>, String>| {
        list.unwrap_or_else(|e| {
            errors.push(e);
            Vec::new()
        })
    };
    Sources {
        midi_ports: or_none(ports),
        themes: or_none(themes(root)),
        errors,
    }
}

/// The files in the folder `themes`, as the configuration names them.
fn themes(root: &Path) -> Result<Vec<String>, String> {
    let told = |e: std::io::Error| format!("themes: {e}");
    let files = match std::fs::read_dir(root.join("themes")) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        files => files.map_err(told)?,
    };
    let mut themes = Vec::new();
    for file in files {
        let name = file.map_err(told)?.file_name();
        let name = name.to_string_lossy();
        if name.ends_with(".toml") {
            themes.push(format!("themes/{name}"));
        }
    }
    themes.sort_unstable();
    Ok(themes)
}

#[cfg(test)]
mod tests;
