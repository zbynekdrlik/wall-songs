//! What is wrong, judged in this one place: for the page, for the icon and for the check of the
//! rig before an event, which reads it from `GET /api/status`.

use crate::{
    EngineState, EventSong, EventState, LinkState, MidiState, OutputState, PresenterState,
    Readiness, Show, Start, Status, Wall,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

/// By its names in the contract of the rig (dcontroller, `docs/rig-service-contract.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Health {
    /// The picture is drawn and sent, and everything can come in that leads it.
    Ok,
    /// The texts come, but something is missing, or it is just starting, or something has to be
    /// done before the band plays.
    Warn,
    /// The wall would stay dark or stand still.
    Bad,
}

/// One thing that is wrong, in the words of the operator (Slovak, like the whole page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub health: Health,
    /// Short enough for a headline.
    pub what: &'static str,
    pub why: Option<String>,
}

impl Trouble {
    fn warn(what: &'static str, why: Option<String>) -> Trouble {
        let health = Health::Warn;
        Trouble { health, what, why }
    }

    pub fn sentence(&self) -> String {
        match &self.why {
            Some(why) => format!("{}: {why}", self.what),
            None => self.what.into(),
        }
    }
}

impl Wall {
    /// The two sources that the wall takes are not there.
    pub fn of_the_sources(&self) -> Option<Trouble> {
        match (&self.error, self.shows) {
            (Some(error), _) => {
                let why = Some(error.clone());
                Some(Trouble::warn("Prepínač steny nefunguje", why))
            }
            (None, None) if !self.direct => {
                let still = || Trouble::warn("Prepínač steny nebeží", None);
                Some(self.of_resolume().unwrap_or_else(still))
            }
            (None, _) => None,
        }
    }

    /// The wall has nothing from Resolume. While wall-songs is on it, Resolume may be off.
    pub fn of_resolume(&self) -> Option<Trouble> {
        let is_missed = self.start != Start::Never && self.shows != Some(Show::WallSongs);
        if self.resolume != Some(false) || !is_missed {
            return None;
        }
        let why = "Stena má len posledný obrázok";
        Some(Trouble::warn("Resolume neposiela obraz", Some(why.into())))
    }
}

/// So much of the set rate has to go out. A few late pictures are no trouble.
const ENOUGH: f32 = 0.95;

impl Status {
    /// Everything that is wrong, the worst first. Nothing is while it is off: that was somebody's
    /// wish.
    pub fn troubles(&self) -> Vec<Trouble> {
        if self.is_off() {
            return Vec::new();
        }
        let all = [
            self.of_the_picture(),
            self.of_the_stream_behind(),
            self.of_the_backgrounds(),
            self.of_spout(),
            self.of_the_port(),
            self.of_the_wall(),
            self.of_the_texts_in_resolume(),
            self.of_the_computer_with_ableton(),
            self.of_presenter(),
            // A text that is missing is worse than one that moves without the band.
            self.of_the_event(),
            self.of_the_setlist(),
            self.of_the_words(),
            self.of_the_sound(),
            self.of_the_recording(),
            self.of_the_lights(),
        ];
        let mut all: Vec<Trouble> = all.into_iter().flatten().collect();
        all.sort_by_key(|trouble| Reverse(trouble.health));
        all
    }

    pub fn health(&self) -> Health {
        let worst = self.troubles().first().map(|trouble| trouble.health);
        worst.unwrap_or(Health::Ok)
    }

    /// The state in one short line.
    pub fn headline(&self) -> &'static str {
        if self.is_off() {
            return "Vypnuté";
        }
        let worst = self.troubles().first().map(|trouble| trouble.what);
        worst.unwrap_or("Obraz sa vysiela")
    }

    /// What is behind the texts does not go out. The texts do, so the wall is not dark.
    pub fn of_the_stream_behind(&self) -> Option<Trouble> {
        let behind = self.backgrounds.as_ref()?;
        let output = &behind.output;
        let (what, why) = match (behind.state, output.state, output.rate) {
            (EngineState::Drawing, OutputState::Unavailable, _) => {
                ("Pozadia sa nevysielajú", output.error.clone())
            }
            (EngineState::Drawing, _, Some(rate)) if rate < ENOUGH * self.engine.fps as f32 => {
                ("Pozadia sa vysielajú pomaly", Some(self.slow(rate)))
            }
            (EngineState::Drawing, ..) => return None,
            // It is just starting for the first time.
            (EngineState::Starting, ..) if behind.error.is_none() => return None,
            _ => ("Pozadia sa nekreslia", behind.error.clone()),
        };
        let health = Health::Warn;
        Some(Trouble { health, what, why })
    }

    /// A Resolume on this computer does not get what goes out over the network.
    fn of_spout(&self) -> Option<Trouble> {
        let behind = self.backgrounds.as_ref().map(|behind| &behind.output);
        let mut outputs = [Some(&self.output), behind].into_iter().flatten();
        outputs.find_map(|output| {
            let spout = output.spout.as_ref()?;
            let is_slow = |rate: Option<f32>| {
                let least = ENOUGH * self.engine.fps as f32;
                rate.filter(|rate| *rate < least)
            };
            let (what, why) = match (spout.state, is_slow(spout.rate)) {
                (OutputState::Unavailable, _) => {
                    let why = spout.error.clone().unwrap_or_default();
                    ("Cez Spout sa nevysiela", why)
                }
                // When the network has as few, that is told already.
                (OutputState::Sending, Some(rate)) if is_slow(output.rate).is_none() => {
                    ("Cez Spout sa vysiela pomaly", self.slow(rate))
                }
                _ => return None,
            };
            Some(Trouble::warn(what, Some(format!("{}: {why}", spout.name))))
        })
    }

    /// The song has a background that would stay dark.
    fn of_the_backgrounds(&self) -> Option<Trouble> {
        let notes = &self.backgrounds.as_ref()?.notes;
        (!notes.is_empty()).then(|| Trouble {
            health: Health::Warn,
            what: "Pozadie skladby chýba",
            why: Some(notes.join(", ")),
        })
    }

    /// Whoever wants wall-songs on the wall does not get it, or could not.
    fn of_the_wall(&self) -> Option<Trouble> {
        let wall = self.wall.as_ref()?;
        let known = wall.of_the_sources().or_else(|| wall.of_resolume());
        if known.is_some() {
            return known;
        }
        let (what, why) = match wall.shows {
            None if wall.start == Start::Never => (
                "Na stene nie je wall-songs",
                "pod názvom steny vysiela iný program na tomto počítači",
            ),
            None => (
                "Stena berie Resolume priamo",
                "prepínač čaká, kým sa jeho výstupy premenujú na Resolume TXT a Resolume BG",
            ),
            Some(_) if wall.waits && wall.wish == Show::Resolume => (
                "Na stene je wall-songs",
                "Resolume sa ukáže, keď začne vysielať",
            ),
            Some(_) if wall.waits => (
                "Na stene je Resolume",
                "wall-songs sa ukáže, keď bude 10 sekúnd vysielať bez prerušenia",
            ),
            Some(_) => return None,
        };
        Some(Trouble::warn(what, Some(why.into())))
    }

    /// Songs whose words Resolume has from Presenter would be without them.
    fn of_the_texts_in_resolume(&self) -> Option<Trouble> {
        let why = self.wall.as_ref()?.textless.clone()?;
        Some(Trouble::warn(
            "Presenter neposiela texty do Resolume",
            Some(why),
        ))
    }

    fn slow(&self, rate: f32) -> String {
        let rate = format!("{rate:.1}").replace('.', ",");
        let fps = self.engine.fps;
        format!("za sekundu odíde {rate} obrázkov namiesto {fps}")
    }

    /// The stream with the texts does not go out as it should.
    pub fn of_the_picture(&self) -> Option<Trouble> {
        let (engine, output) = (&self.engine, &self.output);
        let (health, what, why) = match (engine.state, output.state) {
            (EngineState::Failed, _) => (Health::Bad, "Obraz sa nekreslí", engine.error.clone()),
            // It failed before, and may do it again and again.
            (EngineState::Starting, _) if engine.error.is_some() => {
                (Health::Bad, "Obraz sa nekreslí", engine.error.clone())
            }
            (EngineState::Starting, _) => (Health::Warn, "Spúšťa sa", None),
            (EngineState::Drawing, OutputState::Unavailable) => {
                let what = "Obraz sa kreslí, ale nevysiela";
                (Health::Bad, what, output.error.clone())
            }
            (EngineState::Drawing, state) => match output.rate {
                Some(rate) if state == OutputState::Sending => {
                    if rate >= ENOUGH * engine.fps as f32 {
                        return None;
                    }
                    (
                        Health::Bad,
                        "Obraz sa vysiela pomaly",
                        Some(self.slow(rate)),
                    )
                }
                // Without a rate nobody knows yet whether the pictures really go out.
                _ => (Health::Warn, "Obraz sa kreslí, vysielanie sa spúšťa", None),
            },
        };
        Some(Trouble { health, what, why })
    }

    /// No note can come in.
    fn of_the_port(&self) -> Option<Trouble> {
        (self.midi.state == MidiState::Missing).then(|| Trouble {
            health: Health::Bad,
            what: "Chýba MIDI port",
            why: self.midi.error.clone(),
        })
    }

    /// The port is there also when the computer that plays into it is not.
    fn of_the_computer_with_ableton(&self) -> Option<Trouble> {
        let link = self.midi.link.as_ref()?;
        let (health, what, why) = match link.state {
            LinkState::Starting | LinkState::Up => return None,
            LinkState::Down => {
                let why = format!("noty z {} neprídu", link.with);
                (Health::Bad, "Počítač s Abletonom nie je pripojený", why)
            }
            LinkState::Unknown => {
                let why = link.error.clone().unwrap_or_else(|| link.with.clone());
                let what = "Nevie sa, či je pripojený počítač s Abletonom";
                (Health::Warn, what, why)
            }
        };
        let why = Some(why);
        Some(Trouble { health, what, why })
    }

    /// No slide can come in, although it should.
    fn of_presenter(&self) -> Option<Trouble> {
        (self.presenter.state == PresenterState::Lost).then(|| Trouble {
            health: Health::Warn,
            what: "Presenter neodpovedá",
            why: self.presenter.error.clone(),
        })
    }

    /// The songs should change the lights and cannot. That the people at the lights keep them for
    /// themselves is no trouble.
    fn of_the_lights(&self) -> Option<Trouble> {
        let lights = self.lights.as_ref().filter(|lights| lights.on)?;
        let why = lights.error.clone()?;
        Some(Trouble::warn("Svetlá neodpovedajú", Some(why)))
    }

    /// The nearest event has a song that would have no text, or nobody can say whether it has one.
    fn of_the_event(&self) -> Option<Trouble> {
        let untold = |song: &EventSong| {
            song.readiness == Readiness::Unknown && self.event.slides_error.is_some()
        };
        let mut songs: Vec<String> = Vec::new();
        for song in &self.event.songs {
            let name = format!("{:03} {}", song.number, song.title);
            // A song can be played twice.
            if (song.readiness.is_alarm() || untold(song)) && !songs.contains(&name) {
                songs.push(name);
            }
        }
        (!songs.is_empty()).then(|| Trouble {
            health: Health::Warn,
            what: "Skladba akcie nie je pripravená",
            why: Some(songs.join(", ")),
        })
    }

    /// Nobody knows the nearest event, and with an empty setlist not where in a song it is either:
    /// then only the notes lead the texts.
    fn of_the_setlist(&self) -> Option<Trouble> {
        let link = self.midi.link.as_ref();
        // AbleSet is on that computer, so this is told already.
        let is_away = link.is_some_and(|link| link.state == LinkState::Down);
        if self.event.state != EventState::Lost || is_away {
            return None;
        }
        let why = self.event.error.clone();
        Some(Trouble::warn("AbleSet nedáva skladby akcie", why))
    }

    /// The texts go by the words that were read last, and those can be at other places now.
    fn of_the_words(&self) -> Option<Trouble> {
        let why = self.event.words_error.clone()?;
        Some(Trouble::warn(
            "Slová v Abletone nesedia, treba znova spustiť AbleSet",
            Some(why),
        ))
    }

    /// The motions should follow the band, but they cannot. Silence is no trouble: songs have long
    /// parts without drums.
    fn of_the_sound(&self) -> Option<Trouble> {
        let fault = self.sound.state.fault()?;
        let why = match &self.sound.error {
            Some(error) => format!("{fault}: {error}"),
            None => fault.into(),
        };
        Some(Trouble {
            health: Health::Warn,
            what: "Nepočuť kapelu",
            why: Some(why),
        })
    }

    /// Somebody wants the real sound of the songs and does not get it.
    fn of_the_recording(&self) -> Option<Trouble> {
        let recording = self.sound.recording.as_ref()?;
        recording.until?;
        let why = match &recording.error {
            Some(error) => error.clone(),
            None if !recording.connected => "v Dante Controlleri ho nikto neposiela".into(),
            None => return None,
        };
        Some(Trouble {
            health: Health::Warn,
            what: "Zvuk piesní sa nenahráva",
            why: Some(why),
        })
    }
}

#[cfg(test)]
mod tests;
