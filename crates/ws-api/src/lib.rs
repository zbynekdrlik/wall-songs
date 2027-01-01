//! What wall-songs says about itself: `GET /api/status` and every message of `GET /api/ws`.
//! The service fills it; the page and the tray read it. What the page `/live` shows and what is
//! tapped there is in [`live`], which program is on the wall in [`wall`], what the lights of the
//! hall do in [`lights`], what is wrong in [`troubles`], and what the pages for preparation say and
//! hear in [`prepare`].

mod lights;
mod live;
pub mod prepare;
mod troubles;
mod wall;

pub use lights::{Lights, LightsTempo, LightsWish, Scene};
pub use live::{ChosenBy, Line, Live, Place, Source, Tap};
pub use rig_service::PowerState;
use serde::{Deserialize, Serialize};
pub use troubles::{Health, Trouble};
pub use wall::{Show, Start, Wall};
pub use wstack_https::Https;

/// The port of the service unless its configuration says otherwise.
pub const DEFAULT_PORT: u16 = 8940;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub uptime_s: u64,
    /// Off: nothing is drawn, sent or listened to, and all but `https` and `wall` says nothing.
    #[serde(default)]
    pub state: PowerState,
    pub engine: Engine,
    pub output: Output,
    /// `None` when the configuration has no folders for them.
    #[serde(default)]
    pub backgrounds: Option<Backgrounds>,
    pub midi: Midi,
    #[serde(default)]
    pub sound: Sound,
    #[serde(default)]
    pub presenter: Presenter,
    pub songs: Songs,
    #[serde(default)]
    pub event: Event,
    /// `None` when the configuration has no public name.
    #[serde(default)]
    pub https: Option<Https>,
    /// `None` when the configuration has no sources for the wall.
    #[serde(default)]
    pub wall: Option<Wall>,
    /// `None` when the configuration has no address of the lights.
    #[serde(default)]
    pub lights: Option<Lights>,
}

impl Status {
    pub fn is_off(&self) -> bool {
        self.state == PowerState::Off
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineState {
    #[default]
    Starting,
    Drawing,
    /// Not drawing; it is started again after a short pause.
    Failed,
}

/// Who decides what is on the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lead {
    /// Nobody yet: the picture is empty until the first note.
    #[default]
    Waiting,
    /// A song plays by itself until the first note.
    Alone,
    /// The notes of Ableton start the phrases of a song file.
    Notes,
    /// The slide that is on in Presenter is on here.
    Presenter,
}

/// The drawing. Counters and times are since the engine last started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Engine {
    pub state: EngineState,
    /// Why it does not draw.
    pub error: Option<String>,
    /// The graphics card and the interface it is driven through.
    pub adapter: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub lead: Lead,
    /// The song that is on. `None` also while it is being opened and when there is no such song;
    /// then the picture is empty and `notes` say what is wrong.
    pub song: Option<String>,
    /// The tempo of that song.
    pub tempo: Option<Tempo>,
    /// What is on the picture now, by track.
    pub showing: Vec<String>,
    /// What the engine had to do differently than the song and the theme ask.
    pub notes: Vec<String>,
    /// Pictures drawn.
    pub pictures: u64,
    /// Pictures left out because the drawing itself came late.
    pub late: u64,
    /// Pictures left out because the output still held all the earlier ones.
    pub dropped: u64,
    /// The work of the drawing thread on one picture.
    pub draw: Spread,
}

/// What is behind the texts, and its own stream. Counters are since it last started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Backgrounds {
    pub state: EngineState,
    /// Why it does not draw.
    pub error: Option<String>,
    /// The background that was asked for last: the number of its song, and its own there.
    pub song: Option<u16>,
    pub number: Option<u16>,
    /// The files that are on.
    pub loops: Vec<String>,
    /// What is missing of the backgrounds of this song.
    pub notes: Vec<String>,
    pub pictures: u64,
    /// Pictures left out because the drawing itself came late.
    pub late: u64,
    /// Pictures left out because the output still held all the earlier ones.
    pub dropped: u64,
    /// Pictures of the loops that the disk did not give in time.
    pub missed: u64,
    pub output: Output,
}

/// Beats a minute.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    /// As its file says. `None` for a song of Presenter without a file.
    pub file: Option<f64>,
    /// As Ableton tapped it at the start of the song. The motions go by it.
    pub tapped: Option<f64>,
}

impl Tempo {
    /// The tapped tempo is so far from the file that one of them is wrong. Half and double are
    /// the same tempo, counted differently.
    pub fn differs(&self) -> bool {
        let Some((tapped, file)) = self.tapped.zip(self.file) else {
            return false;
        };
        let octaves = (tapped / file).log2();
        let the_same = 0.0..=1.03_f64.log2();
        !the_same.contains(&(octaves - octaves.round()).abs())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputState {
    #[default]
    Starting,
    Sending,
    /// Nothing is sent, for example because the NDI runtime is not installed.
    Unavailable,
}

/// The NDI stream. Counters and times are since the engine last started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Output {
    /// The name of the NDI source.
    pub name: String,
    pub state: OutputState,
    /// Why nothing is sent.
    pub error: Option<String>,
    /// The NDI runtime in use.
    pub runtime: Option<String>,
    /// How many programs receive the stream now.
    pub receivers: u32,
    pub sent: u64,
    /// How many a second went out in the last while. `None` until that while is over.
    #[serde(default)]
    pub rate: Option<f32>,
    /// From the moment a picture is due until it is handed to NDI.
    pub ready: Spread,
    /// The time NDI takes for one picture.
    pub send: Spread,
    /// The longest time between two pictures handed to NDI.
    pub longest_gap_ms: f32,
    /// How many of those times were over 50 ms (zbynekdrlik/wall-songs#2: there must be none).
    pub long_gaps: u64,
    /// The same pictures over Spout; `None` when the configuration does not ask for it.
    #[serde(default)]
    pub spout: Option<Spout>,
}

/// A source of Spout, for a Resolume on the same computer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Spout {
    /// Resolume shows it as `SPOUT_name`.
    pub name: String,
    pub state: OutputState,
    /// Why nothing is sent.
    pub error: Option<String>,
    pub sent: u64,
    /// How many a second went out in the last while. `None` until that while is over.
    pub rate: Option<f32>,
    /// The time one picture takes until the receivers have it.
    pub send: Spread,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MidiState {
    #[default]
    Starting,
    /// Nobody wants the notes: the place in AbleSet, Presenter and the page lead.
    Off,
    Open,
    /// The port is not there or cannot be opened; it is tried again all the time.
    Missing,
    /// Notes from a file are played instead of a port.
    Replay,
    /// All the notes of the file were played.
    Ended,
}

/// Where the notes of Ableton come in.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Midi {
    pub state: MidiState,
    /// The port, by its full name once it is open, or the file.
    pub port: Option<String>,
    /// Why it is not open.
    pub error: Option<String>,
    /// All the notes since the start, also those that are not for the texts.
    pub notes: u64,
    /// The last one that asked for a song or a phrase.
    pub last: Option<LastNote>,
    /// The computer that sends the notes. `None` when the configuration does not name it.
    #[serde(default)]
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkState {
    /// Nobody looked yet.
    #[default]
    Starting,
    Up,
    Down,
    /// Nobody can say it now.
    Unknown,
}

/// Whether another computer is connected to this one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Link {
    /// Its name and the port of the connection.
    pub with: String,
    pub state: LinkState,
    /// Why nobody can say it.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastNote {
    /// Counted from 1.
    pub channel: u8,
    pub note: u8,
    pub asks: Asks,
    pub ago_s: u64,
}

/// What a note asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asks {
    /// The song in this deck of Arena.
    Deck(u16),
    /// This phrase of the main track.
    Main(u16),
    /// This phrase of the second track.
    Second(u16),
    /// This background.
    Background(u16),
}

/// How the listening to the band goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundState {
    #[default]
    Starting,
    /// The configuration has no `[sound]`.
    Unset,
    /// The program that listens does not run.
    Missing,
    /// It runs, but its messages are of another version.
    Foreign,
    /// The network card of the Dante network is not there.
    Waiting,
    /// The Dante network does not let the program in.
    Refused,
    /// The Dante device does not start; it is tried again all the time.
    Failed,
    /// It runs, but nobody sends it anything.
    Unconnected,
    Hearing,
    /// Sound from a file is played instead of the band.
    File,
    /// Notes from a file without a sound: a made-up drum takes its place.
    MadeUp,
}

impl SoundState {
    /// Why the band is not heard, in the words of the operator.
    pub fn fault(self) -> Option<&'static str> {
        Some(match self {
            SoundState::Missing => "program, ktorý počúva kapelu, nebeží",
            SoundState::Foreign => "program, ktorý počúva kapelu, je z inej verzie",
            SoundState::Waiting => "čaká na sieťovú kartu siete Dante",
            SoundState::Refused => "sieť Dante nepúšťa wall-songs dnu",
            SoundState::Failed => "nedá sa spustiť, skúša sa znova",
            SoundState::Unconnected => "v Dante Controlleri mu nikto neposiela zvuk",
            SoundState::Starting
            | SoundState::Unset
            | SoundState::Hearing
            | SoundState::File
            | SoundState::MadeUp => return None,
        })
    }
}

/// The sound that the motions follow.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sound {
    pub state: SoundState,
    /// The name of the Dante device.
    pub source: Option<String>,
    /// Why it is not heard.
    pub error: Option<String>,
    /// How strong it is now, 1 is the strongest of the last while.
    pub level: f32,
    /// None when there are no channels for the real sound of the songs.
    pub recording: Option<Recording>,
    /// The track that the band has for the motions. None when there are no channels for it.
    #[serde(default)]
    pub own: Option<Own>,
}

/// The band's own track for the motions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Own {
    /// Whether anybody sends it.
    pub connected: bool,
    /// The motions follow it now, and else the drums.
    pub drives: bool,
}

impl Sound {
    /// Why nobody can listen to the hall in a page now, in the words of the operator.
    pub fn no_hall(&self) -> Option<&'static str> {
        match (self.state, &self.recording) {
            (SoundState::Hearing | SoundState::Unconnected, Some(hall)) => {
                (!hall.connected).then_some("v Dante Controlleri mu nikto neposiela zvuk sály")
            }
            (SoundState::Hearing | SoundState::Unconnected, None) => {
                Some("zvuk sály nie je v nastavení")
            }
            (state, _) => Some(state.fault().unwrap_or("wall-songs teraz nepočúva kapelu")),
        }
    }
}

/// The real sound of the songs goes into files, for as long as somebody wants it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Recording {
    /// Whether anybody sends it.
    pub connected: bool,
    /// Until when it is wanted, in seconds since 1970.
    pub until: Option<u64>,
    /// The file in `recordings` that is written now.
    pub file: Option<String>,
    /// Why none is written although somebody wants it.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresenterState {
    /// It is not followed: there is no address in the configuration.
    #[default]
    Off,
    Connecting,
    Connected,
    /// It is tried again all the time; what is on stays.
    Lost,
}

/// Where the slides come from.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Presenter {
    pub state: PresenterState,
    /// Why it is not connected.
    pub error: Option<String>,
    /// The name of the presentation that is chosen there.
    pub presentation: Option<String>,
}

/// The song files of the root folder and the texts of Presenter.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Songs {
    /// The numbers of the songs that can be drawn at once.
    pub ready: Vec<u16>,
    /// The texts of Presenter that can be drawn at once, by the names of their songs.
    #[serde(default)]
    pub texts: Vec<String>,
    /// Some are still being prepared.
    pub preparing: bool,
    /// The files that cannot be used, each with the reason.
    pub broken: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventState {
    /// The configuration has no address of AbleSet.
    #[default]
    Off,
    /// AbleSet was not asked yet.
    Asking,
    Known,
    /// AbleSet cannot say it now; the songs are those it said last.
    Lost,
}

/// The nearest event in AbleSet and how ready its songs are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Event {
    pub state: EventState,
    /// Why it is not known now.
    pub error: Option<String>,
    /// Why the slides of Presenter are not known now; those read last still count.
    pub slides_error: Option<String>,
    /// Why the sung words of the band's set cannot be right now; those read last still count.
    #[serde(default)]
    pub words_error: Option<String>,
    /// In the order of the event.
    pub songs: Vec<EventSong>,
    /// Entries among the songs whose name has no number: nobody can say which song they are.
    pub unknown: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventSong {
    pub number: u16,
    pub title: String,
    pub bpm: Option<f64>,
    pub readiness: Readiness,
}

/// What would be on the wall if the band played the song now. The worst first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "state")]
pub enum Readiness {
    /// Its file cannot be used. An older version may still play, until the next start.
    Broken { why: String },
    /// Neither a file with phrases nor slides in Presenter.
    Textless,
    /// There is an animated text, but no deck stands for the song, so no note can start it.
    Deckless,
    /// No file with phrases, and Presenter cannot say whether it has slides.
    Unknown,
    /// No animated text; the slides of Presenter are shown.
    Slides,
    /// There is an animated text, but its words are not those of the slides.
    Differs {
        /// Words only the animated text has.
        added: Vec<String>,
        /// Words only the slides have.
        missing: Vec<String>,
    },
    /// There is an animated text. `compared`: its words are those of the slides; otherwise there
    /// are no slides to compare it with.
    Ready { compared: bool },
}

impl Readiness {
    /// The band could play it now and its text would not be there, or a file waits for a repair.
    pub fn is_alarm(&self) -> bool {
        use Readiness::{Broken, Deckless, Textless};
        matches!(self, Broken { .. } | Textless | Deckless)
    }
}

/// How a time is spread over many pictures, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Spread {
    pub p50: f32,
    pub p99: f32,
    pub max: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_why_nobody_can_listen_to_the_hall() {
        let sound = |state, connected: Option<bool>| Sound {
            state,
            recording: connected.map(|connected| Recording {
                connected,
                ..Recording::default()
            }),
            ..Sound::default()
        };
        // The drums that move the texts have nothing to do with it.
        for state in [SoundState::Hearing, SoundState::Unconnected] {
            assert_eq!(sound(state, Some(true)).no_hall(), None);
            let why = sound(state, Some(false)).no_hall().unwrap();
            assert!(why.contains("nikto neposiela zvuk sály"), "{why}");
            let why = sound(state, None).no_hall().unwrap();
            assert!(why.contains("nie je v nastavení"), "{why}");
        }
        let why = |state| sound(state, Some(true)).no_hall();
        assert_eq!(why(SoundState::Missing), SoundState::Missing.fault());
        let nobody = "wall-songs teraz nepočúva kapelu";
        for state in [SoundState::Starting, SoundState::Unset, SoundState::File] {
            assert_eq!(why(state), Some(nobody));
        }
    }

    fn status(engine: EngineState, output: OutputState) -> Status {
        Status {
            version: "1.2.3".into(),
            uptime_s: 5,
            state: PowerState::On,
            engine: Engine {
                state: engine,
                ..Default::default()
            },
            output: Output {
                state: output,
                ..Default::default()
            },
            midi: Midi {
                state: MidiState::Open,
                ..Default::default()
            },
            sound: Sound::default(),
            backgrounds: None,
            presenter: Presenter::default(),
            songs: Songs::default(),
            event: Event::default(),
            https: None,
            wall: None,
            lights: None,
        }
    }

    fn song(number: u16, readiness: Readiness) -> EventSong {
        EventSong {
            number,
            title: "Koleda".into(),
            bpm: Some(127.0),
            readiness,
        }
    }

    #[test]
    fn a_tempo_more_than_three_percent_off_differs() {
        let differs = |tapped| {
            let file = Some(100.0);
            Tempo { file, tapped }.differs()
        };
        assert!(!differs(None));
        let (file, tapped) = (None, Some(100.0));
        assert!(!Tempo { file, tapped }.differs(), "from nothing");
        for same in [97.2, 100.0, 102.9, 50.0, 51.4, 200.0, 205.9] {
            assert!(!differs(Some(same)), "{same}");
        }
        for other in [96.9, 103.1, 48.0, 51.6, 75.0, 150.0, 194.0, 206.1] {
            assert!(differs(Some(other)), "{other}");
        }
    }

    #[test]
    fn the_wire_format_is_what_the_readers_expect() {
        let mut status = status(EngineState::Drawing, OutputState::Sending);
        status.midi.last = Some(LastNote {
            channel: 12,
            note: 4,
            asks: Asks::Deck(6),
            ago_s: 3,
        });
        let why = "a".to_string();
        status.event = Event {
            state: EventState::Known,
            error: None,
            slides_error: None,
            words_error: None,
            songs: vec![
                song(54, Readiness::Broken { why }),
                song(7, Readiness::Slides),
            ],
            unknown: vec![],
        };
        status.https = Some(Https {
            name: "songs.example.org".into(),
            until: Some(1_800_000_000),
            error: None,
        });
        let json: serde_json::Value = serde_json::to_value(&status).unwrap();
        assert_eq!(json["version"], "1.2.3");
        assert_eq!(json["state"], "on");
        assert_eq!(json["engine"]["state"], "drawing");
        assert_eq!(json["output"]["state"], "sending");
        assert_eq!(json["engine"]["draw"]["p99"], 0.0);
        assert_eq!(json["engine"]["lead"], "waiting");
        assert_eq!(json["midi"]["state"], "open");
        assert_eq!(json["sound"]["state"], "starting");
        assert_eq!(json["midi"]["last"]["asks"]["deck"], 6);
        assert_eq!(json["presenter"]["state"], "off");
        let event = &json["event"];
        assert_eq!(event["state"], "known");
        assert_eq!(event["songs"][0]["readiness"]["state"], "broken");
        assert_eq!(event["songs"][0]["readiness"]["why"], "a");
        assert_eq!(event["songs"][1]["readiness"]["state"], "slides");
        let https = &json["https"];
        assert_eq!(https["name"], "songs.example.org");
        assert_eq!(https["until"], 1_800_000_000);
        assert!(https["error"].is_null());
        assert_eq!(serde_json::from_value::<Status>(json).unwrap(), status);

        // A page or an icon that is newer than the service: it says nothing about these yet.
        let mut older = serde_json::to_value(&status).unwrap();
        for part in ["state", "sound", "presenter", "event", "https"] {
            older.as_object_mut().unwrap().remove(part);
        }
        let older: Status = serde_json::from_value(older).unwrap();
        assert_eq!(older.state, PowerState::On);
        assert_eq!(older.sound, Sound::default());
        assert_eq!(older.event, Event::default());
        assert_eq!(older.https, None);
        assert_eq!(older.songs, status.songs);
    }
}
