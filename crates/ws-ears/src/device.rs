//! The Dante device: it is kept running, its sound goes through an ear, and how it is doing is
//! told in one of the states of the messages.

use crate::choice::{Choice, Talk};
use crate::feed::Feed;
use crate::hall::Hall;
use crate::tape::{Part, Tape};
use dlink::{
    Block, Config, HostError, Kept, KeptState, Link, Map, Phase, Place, Process, SubState,
    SubStatus, slots,
};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, UdpSocket};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::SyncSender;
use std::time::SystemTime;
use tracing::{info, warn};
use ws_model::Sound;
use ws_sound::Ear;
use ws_wire::own::{Own, Playing};
use ws_wire::{Settings, State, Tape as Told, clock};

/// The settings are checked by the service too, which does not know dlink.
const _: () = assert!(slots::SLOTS == ws_wire::SLOTS);

/// A sound with its moment.
pub type Heard = (i64, Sound);

/// The device of the configuration. It stops when this is dropped.
pub struct Device {
    kept: Kept,
    heard: Group,
    /// None when there are no channels for it.
    recorded: Option<Recorded>,
    /// The band's own track; none when there are no channels for it.
    own: Option<Track>,
}

/// The channels of the band's own track, and which song it is.
#[derive(Clone)]
struct Track {
    channels: Range<usize>,
    talk: Arc<Talk>,
}

/// The real sound of the songs, and who wants it: a file and a page.
#[derive(Clone)]
struct Recorded {
    group: Group,
    tape: Tape,
    hall: Hall,
}

/// Some of the channels of the device, beside each other, with the way of their sound.
#[derive(Clone)]
struct Group {
    channels: Range<usize>,
    way: Arc<Way>,
}

impl Device {
    /// Returns at once; the device comes when its network card is there and is tried again until
    /// it runs. What it remembers from Dante Controller, its patches too, is kept in `folder`;
    /// recordings go to `recordings`, and what a page listens to is told as packets.
    pub fn start(
        settings: &Settings,
        folder: &Path,
        recordings: &Path,
        hear: SyncSender<Heard>,
        tell: SyncSender<Vec<u8>>,
    ) -> Result<Device, String> {
        if settings.channels.is_empty() {
            return Err("channels = [] receives nothing".into());
        }
        if settings.own.is_empty() && settings.early_ms.is_some() {
            return Err("early_ms is for own, and there is none".into());
        }
        if let Some(slot) = settings.slot
            && slot >= slots::SLOTS
        {
            return Err(format!("slot = {slot} is not under {}", slots::SLOTS));
        }
        let (settings, state_file) = (settings.clone(), folder.join("dante.toml"));
        let place = place(&settings.interface);
        let split = config(&settings, &state_file, (None, None)).split()?;
        let group = |channels: Range<usize>| Group {
            channels,
            way: Arc::new(Way {
                rate: settings.rate,
                handover: split.rx_path_ns - split.latency_ns,
                now: AtomicI64::new(split.rx_path_ns as i64),
            }),
        };
        let [drums, hall, track] = places(&settings);
        let all = track.end;
        let heard = group(drums);
        let own = (!track.is_empty()).then(|| Track {
            channels: track,
            talk: Arc::default(),
        });
        let recorded = (!hall.is_empty()).then(|| {
            let recorded = group(hall);
            let parts = [(&recorded, ".wav"), (&heard, ".motions.wav")];
            let parts = parts.map(|(group, ending)| Part {
                channels: group.channels.clone(),
                ending,
            });
            // What drives the motions can be another sound then, and the drums are kept as well.
            let drums = own.as_ref().map(|own| Part {
                channels: own.channels.start..own.channels.start + 1,
                ending: ".drums.wav",
            });
            let parts = parts.into_iter().chain(drums).collect();
            let tape = Tape::new(recordings.into(), parts, settings.rate);
            let hall = Hall::new(recorded.channels.clone(), settings.rate, tell);
            Recorded {
                group: recorded,
                tape,
                hall,
            }
        });
        let (listened, taped, track) = (heard.clone(), recorded.clone(), own.clone());
        let start = move |place: &Place| {
            let ports = ports(&settings, place, &state_file);
            if ports.0.is_none()
                && let Some(address) = address(place)
                && let Some(why) = refused(|port| UdpSocket::bind((address, port)))
            {
                return Err(HostError::Run(why));
            }
            info!(device = settings.device, ports = ?ports.0, "the Dante device starts");
            let config = config(&settings, &state_file, ports);
            let recorder = match &taped {
                Some(Recorded { group, tape, hall }) => {
                    let feeds = tape.feed().and_then(|tape| Ok([tape, hall.feed()?]));
                    let feeds = feeds.map_err(|e| HostError::Run(format!("the recorder: {e}")))?;
                    Some((group.clone(), feeds))
                }
                None => None,
            };
            let early = settings.early_ms.unwrap_or(0);
            let choice = track.clone().map(|Track { channels, talk }| {
                let both = [listened.channels.clone(), channels];
                Choice::new(both, early, settings.rate, talk)
            });
            let listener = Listener::new(listened.clone(), choice, recorder, hear.clone());
            let map = Map {
                rx: (0..all).collect(),
                tx: Vec::new(),
            };
            Link::start(&config, place, map, listener)
        };
        let kept = Kept::spawn(place, start).map_err(|e| e.to_string())?;
        Ok(Device {
            kept,
            heard,
            recorded,
            own,
        })
    }

    /// How it is doing, how the recording is, and the band's own track. It also has to be asked now
    /// and then for the moments of the values to be right: another latency can come from Dante
    /// Controller or from who sends the sound.
    pub fn state(&self) -> (State, Option<Told>, Option<Own>) {
        let is_sent = |channels: &Range<usize>| {
            let connected = self.kept.with(|link| {
                let all = link.rx_channels();
                let channels = all.get(channels.clone()).unwrap_or_default();
                connected(channels.iter().filter_map(|channel| channel.status))
            });
            connected.unwrap_or(false)
        };
        let connected = |group: &Group| {
            self.kept.with(|link| {
                let rx = &link.media().rx;
                if let Some(latency) = rx.playout() {
                    let later = group.channels.clone().map(|channel| rx.delay(channel));
                    group.way.is(latency, later);
                }
            });
            is_sent(&group.channels)
        };
        let told = self.recorded.as_ref().map(|Recorded { group, tape, .. }| {
            let (file, error) = tape.told();
            Told {
                connected: connected(group),
                until: tape.until(),
                file,
                error,
            }
        });
        let own = self.own.as_ref().map(|Track { channels, talk }| {
            talk.is_connected(is_sent(channels));
            talk.told()
        });
        let state = state(&self.kept.state(), connected(&self.heard));
        (state, told, own)
    }

    /// Which of the two drives the motions now. That changes in the middle of a song.
    pub fn own(&self) -> Option<Own> {
        self.own.as_ref().map(|own| own.talk.told())
    }

    /// Which song it is.
    pub fn plays(&self, playing: Playing) {
        if let Some(own) = &self.own
            && own.talk.playing() != playing
        {
            info!(song = playing.song, own = playing.own, "what is played");
            own.talk.plays(playing);
        }
    }

    /// Until when somebody wants the real sound of the songs, if anybody does now.
    pub fn record(&self, until: Option<SystemTime>) {
        if let Some(recorded) = &self.recorded {
            recorded.tape.want(until);
        }
    }

    /// Whether a page listens to the hall.
    pub fn listen(&self, wanted: bool) {
        if let Some(recorded) = &self.recorded {
            recorded.hall.want(wanted);
        }
    }
}

/// How long the sound is on its way: from the moment it was played until the device wants it to be
/// used.
struct Way {
    rate: u32,
    /// The part that is always the same, in nanoseconds.
    handover: u64,
    /// All of it, in nanoseconds.
    now: AtomicI64,
}

impl Way {
    /// The device waits for the sound for `latency` samples, and for as many more as the sender of
    /// a channel asks for: `later`, for every channel.
    fn is(&self, latency: u64, later: impl Iterator<Item = u64>) {
        let samples = latency + later.max().unwrap_or(0);
        let now = self.handover + samples * 1_000_000_000 / u64::from(self.rate);
        let now = i64::try_from(now).unwrap_or(0);
        if self.now.swap(now, Ordering::Relaxed) != now {
            info!(ms = now as f64 / 1e6, "the sound has another way now");
        }
    }
}

/// One channel is enough to hear something.
fn connected(mut channels: impl Iterator<Item = SubStatus>) -> bool {
    channels.any(|status| status.state() == SubState::Connected)
}

/// A network card is named the way the system names it, or by its address.
fn place(interface: &str) -> Place {
    match interface.parse() {
        Ok(address) => Place::Ip(address),
        Err(_) => Place::Iface(interface.into()),
    }
}

/// The channels of the drums, of the hall and of the band's own track, in the order of
/// [`config`]. New channels come last: a patch belongs to the place of a channel.
fn places(settings: &Settings) -> [Range<usize>; 3] {
    let mut next = 0;
    [&settings.channels, &settings.record, &settings.own].map(|names| {
        let first = next;
        next += names.len();
        first..next
    })
}

type Ports = (Option<dlink::Ports>, Option<u16>);

/// The ports of the slot in the configuration, or those that the device had last time, which are
/// kept beside its state. The first time it takes the first that are free on this network card:
/// other Dante devices of the computer have some already.
fn ports(settings: &Settings, place: &Place, state_file: &Path) -> Ports {
    if let Some(slot) = settings.slot {
        let (ports, process) = slots::slot(slot);
        return (Some(ports), Some(process));
    }
    match address(place) {
        Some(address) => slots::pick(&Place::Ip(address), state_file, None, None),
        None => (None, None),
    }
}

/// Whether the ports are not free because the network does not let this program in. One that
/// another device holds already is told as taken, so all of them are tried.
fn refused(bind: impl Fn(u16) -> std::io::Result<UdpSocket>) -> Option<String> {
    let ports = (0..slots::SLOTS).map(|slot| slots::slot(slot).0.arc);
    let error = ports
        .filter_map(|port| bind(port).err())
        .find(|e| e.kind() == ErrorKind::PermissionDenied)?;
    Some(format!(
        "the Dante network does not let this program in, its path has to be on the list: {error}"
    ))
}

fn address(place: &Place) -> Option<Ipv4Addr> {
    if let Place::Ip(address) = place {
        return Some(*address);
    }
    let cards = dstack::host::interfaces().map_err(|e| e.to_string());
    match cards.and_then(|cards| dstack::daemon::find_interface(place, &cards)) {
        Ok(card) => card.map(|card| card.ip),
        Err(e) => {
            warn!(error = e, "the network card cannot be looked up");
            None
        }
    }
}

fn config(settings: &Settings, state_file: &PathBuf, (ports, process): Ports) -> Config {
    let mut config = Config::new(settings.device.as_str(), state_file)
        .rx(settings
            .channels
            .iter()
            .chain(&settings.record)
            .chain(&settings.own)
            .map(String::as_str))
        // The ear takes the samples as they are, so nothing has to be converted.
        .sample_rate(settings.rate)
        .product("New Level", "wall-songs");
    if let Some(ports) = ports {
        config = config.ports(ports);
    }
    if let Some(process) = process {
        config = config.process_id(process);
    }
    config
}

/// The words of Windows and Linux for "this program may not".
const REFUSED: [&str; 2] = ["os error 10013", "os error 13)"];

fn state(kept: &KeptState, connected: bool) -> State {
    match kept.phase {
        Phase::Waiting => State::Waiting,
        Phase::Running if connected => State::Hearing,
        Phase::Running => State::Unconnected,
        Phase::Retrying => {
            let why = kept.last_error.clone().unwrap_or_default();
            if REFUSED.iter().any(|refused| why.contains(refused)) {
                State::Refused
            } else {
                State::Failed(why)
            }
        }
    }
}

/// Gets the sound block by block on the thread of the device. It must not wait there.
struct Listener {
    ear: Ear,
    /// Nanoseconds from one sample to the next.
    sample: f64,
    heard: Group,
    /// With the band's own track there are two sounds that can drive the motions.
    choice: Option<Choice>,
    /// The channels with the real sound: for the file, and for a page.
    recorder: Option<(Group, [Feed; 2])>,
    last: Option<Last>,
    hear: SyncSender<Heard>,
}

/// Where the last block ended: the number of the next sample, as the network counts them, and when
/// that one is played.
struct Last {
    start: u64,
    at: i64,
}

impl Listener {
    fn new(
        heard: Group,
        choice: Option<Choice>,
        recorder: Option<(Group, [Feed; 2])>,
        hear: SyncSender<Heard>,
    ) -> Listener {
        let rate = heard.way.rate;
        Listener {
            ear: Ear::new(rate),
            sample: 1e9 / f64::from(rate),
            heard,
            choice,
            recorder,
            last: None,
            hear,
        }
    }

    /// How many samples the device left out before this block, because the computer was too busy.
    /// The number says it exactly, but it also jumps when the clock of the network is set. Then the
    /// block is played right after the last one, and nothing is missing.
    fn left_out(&mut self, block: &Block<'_>) -> u64 {
        let place = block.start().zip(block.play_at());
        let long = |samples: u64| (samples as f64 * self.sample) as i64;
        let missing = self
            .last
            .as_ref()
            .zip(place)
            .map_or(0, |(last, (start, at))| {
                let missing = start.saturating_sub(last.start);
                let is_later = at - last.at >= long(missing) / 2;
                if is_later { missing } else { 0 }
            });
        let frames = block.frames() as u64;
        self.last = place.map(|(start, at)| Last {
            start: start + frames,
            at: at + long(frames),
        });
        missing
    }
}

impl Process for Listener {
    fn process(&mut self, block: &mut Block<'_>) {
        // Without the clock of the network a block has no time; then it is taken as just played.
        let used = block.play_at().unwrap_or_else(clock::now);
        let played = |group: &Group| used - group.way.now.load(Ordering::Relaxed);
        let frames = block.frames();
        let missing = self.left_out(block);
        let mut no_output = [];
        let block: &Block<'_> = match &mut self.choice {
            Some(choice) => &Block::new(frames, choice.choose(block), &mut no_output),
            None => block,
        };
        if let Some((group, feeds)) = &mut self.recorder {
            let at = played(group);
            // The file has its place for it. A page that listens hears less of a hole without one.
            let [file, page] = feeds;
            file.skip(missing);
            file.take(at, block);
            page.take(at, block);
        }
        let start = played(&self.heard);
        for i in 0..frames {
            let channels = self.heard.channels.clone();
            let count = channels.len() as f64;
            let sum: f64 = channels.map(|channel| block.input(channel)[i]).sum();
            if let Some(sound) = self.ear.hear((sum / count) as f32) {
                let at = start + (i as f64 * self.sample) as i64;
                // When nobody takes them, the values are old by the time somebody does.
                let _ = self.hear.try_send((at, sound));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstack::device::DeviceState;
    use std::sync::mpsc::sync_channel;
    use std::time::{Duration, Instant};

    fn settings(more: &str) -> Settings {
        let text = format!("device = \"wall\"\ninterface = \"Dante\"\n{more}");
        toml::from_str(&text).unwrap()
    }

    /// Nobody listens to the hall.
    fn recorder(group: Group, tape: &Tape) -> Option<(Group, [Feed; 2])> {
        let hall = Hall::new(group.channels.clone(), 48_000, sync_channel(1).0);
        Some((group, [tape.feed().unwrap(), hall.feed().unwrap()]))
    }

    #[test]
    fn every_trouble_has_its_state() {
        let kept = |phase, error: Option<&str>| KeptState {
            phase,
            starts: 1,
            last_error: error.map(String::from),
            looks: 1,
        };
        let taken = "run: ARC on UDP 4440: Only one usage of each socket address (os error 10048)";
        let closed = "run: ARC on UDP 4440: forbidden by its access permissions. (os error 10013)";
        let closed_here = "run: ARC on UDP 4440: Permission denied (os error 13)";
        for (phase, error, connected, expected) in [
            (Phase::Waiting, None, false, State::Waiting),
            (Phase::Running, None, true, State::Hearing),
            (Phase::Running, None, false, State::Unconnected),
            // What was wrong before it ran is over.
            (Phase::Running, Some(closed), true, State::Hearing),
            (Phase::Retrying, Some(closed), false, State::Refused),
            (Phase::Retrying, Some(closed_here), false, State::Refused),
            (
                Phase::Retrying,
                Some(taken),
                false,
                State::Failed(taken.into()),
            ),
            (Phase::Retrying, None, false, State::Failed(String::new())),
        ] {
            assert_eq!(state(&kept(phase, error), connected), expected, "{error:?}");
        }
    }

    #[test]
    fn one_channel_with_sound_is_enough() {
        let of = |state| {
            let status = SubStatus::ALL.iter().find(|status| status.state() == state);
            *status.unwrap()
        };
        let (good, bad) = (of(SubState::Connected), of(SubState::Error));
        for (channels, expected) in [
            (vec![], false),
            (vec![bad, of(SubState::Pending)], false),
            (vec![bad, good], true),
        ] {
            let told = format!("{channels:?}");
            assert_eq!(connected(channels.into_iter()), expected, "{told}");
        }
    }

    #[test]
    fn without_a_slot_the_device_keeps_the_ports_it_had() {
        let folder = std::env::temp_dir().join(format!("ws-ports-{}", std::process::id()));
        let state = folder.join("state.toml");
        let settings = settings("");
        let ports = |place: &str, state| super::ports(&settings, &self::place(place), state);
        let first = ports("127.0.0.1", &state);
        assert!(first.0.is_some() && first.1.is_some());
        let kept = slots::kept_file(&state);
        let text = std::fs::read_to_string(&kept).unwrap();
        assert_eq!(text.trim().parse().ok(), first.1);
        // Sets before this one are free now, which other tests do not reach.
        std::fs::write(&kept, "13").unwrap();
        assert_eq!(ports("127.0.0.1", &state).1, Some(13));
        let nowhere = ports("no such card", &state);
        assert!(nowhere.0.is_none() && nowhere.1.is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_closed_network_is_told_from_ports_that_are_taken() {
        let error = |what: ErrorKind| Err(std::io::Error::from(what));
        assert_eq!(refused(|_| error(ErrorKind::AddrInUse)), None);
        // Another device of the computer has the first ports.
        let closed = |port| match port {
            4440 => error(ErrorKind::AddrInUse),
            _ => error(ErrorKind::PermissionDenied),
        };
        assert!(refused(closed).unwrap().contains("not let this program in"));
        assert_eq!(refused(|_| UdpSocket::bind("127.0.0.1:0")), None);
        // Windows says it with a number, which makes the state.
        if cfg!(windows) {
            let error = |_| Err(std::io::Error::from_raw_os_error(10013));
            assert!(refused(error).unwrap().contains(REFUSED[0]));
        }
    }

    #[test]
    fn the_device_only_receives_at_the_rate_of_the_network() {
        let more = "channels = [\"a\", \"b\"]\nown = [\"d\", \"e\"]\nrecord = [\"c\"]\nslot = 3";
        let settings = settings(more);
        let ports = ports(&settings, &place(&settings.interface), Path::new("x.toml"));
        assert_eq!(ports.1, Some(3));
        let config = config(&settings, &"x.toml".into(), ports);
        assert_eq!(config.device_rate(), 96_000);
        assert!(!config.converts());
        assert!(config.directions() == dlink::Directions::of(true, false));
        assert_eq!(
            config.device().unwrap().rx,
            ["a", "b", "c", "d", "e"],
            "patches stay"
        );
        assert_eq!(places(&settings), [0..2, 2..3, 3..5]);
        // About 15 ms, so a hit is old already when it is noticed.
        let path = config.split().unwrap().rx_path_ns;
        assert!((5_000_000..20_000_000).contains(&path), "{path}");
    }

    #[test]
    fn a_channel_gets_the_name_of_the_settings_and_keeps_its_patch() {
        let file = std::env::temp_dir().join(format!("ws-names-{}.toml", std::process::id()));
        // As a version before dstack 1.5.3 left it.
        let kept = "name = \"wall\"\nconfig_name = \"wall\"\nrx = [\"track\", \"hall\"]\ntx = []\n\
                    [[subscriptions]]\nrx = 1\ntx_channel = \"drums\"\ntx_device = \"band\"\n";
        std::fs::write(&file, kept).unwrap();
        let names = |more: &str| {
            let config = config(&settings(more), &file, (None, None));
            let state = DeviceState::load_or_default(&config.device().unwrap()).unwrap();
            let patch = state.subscription(0).map(|patch| patch.tx_channel.clone());
            (state.rx, patch)
        };
        let drums = Some("drums".to_string());
        // The old name of the first channel goes to a new one.
        let more = "channels = [\"drums\"]\nrecord = [\"hall\"]\nown = [\"track\"]";
        let expected = ["drums", "hall", "track"].map(String::from).to_vec();
        assert_eq!(names(more), (expected, drums.clone()));
        let more = "channels = [\"all drums\"]\nrecord = [\"hall\"]\nown = [\"track\"]";
        let expected = ["all drums", "hall", "track"].map(String::from).to_vec();
        assert_eq!(names(more), (expected, drums));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn a_device_that_cannot_be_is_refused() {
        let folder = std::env::temp_dir();
        let (hear, _heard) = sync_channel(1);
        let (tell, _packets) = sync_channel(1);
        let start = |more: &str| {
            let settings = settings(more);
            let device = Device::start(&settings, &folder, &folder, hear.clone(), tell.clone());
            device.map(|device| {
                device.record(Some(SystemTime::UNIX_EPOCH + Duration::from_secs(9)));
                device.listen(true);
                device.state()
            })
        };
        let waiting = |tape| Ok((State::Waiting, tape, None));
        assert_eq!(start("slot = 14"), waiting(None), "no such card");
        let told = Told {
            until: Some(9),
            ..Told::default()
        };
        let record = start("slot = 14\nrecord = [\"PA L\", \"PA R\"]");
        assert_eq!(record, waiting(Some(told)));
        assert_eq!(start("slot = 15"), Err("slot = 15 is not under 15".into()));
        assert!(start("channels = []").unwrap_err().contains("channels"));
        assert!(start("early_ms = 1").unwrap_err().contains("early_ms"));
        let own = start("slot = 14\nown = [\"FFT L\"]\nearly_ms = 177").unwrap();
        assert_eq!(own, (State::Waiting, None, Some(Own::default())));
    }

    #[test]
    fn the_device_is_told_which_song_it_is() {
        let folder = std::env::temp_dir();
        let start = |more: &str| {
            let (hear, tell) = (sync_channel(1).0, sync_channel(1).0);
            Device::start(&settings(more), &folder, &folder, hear, tell).unwrap()
        };
        let playing = Playing {
            song: Some(143),
            own: true,
        };
        let device = start("slot = 14\nown = [\"FFT L\"]");
        assert_eq!(device.own(), Some(Own::default()));
        device.plays(playing);
        assert_eq!(device.own.as_ref().unwrap().talk.playing(), playing);
        let without = start("slot = 14");
        without.plays(playing);
        assert_eq!(without.own(), None);
    }

    #[test]
    fn a_network_card_has_a_name_or_an_address() {
        assert_eq!(place("Dante"), Place::Iface("Dante".into()));
        assert_eq!(place("127.0.0.1"), Place::Ip(Ipv4Addr::LOCALHOST));
        assert_eq!(address(&place("127.0.0.1")), Some(Ipv4Addr::LOCALHOST));
        assert_eq!(address(&place("no such card")), None);
    }

    #[test]
    fn the_values_have_the_moment_when_the_sound_was_played() {
        const FRAMES: usize = 128;
        let (hear, heard) = sync_channel(1_000);
        let way = |now| {
            Arc::new(Way {
                rate: 48_000,
                handover: 1_000_000,
                now: AtomicI64::new(now),
            })
        };
        let folder = std::env::temp_dir().join(format!("ws-device-{}", std::process::id()));
        let parts = [(2..3, ".wav"), (0..2, ".motions.wav")];
        let parts = parts.map(|(channels, ending)| Part { channels, ending });
        let tape = Tape::new(folder.clone(), parts.into(), 48_000);
        tape.want(Some(SystemTime::now() + Duration::from_secs(60)));
        // The recorded channel has a longer way than the others.
        let recorded = Group {
            channels: 2..3,
            way: way(5_000_000_000),
        };
        let recorder = recorder(recorded, &tape);
        let way = way(0);
        let both = Group {
            channels: 0..2,
            way: way.clone(),
        };
        let mut listener = Listener::new(both, None, recorder, hear);
        // 14 ms; in the end the sender of the second channel asks for one more.
        way.is(48 * 14, [0, 0].into_iter());
        // Half a second of a quiet deep tone, half as strong and upside down on the second channel.
        let mut out = [];
        let mut ear = Ear::new(48_000);
        let mut expected = Vec::new();
        for number in 0..188_u32 {
            if number == 100 {
                way.is(48 * 14, [0, 48].into_iter());
            }
            // The recorded one is far louder, but the values say nothing about it.
            let mut input = [0.5; 3 * FRAMES];
            for i in 0..FRAMES {
                let seconds = (f64::from(number) * FRAMES as f64 + i as f64) / 48_000.0;
                let sample = 0.032 * (seconds * 60.0 * std::f64::consts::TAU).sin();
                (input[i], input[FRAMES + i]) = (sample, -sample / 2.0);
                expected.extend(ear.hear((sample / 4.0) as f32));
            }
            let at = 1_000_000_000 + i64::from(number) * 128_000_000 / 48;
            let block = Block::new(FRAMES, &input, &mut out);
            listener.process(&mut block.played_at(at));
        }
        let heard: Vec<Heard> = heard.try_iter().collect();
        assert_eq!(heard.len(), 188, "one a block");
        for ((at, _), number) in heard.iter().zip(0..) {
            // The last sample of the block.
            let start = if number < 100 {
                985_000_000
            } else {
                984_000_000
            };
            let expected = start + (number * 128 + 127) * 1_000_000 / 48;
            assert!((at - expected).abs() < 1_000, "{at} {expected}");
        }
        let sounds: Vec<Sound> = heard.into_iter().map(|(_, sound)| sound).collect();
        assert_eq!(sounds, expected, "the middle of both channels");
        drop(listener);
        let low = sounds[187].low;
        assert!(
            (0.1..0.9).contains(&low),
            "{low} would be another one if louder"
        );
        let end = Instant::now() + Duration::from_secs(30);
        let samples = loop {
            let files = std::fs::read_dir(&folder).into_iter().flatten();
            let mut files: Vec<PathBuf> = files.map(|file| file.unwrap().path()).collect();
            files.sort();
            // The one with the sound of the motions is before it.
            if let [_, file] = &files[..]
                && let Ok(file) = hound::WavReader::open(file)
                && file.len() == 188 * FRAMES as u32
            {
                break file
                    .into_samples()
                    .map(Result::unwrap)
                    .collect::<Vec<i32>>();
            }
            assert!(Instant::now() < end, "{files:?}");
            std::thread::sleep(Duration::from_millis(5));
        };
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(samples.iter().all(|sample| *sample == 1 << 22));
    }

    #[test]
    fn a_track_that_comes_early_is_heard_with_the_band() {
        const FRAMES: usize = 128;
        let group = |channels| Group {
            channels,
            way: Arc::new(Way {
                rate: 48_000,
                handover: 0,
                now: AtomicI64::new(0),
            }),
        };
        let folder = std::env::temp_dir().join(format!("ws-early-{}", std::process::id()));
        let parts = [(1..2, ".wav"), (0..1, ".motions.wav"), (2..3, ".drums.wav")];
        let parts = parts.map(|(channels, ending)| Part { channels, ending });
        let tape = Tape::new(folder.clone(), parts.into(), 48_000);
        tape.want(Some(SystemTime::now() + Duration::from_secs(60)));
        let recorder = recorder(group(1..2), &tape);
        let (hear, heard) = sync_channel(1_000);
        let talk = Arc::new(Talk::default());
        talk.is_connected(true);
        talk.plays(Playing {
            song: Some(1),
            own: true,
        });
        let choice = Choice::new([0..1, 2..3], 100, 48_000, talk);
        let mut listener = Listener::new(group(0..1), Some(choice), recorder, hear);
        let mut out = [];
        // The hall has a click at half a second and the track 100 ms before that. The drums have
        // one at a fifth of a second, and it moves nothing.
        let click = |number: usize, at: usize| {
            (0..FRAMES).map(move |i| f64::from(u8::from(number * FRAMES + i == at)))
        };
        for number in 0..250 {
            let clicks = [9_600, 24_000, 19_200].map(|at| click(number, at));
            let input: Vec<f64> = clicks.into_iter().flatten().collect();
            let at = number as i64 * 128_000_000 / 48;
            listener.process(&mut Block::new(FRAMES, &input, &mut out).played_at(at));
        }
        drop(listener);
        let first = heard.try_iter().find(|(_, sound)| sound.level > 0.0);
        let first = first.unwrap().0;
        assert!((500_000_000..504_000_000).contains(&first), "{first}");
        let end = Instant::now() + Duration::from_secs(30);
        let clicks = loop {
            let files = std::fs::read_dir(&folder).into_iter().flatten();
            let mut files: Vec<PathBuf> = files.map(|file| file.unwrap().path()).collect();
            files.sort();
            let clicks: Vec<usize> = files
                .iter()
                .filter_map(|file| hound::WavReader::open(file).ok())
                .filter(|file| file.len() == 250 * FRAMES as u32)
                .filter_map(|file| file.into_samples::<i32>().position(|s| s.unwrap() != 0))
                .collect();
            if clicks.len() == 3 {
                break clicks;
            }
            assert!(Instant::now() < end, "{clicks:?}");
            std::thread::sleep(Duration::from_millis(5));
        };
        std::fs::remove_dir_all(&folder).unwrap();
        let names = "the drums, what drives the motions, and the hall";
        assert_eq!(clicks, [9_600, 24_000, 24_000], "{names}");
    }

    #[test]
    fn what_the_device_leaves_out_is_silence_and_a_set_clock_is_not() {
        const FRAMES: usize = 128;
        let group = |channels| Group {
            channels,
            way: Arc::new(Way {
                rate: 48_000,
                handover: 0,
                now: AtomicI64::new(0),
            }),
        };
        // With a track of the band and without one.
        for has_own in [false, true] {
            let name = format!("ws-hole-{has_own}-{}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let parts = [(1..2, ".wav"), (0..1, ".motions.wav")];
            let parts = parts.map(|(channels, ending)| Part { channels, ending });
            let tape = Tape::new(folder.clone(), parts.into(), 48_000);
            tape.want(Some(SystemTime::now() + Duration::from_secs(60)));
            let recorder = recorder(group(1..2), &tape);
            let (hear, _heard) = sync_channel(1_000);
            let choice = has_own.then(|| Choice::new([0..1, 2..3], 10, 48_000, Arc::default()));
            let mut listener = Listener::new(group(0..1), choice, recorder, hear);
            let mut out = [];
            for number in (0..100).chain(140..250_usize) {
                let loud = [0.0, 0.5, 0.0].map(|sample| [sample; FRAMES]).concat();
                // The clock of the network is set twice when nothing is lost, by 2 ms and by 100 s.
                let set = match number {
                    ..180 => 7,
                    180..200 => 107,
                    _ => 4_800_107,
                };
                // The computer has been on for eleven days.
                let at = 1_000_000_000_000_000 + number as i64 * 128_000_000 / 48;
                let block = Block::new(FRAMES, &loud, &mut out).played_at(at);
                listener.process(&mut block.at(set + (number * FRAMES) as u64));
            }
            drop(listener);
            let end = Instant::now() + Duration::from_secs(30);
            let samples: Vec<i32> = loop {
                let files = std::fs::read_dir(&folder).into_iter().flatten();
                let files = files.map(|file| file.unwrap().path());
                let is_hall = |file: &PathBuf| !file.to_string_lossy().ends_with(".motions.wav");
                let file = files.filter(is_hall).find_map(|file| {
                    let file = hound::WavReader::open(file).ok()?;
                    // Until it is closed it may not say how long it is.
                    (file.len() >= 210 * FRAMES as u32).then_some(file)
                });
                if let Some(file) = file {
                    break file.into_samples().map(Result::unwrap).collect();
                }
                assert!(Instant::now() < end, "no file");
                std::thread::sleep(Duration::from_millis(5));
            };
            std::fs::remove_dir_all(&folder).unwrap();
            assert_eq!(samples.len(), 250 * FRAMES);
            let silent = |place: &usize| samples[*place] == 0;
            let silence: Vec<usize> = (0..samples.len()).filter(silent).collect();
            assert_eq!(silence, (100 * FRAMES..140 * FRAMES).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_recording_has_the_moment_of_its_own_way() {
        // A block that was taken over now, and a way of an hour.
        let folder = std::env::temp_dir().join(format!("ws-way-{}", std::process::id()));
        let parts = [(1..2, ".wav"), (0..1, ".motions.wav")];
        let parts = parts.map(|(channels, ending)| Part { channels, ending });
        let tape = Tape::new(folder.clone(), parts.into(), 48_000);
        tape.want(Some(SystemTime::now() + Duration::from_secs(60)));
        let group = |channels, now| Group {
            channels,
            way: Arc::new(Way {
                rate: 48_000,
                handover: 0,
                now: AtomicI64::new(now),
            }),
        };
        let recorder = recorder(group(1..2, 3_600_000_000_000), &tape);
        let (hear, _heard) = sync_channel(1);
        let mut listener = Listener::new(group(0..1, 0), None, recorder, hear);
        let mut out = [];
        let before = SystemTime::now() - Duration::from_secs(3_600);
        listener.process(&mut Block::new(8, &[0.0; 16], &mut out));
        let end = Instant::now() + Duration::from_secs(30);
        let file = loop {
            if let Some(file) = tape.told().0 {
                break file;
            }
            assert!(Instant::now() < end, "{:?}", tape.told());
            std::thread::sleep(Duration::from_millis(5));
        };
        drop(listener);
        std::fs::remove_dir_all(&folder).unwrap();
        let name = |at: SystemTime| ws_wire::file::stamp(at.into());
        let soon = before + Duration::from_secs(30);
        assert!(
            (name(before - Duration::from_millis(1))..name(soon)).contains(&file),
            "{file}"
        );
    }

    #[test]
    fn a_block_without_a_time_was_just_played() {
        let (hear, heard) = sync_channel(1);
        let way = Way {
            rate: 48_000,
            handover: 0,
            now: AtomicI64::new(1_000),
        };
        let group = Group {
            channels: 0..1,
            way: Arc::new(way),
        };
        let mut listener = Listener::new(group, None, None, hear);
        let mut out = [];
        let input = [0.0; 256];
        let before = clock::now();
        // Two values, but there is room for one: nobody waits.
        listener.process(&mut Block::new(256, &input, &mut out));
        let (at, sound) = heard.recv().unwrap();
        assert!((before - 1_000..=clock::now() + 3_000_000).contains(&at));
        assert_eq!(sound, Sound::SILENCE);
        assert!(heard.try_recv().is_err());
    }
}
