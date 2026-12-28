//! `wall-songs-ears [--root DIR]`: a Dante device that receives the band, makes values out of it
//! and tells them to the service. It has no window and no console on Windows.
//!
//! It stays at one path when wall-songs is updated: the Dante network lets it in by that path.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod choice;
mod device;
mod early;
mod feed;
mod hall;
mod tape;

use device::{Device, Heard};
use serde::Deserialize;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::{Duration, Instant, SystemTime};
use tracing::{error, info, warn};
use ws_wire::own::{self, Own, Playing};
use ws_wire::power::{self, PowerState};
use ws_wire::{EVERY, Message, Settings, State, Tape, file, hall as wire, program, recording};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How often the configuration and the device are looked at.
const LOOK: Duration = Duration::from_secs(1);
/// The pause between two looks for new values, of which there are 375 in a second. The device
/// must not wake anybody up: that could hold its thread.
const PAUSE: Duration = Duration::from_millis(2);
/// Without a device there is nothing to look for.
const IDLE: Duration = Duration::from_millis(100);
/// Values that wait to be told, and packets.
const ROOM: usize = 64;
/// So many answers are read in one look. On Windows one of them can be that nobody took the last
/// message, and there is not more than one message in a look.
const ANSWERS: usize = 2;

/// What the ears need to know from `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct File {
    /// The number of the service's page; the messages go to the same number.
    port: u16,
    sound: Option<Settings>,
}

impl Default for File {
    fn default() -> File {
        File {
            port: ws_api::DEFAULT_PORT,
            sound: None,
        }
    }
}

fn main() -> ExitCode {
    program::main("wall-songs-ears", run)
}

fn run(root: &Path) -> Result<(), String> {
    // Not "wall-songs-ears": the old files of a program are found by how their names begin.
    let _logs = ws_logs::start(root, "ears", "info")?;
    info!(version = VERSION, root = %root.display(), "wall-songs-ears starting");
    // On Windows nobody sees what it prints, so the reason goes into the log as well, which is
    // written only as long as `_logs` lives.
    listen(root).inspect_err(|e| error!(error = e, "the ears end"))
}

/// Listens until the program is stopped.
fn listen(root: &Path) -> Result<(), String> {
    let folder = root.join("ears").join("state");
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    // A second one would be another device with the same name in the Dante network.
    let _alone = program::alone("wall-songs-ears", &folder.join("running"))?;
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
    let (hear, heard) = sync_channel(ROOM);
    let (tell, packets) = sync_channel(ROOM);
    let mut ears = Ears {
        root: root.into(),
        folder,
        hear,
        tell,
        file: File::default(),
        device: None,
        state: State::Unset,
        tape: None,
        own: None,
        trouble: None,
        switch: PowerState::On,
        unread: None,
    };
    let (mut look, mut say) = (Instant::now(), Instant::now());
    // When a page wanted to hear the hall, and which song it was when somebody said so.
    let (mut wished, mut played) = (None, None);
    loop {
        let now = Instant::now();
        if due(&mut look, LOOK, now) {
            ears.look();
        }
        for answer in answers(&socket) {
            match answer {
                Answer::Wish => wished = Some(now),
                Answer::Plays(playing) => played = Some((now, playing)),
            }
        }
        if let Some(device) = &ears.device {
            device.listen(wished.is_some_and(|at| is_new(at, wire::OVER, now)));
            let playing = played.filter(|(at, _)| is_new(*at, own::OVER, now));
            device.plays(playing.map_or_else(Playing::default, |(_, playing)| playing));
            ears.own = device.own();
        }
        // When the service does not run, nobody hears it. That is no trouble of ours.
        let to = (Ipv4Addr::LOCALHOST, ears.file.port);
        for packet in packets.try_iter() {
            let _ = socket.send_to(&wire::write(&packet), to);
        }
        // Values and hits are all in the newest ones.
        let sound = heard.try_iter().last();
        if sound.is_some() || due(&mut say, EVERY, now) {
            let message = Message {
                state: ears.state.clone(),
                tape: ears.tape.clone(),
                own: ears.own,
                device: ears.file.sound.as_ref().map(|sound| sound.device.clone()),
                sound,
            };
            let _ = socket.send_to(&message.write(), to);
        }
        let pause = if ears.device.is_some() { PAUSE } else { IDLE };
        std::thread::sleep(pause);
    }
}

/// What the service says.
#[derive(Debug, PartialEq)]
enum Answer {
    /// Somebody listens to the hall.
    Wish,
    Plays(Playing),
}

/// What it has said since the last look.
fn answers(socket: &UdpSocket) -> Vec<Answer> {
    let mut bytes = [0; 64];
    let all = (0..ANSWERS).filter_map(|_| {
        let length = socket.recv(&mut bytes).ok()?;
        let bytes = &bytes[..length];
        if bytes == wire::WISH {
            return Some(Answer::Wish);
        }
        Playing::read(bytes).map(Answer::Plays)
    });
    all.collect()
}

/// Whether something that was said at that moment still counts.
fn is_new(at: Instant, over: Duration, now: Instant) -> bool {
    now.saturating_duration_since(at) < over
}

/// Whether the moment `next` has come; then the next one is `every` later.
fn due(next: &mut Instant, every: Duration, now: Instant) -> bool {
    let due = now >= *next;
    if due {
        *next = now + every;
    }
    due
}

struct Ears {
    root: PathBuf,
    /// Where the device keeps what it remembers. It stays when wall-songs is updated.
    folder: PathBuf,
    hear: SyncSender<Heard>,
    tell: SyncSender<Vec<u8>>,
    file: File,
    device: Option<Device>,
    state: State,
    tape: Option<Tape>,
    own: Option<Own>,
    /// Why the configuration cannot be taken over, or why there is no device for it.
    trouble: Option<String>,
    /// Whether wall-songs is on, as it could be read the last time.
    switch: PowerState,
    /// Why it cannot be read now.
    unread: Option<String>,
}

impl Ears {
    /// Takes a changed configuration over and sees how the device is doing.
    fn look(&mut self) {
        let trouble = self.follow().err();
        if trouble != self.trouble {
            match &trouble {
                Some(trouble) => warn!(trouble, "the configuration"),
                None => info!("the configuration is good again"),
            }
            self.trouble.clone_from(&trouble);
        }
        // A device that runs goes on with what it was told before the file was broken.
        let (state, tape, own) = match (&self.device, trouble) {
            (Some(device), _) => device.state(),
            (None, Some(why)) => (State::Failed(why), None, None),
            (None, None) => (State::Unset, None, None),
        };
        if own.map(|own| own.connected) != self.own.map(|own| own.connected) {
            info!(?own, "the band's own track");
        }
        (self.tape, self.own) = (tape, own);
        if state != self.state {
            info!(?state, "now");
            self.state = state;
        }
    }

    /// Whether nobody wants to hear the band. A file that cannot be read changes nothing.
    fn off(&mut self) -> bool {
        let read = power::read(&self.root);
        let unread = read.as_ref().err().cloned();
        if unread != self.unread {
            if let Some(error) = &unread {
                warn!(error, state = self.switch.name(), "it stays as it is");
            }
            self.unread = unread;
        }
        if let Ok(state) = read
            && state != self.switch
        {
            info!(state = state.name(), "wall-songs is switched");
            self.switch = state;
        }
        self.switch == PowerState::Off
    }

    fn follow(&mut self) -> Result<(), String> {
        if self.off() {
            // The device leaves the Dante network. Its settings are read again when it is on.
            self.device = None;
            self.file.sound = None;
            return Ok(());
        }
        let file: File = file::config(&self.root)?;
        if file.sound != self.file.sound {
            // The old one has to be gone first: both would want the same name and ports.
            self.device = None;
        }
        self.file = file;
        if let (Some(settings), None) = (&self.file.sound, &self.device) {
            let recordings = self.root.join("recordings");
            let (hear, tell) = (self.hear.clone(), self.tell.clone());
            let device = Device::start(settings, &self.folder, &recordings, hear, tell)?;
            self.device = Some(device);
        }
        if let Some(device) = &self.device {
            let until = recording::read(&self.root)?;
            device.record(until.filter(|until| until.duration_since(SystemTime::now()).is_ok()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_counts_for_its_time() {
        let at = Instant::now();
        let is = |ms| is_new(at, LOOK, at + Duration::from_millis(ms));
        assert!(is(0) && is(999));
        assert!(!is(1_000) && !is(1_001));
    }

    #[test]
    fn something_that_is_due_is_due_again_after_its_time() {
        let start = Instant::now();
        let mut next = start;
        let mut at = |ms| due(&mut next, LOOK, start + Duration::from_millis(ms));
        assert!(at(0));
        assert!(!at(1) && !at(999));
        assert!(at(1_500), "a second later at the latest");
        assert!(!at(2_499));
        assert!(at(2_500));
    }
}
