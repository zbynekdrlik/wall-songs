//! What wall-songs says about itself: `GET /api/status` and every message of `GET /api/ws`.
//! The service fills it; the page and the tray read it. What the page `/live` shows and what is
//! tapped there is in [`live`].

mod live;

pub use live::{ChosenBy, Line, Live, Place, Source, Tap};
use serde::{Deserialize, Serialize};

/// The port of the service unless its configuration says otherwise.
pub const DEFAULT_PORT: u16 = 8940;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub uptime_s: u64,
    pub engine: Engine,
    pub output: Output,
    pub midi: Midi,
    #[serde(default)]
    pub sound: Sound,
    #[serde(default)]
    pub presenter: Presenter,
    pub songs: Songs,
    #[serde(default)]
    pub event: Event,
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
    /// From the moment a picture is due until it is handed to NDI.
    pub ready: Spread,
    /// The time NDI takes for one picture.
    pub send: Spread,
    /// The longest time between two pictures handed to NDI.
    pub longest_gap_ms: f32,
    /// How many of those times were over 50 ms (zbynekdrlik/wall-songs#2: there must be none).
    pub long_gaps: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MidiState {
    #[default]
    Starting,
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
    /// For how long phrases have been coming since there was a sound the last time.
    pub unheard_s: u64,
}

impl Sound {
    /// So long phrases may come without a sound; a song can begin softly.
    const PATIENCE_S: u64 = 10;

    /// The motions should follow the band, but they cannot.
    fn lost(&self) -> bool {
        match self.state {
            SoundState::Starting | SoundState::Unset | SoundState::File | SoundState::MadeUp => {
                false
            }
            SoundState::Hearing => self.unheard_s >= Sound::PATIENCE_S,
            SoundState::Missing
            | SoundState::Foreign
            | SoundState::Waiting
            | SoundState::Refused
            | SoundState::Failed
            | SoundState::Unconnected => true,
        }
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    /// The picture is drawn and sent.
    Good,
    /// It is drawn, but it does not get out, or it is just starting, or something has to be done
    /// before the band plays.
    Attention,
    /// Nothing is drawn.
    Bad,
}

impl Status {
    pub fn health(&self) -> Health {
        match (self.engine.state, self.output.state) {
            (EngineState::Failed, _) => Health::Bad,
            (EngineState::Drawing, OutputState::Sending)
                if !self.deaf() && !self.blind() && !self.unprepared() && !self.sound.lost() =>
            {
                Health::Good
            }
            _ => Health::Attention,
        }
    }

    /// No note can come in.
    fn deaf(&self) -> bool {
        self.midi.state == MidiState::Missing
    }

    /// No slide can come in, although it should.
    fn blind(&self) -> bool {
        self.presenter.state == PresenterState::Lost
    }

    /// The nearest event has a song that would have no text, or nobody can say whether it has one.
    fn unprepared(&self) -> bool {
        let untold = |song: &EventSong| {
            song.readiness == Readiness::Unknown && self.event.slides_error.is_some()
        };
        let mut songs = self.event.songs.iter();
        songs.any(|song| song.readiness.is_alarm() || untold(song))
    }

    /// The state in one short line for the operator (Slovak, like the whole page).
    pub fn headline(&self) -> &'static str {
        match (self.engine.state, self.output.state) {
            (EngineState::Failed, _) => "Nekreslí sa",
            (EngineState::Starting, _) => "Spúšťa sa",
            (EngineState::Drawing, OutputState::Sending) if self.deaf() => {
                "Obraz sa vysiela, ale chýba MIDI port"
            }
            (EngineState::Drawing, OutputState::Sending) if self.blind() => {
                "Obraz sa vysiela, ale Presenter neodpovedá"
            }
            (EngineState::Drawing, OutputState::Sending) if self.unprepared() => {
                "Obraz sa vysiela, ale skladba akcie nie je pripravená"
            }
            // A text that is missing is worse than one that moves without the band.
            (EngineState::Drawing, OutputState::Sending) if self.sound.lost() => {
                "Obraz sa vysiela, ale nepočuť kapelu"
            }
            (EngineState::Drawing, OutputState::Sending) => "Obraz sa vysiela",
            (EngineState::Drawing, OutputState::Starting) => "Kreslí, vysielanie sa spúšťa",
            (EngineState::Drawing, OutputState::Unavailable) => "Kreslí, ale nevysiela",
        }
    }

    /// The reasons behind a state that is not good.
    pub fn errors(&self) -> impl Iterator<Item = &str> {
        let errors = [
            &self.engine.error,
            &self.output.error,
            &self.midi.error,
            &self.sound.error,
            &self.presenter.error,
        ];
        errors.into_iter().filter_map(|error| error.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(engine: EngineState, output: OutputState) -> Status {
        Status {
            version: "1.2.3".into(),
            uptime_s: 5,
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
            presenter: Presenter::default(),
            songs: Songs::default(),
            event: Event::default(),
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
    fn it_is_good_only_when_the_picture_gets_out() {
        use {EngineState as E, OutputState as O};
        let cases = [
            (E::Drawing, O::Sending, Health::Good, "Obraz sa vysiela"),
            (
                E::Drawing,
                O::Unavailable,
                Health::Attention,
                "Kreslí, ale nevysiela",
            ),
            (
                E::Drawing,
                O::Starting,
                Health::Attention,
                "Kreslí, vysielanie sa spúšťa",
            ),
            (E::Starting, O::Starting, Health::Attention, "Spúšťa sa"),
            (E::Failed, O::Sending, Health::Bad, "Nekreslí sa"),
        ];
        for (engine, output, health, headline) in cases {
            let status = status(engine, output);
            assert_eq!(status.health(), health, "{engine:?} {output:?}");
            assert_eq!(status.headline(), headline);
        }
    }

    #[test]
    fn without_the_midi_port_it_is_not_good() {
        let mut deaf = status(EngineState::Drawing, OutputState::Sending);
        deaf.midi.state = MidiState::Missing;
        assert_eq!(deaf.health(), Health::Attention);
        assert_eq!(deaf.headline(), "Obraz sa vysiela, ale chýba MIDI port");
        // A picture that does not get out is the worse trouble.
        deaf.output.state = OutputState::Unavailable;
        assert_eq!(deaf.headline(), "Kreslí, ale nevysiela");
        for state in [MidiState::Starting, MidiState::Replay, MidiState::Ended] {
            let mut status = status(EngineState::Drawing, OutputState::Sending);
            status.midi.state = state;
            assert_eq!(status.health(), Health::Good, "{state:?}");
        }
    }

    #[test]
    fn without_the_band_it_is_not_good() {
        use SoundState as S;
        for (state, unheard_s, lost) in [
            (S::Starting, 99, false),
            (S::Unset, 99, false),
            (S::File, 99, false),
            (S::MadeUp, 99, false),
            (S::Hearing, 9, false),
            (S::Hearing, 10, true),
            (S::Missing, 0, true),
            (S::Foreign, 0, true),
            (S::Waiting, 0, true),
            (S::Refused, 0, true),
            (S::Failed, 0, true),
            (S::Unconnected, 0, true),
        ] {
            let mut status = status(EngineState::Drawing, OutputState::Sending);
            (status.sound.state, status.sound.unheard_s) = (state, unheard_s);
            let (health, headline) = if lost {
                (Health::Attention, "Obraz sa vysiela, ale nepočuť kapelu")
            } else {
                (Health::Good, "Obraz sa vysiela")
            };
            assert_eq!(status.health(), health, "{state:?} {unheard_s}");
            assert_eq!(status.headline(), headline);
            // Texts that do not come are the worse trouble.
            status.event.songs = vec![song(1, Readiness::Textless)];
            let unprepared = "Obraz sa vysiela, ale skladba akcie nie je pripravená";
            assert_eq!(status.headline(), unprepared);
            status.presenter.state = PresenterState::Lost;
            let blind = "Obraz sa vysiela, ale Presenter neodpovedá";
            assert_eq!(status.headline(), blind);
            status.midi.state = MidiState::Missing;
            assert_eq!(status.headline(), "Obraz sa vysiela, ale chýba MIDI port");
        }
    }

    #[test]
    fn a_lost_presenter_needs_attention_and_one_that_is_off_does_not() {
        for (state, health) in [
            (PresenterState::Off, Health::Good),
            (PresenterState::Connecting, Health::Good),
            (PresenterState::Connected, Health::Good),
            (PresenterState::Lost, Health::Attention),
        ] {
            let mut status = status(EngineState::Drawing, OutputState::Sending);
            status.presenter.state = state;
            assert_eq!(status.health(), health, "{state:?}");
            let told = status.headline() == "Obraz sa vysiela, ale Presenter neodpovedá";
            assert_eq!(told, state == PresenterState::Lost);
            // Without notes nothing goes on at all.
            status.midi.state = MidiState::Missing;
            assert_eq!(status.headline(), "Obraz sa vysiela, ale chýba MIDI port");
        }
    }

    #[test]
    fn a_song_of_the_event_without_a_text_is_not_good() {
        let mut status = status(EngineState::Drawing, OutputState::Sending);
        let ready = song(1, Readiness::Ready { compared: true });
        let why = "x".to_string();
        let differs = Readiness::Differs {
            added: vec![],
            missing: vec!["x".into()],
        };
        for (readiness, health) in [
            (Readiness::Broken { why }, Health::Attention),
            (Readiness::Textless, Health::Attention),
            (Readiness::Deckless, Health::Attention),
            (Readiness::Unknown, Health::Good),
            (Readiness::Slides, Health::Good),
            (differs, Health::Good),
            (Readiness::Ready { compared: false }, Health::Good),
        ] {
            status.event.songs = vec![ready.clone(), song(2, readiness.clone()), ready.clone()];
            assert_eq!(status.health(), health, "{readiness:?}");
            let told = status.headline() == "Obraz sa vysiela, ale skladba akcie nie je pripravená";
            assert_eq!(told, health == Health::Attention, "{readiness:?}");
        }
        // As long as nobody can say whether a song has slides, it may have no text.
        status.event.slides_error = Some("no answer".into());
        for (readiness, health) in [
            (Readiness::Unknown, Health::Attention),
            (Readiness::Slides, Health::Good),
        ] {
            status.event.songs = vec![ready.clone(), song(2, readiness)];
            assert_eq!(status.health(), health);
        }
        // No note at all is the worse trouble.
        status.event.songs = vec![song(1, Readiness::Textless)];
        status.midi.state = MidiState::Missing;
        assert_eq!(status.headline(), "Obraz sa vysiela, ale chýba MIDI port");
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
    fn all_errors_are_told() {
        let mut all = status(EngineState::Failed, OutputState::Unavailable);
        assert_eq!(all.errors().count(), 0);
        all.engine.error = Some("no card".into());
        all.output.error = Some("no NDI".into());
        all.midi.error = Some("no port".into());
        all.sound.error = Some("no sound".into());
        all.presenter.error = Some("no answer".into());
        let told: Vec<_> = all.errors().collect();
        let all = ["no card", "no NDI", "no port", "no sound", "no answer"];
        assert_eq!(told, all);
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
            songs: vec![
                song(54, Readiness::Broken { why }),
                song(7, Readiness::Slides),
            ],
            unknown: vec![],
        };
        let json: serde_json::Value = serde_json::to_value(&status).unwrap();
        assert_eq!(json["version"], "1.2.3");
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
        assert_eq!(serde_json::from_value::<Status>(json).unwrap(), status);

        // A page or an icon that is newer than the service: it says nothing about these yet.
        let mut older = serde_json::to_value(&status).unwrap();
        for part in ["sound", "presenter", "event"] {
            older.as_object_mut().unwrap().remove(part);
        }
        let older: Status = serde_json::from_value(older).unwrap();
        assert_eq!(older.sound, Sound::default());
        assert_eq!(older.event, Event::default());
        assert_eq!(older.songs, status.songs);
    }
}
