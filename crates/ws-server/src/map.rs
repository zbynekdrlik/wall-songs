//! The ways of our pictures in the network, as the contract of the rig has them in `links`:
//! dcontroller draws its Map from what every service says there.

use crate::config::Config;
use ndi_stream::name::in_the_network;
use serde::Serialize;
use ws_api::{Health, Output, PowerState, Show, Start, Status, Trouble};
use ws_wire::wall::Names;

/// What the sources are called, also while nothing is sent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sources {
    texts: String,
    background: String,
    /// Those of the wall and of Resolume, when there is a switch.
    wall: Option<Names>,
}

impl From<&Config> for Sources {
    fn from(config: &Config) -> Sources {
        Sources {
            texts: config.ndi.name.clone(),
            background: config.backgrounds.name.clone(),
            wall: config.names(),
        }
    }
}

/// As wall-songs sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    /// It comes to it.
    Up,
    /// It leaves it.
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    id: &'static str,
    /// Its full name in the network: whoever takes it names it the same.
    to: String,
    kind: &'static str,
    direction: Direction,
    health: Health,
    problems: Vec<String>,
    detail: String,
    /// Off when nobody uses it. One that is used and broken stays on.
    state: PowerState,
}

impl Link {
    fn new(id: &'static str, name: &str, direction: Direction, trouble: Option<Trouble>) -> Link {
        Link {
            id,
            to: in_the_network(name),
            kind: "ndi",
            direction,
            health: trouble.as_ref().map_or(Health::Ok, |t| t.health),
            problems: trouble.iter().map(Trouble::sentence).collect(),
            detail: String::new(),
            state: PowerState::On,
        }
    }

    /// NDI tells only how many take a picture, not who.
    fn taken(mut self, by: u32, from: &str) -> Link {
        self.detail = format!("{from}prijímače: {by}");
        // One that is broken has no receivers either.
        if by == 0 && self.problems.is_empty() {
            self.state = PowerState::Off;
        }
        self
    }
}

impl Sources {
    pub fn links(&self, status: &Status) -> Vec<Link> {
        let ours = |id, name: &str, output: &Output, trouble| {
            // Off is somebody's wish.
            let trouble = if status.is_off() { None } else { trouble };
            Link::new(id, name, Direction::Down, trouble).taken(output.receivers, "")
        };
        let texts = ours(
            "texts",
            &self.texts,
            &status.output,
            status.of_the_picture(),
        );
        let background = status.backgrounds.as_ref().map(|behind| {
            let trouble = status.of_the_stream_behind();
            ours("background", &self.background, &behind.output, trouble)
        });
        [texts]
            .into_iter()
            .chain(background)
            .chain(self.of_the_wall(status))
            .collect()
    }

    fn of_the_wall(&self, status: &Status) -> Vec<Link> {
        let (Some(names), Some(wall)) = (&self.wall, &status.wall) else {
            return Vec::new();
        };
        // Resolume sends to the wall itself: nothing of it goes through here.
        if wall.direct {
            return Vec::new();
        }
        let from = match wall.shows {
            Some(Show::WallSongs) => "na stene je wall-songs, ",
            Some(Show::Resolume) => "na stene je Resolume, ",
            None => "",
        };
        // Off is somebody's wish as long as the wall does not need it.
        let (waits, state) = match wall.shows {
            Some(Show::WallSongs) if wall.resolume == Some(false) => ("vypnutý", PowerState::Off),
            Some(Show::WallSongs) => ("čaká ako záloha", PowerState::On),
            _ => ("ide na stenu", PowerState::On),
        };
        let down = |which: usize, id| {
            Link::new(
                id,
                &names.wall[which],
                Direction::Down,
                wall.of_the_sources(),
            )
            .taken(wall.receivers[which], from)
        };
        let up = |which: usize, id| Link {
            detail: waits.into(),
            state,
            ..Link::new(
                id,
                &names.resolume[which],
                Direction::Up,
                wall.of_resolume(),
            )
        };
        let mut links = vec![down(0, "wall-texts"), down(1, "wall-background")];
        if wall.start != Start::Never {
            links.extend([up(0, "resolume-texts"), up(1, "resolume-background")]);
        }
        links
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use ws_api::{Backgrounds, Engine, EngineState, OutputState, Wall};

    fn sources() -> Sources {
        let config = "[ndi]\nname = \"TXT\"\n[backgrounds]\nfolders = [\"loops\"]\n[wall]";
        Sources::from(&toml::from_str::<Config>(config).unwrap())
    }

    fn sent(receivers: u32) -> Output {
        Output {
            state: OutputState::Sending,
            rate: Some(60.0),
            receivers,
            ..Output::default()
        }
    }

    /// Everything goes well and wall-songs is on the wall.
    fn fine() -> Status {
        Status {
            engine: Engine {
                state: EngineState::Drawing,
                ..Engine::default()
            },
            output: sent(4),
            backgrounds: Some(Backgrounds {
                state: EngineState::Drawing,
                output: sent(3),
                ..Backgrounds::default()
            }),
            wall: Some(Wall {
                wish: Show::WallSongs,
                shows: Some(Show::WallSongs),
                resolume: Some(true),
                ours: Some(true),
                receivers: [2, 1],
                ..Wall::default()
            }),
            ..Status::default()
        }
    }

    fn with(change: impl FnOnce(&mut Status)) -> Vec<Link> {
        let mut status = fine();
        change(&mut status);
        sources().links(&status)
    }

    fn with_wall(change: impl FnOnce(&mut Wall)) -> Vec<Link> {
        with(|status| change(status.wall.as_mut().unwrap()))
    }

    fn one<'a>(links: &'a [Link], id: &str) -> &'a Link {
        links.iter().find(|link| link.id == id).unwrap()
    }

    fn state(links: &[Link], id: &str) -> (PowerState, Health) {
        let link = one(links, id);
        (link.state, link.health)
    }

    #[test]
    fn the_map_gets_every_stream_that_leaves_and_every_one_that_comes() {
        let links = with(|_| ());
        let all = links.iter().map(|link| {
            let (_, name) = link.to.split_once(" (").unwrap();
            (link.id, name, link.direction, link.detail.as_str())
        });
        use Direction::{Down, Up};
        let wanted = [
            ("texts", "TXT)", Down, "prijímače: 4"),
            ("background", "BG)", Down, "prijímače: 3"),
            (
                "wall-texts",
                "Arena - TXT)",
                Down,
                "na stene je wall-songs, prijímače: 2",
            ),
            (
                "wall-background",
                "Arena - BG)",
                Down,
                "na stene je wall-songs, prijímače: 1",
            ),
            (
                "resolume-texts",
                "Arena - Resolume TXT)",
                Up,
                "čaká ako záloha",
            ),
            (
                "resolume-background",
                "Arena - Resolume BG)",
                Up,
                "čaká ako záloha",
            ),
        ];
        assert_eq!(all.collect::<Vec<_>>(), wanted);
        assert!(links.iter().all(|link| link.problems.is_empty()));
    }

    #[test]
    fn a_link_has_the_form_of_the_contract() {
        let links = with(|_| ());
        let said: Value = serde_json::to_value(one(&links, "texts")).unwrap();
        let wanted = json!({
            "id": "texts",
            "to": in_the_network("TXT"),
            "kind": "ndi",
            "direction": "down",
            "health": "ok",
            "problems": [],
            "detail": "prijímače: 4",
            "state": "on",
        });
        assert_eq!(said, wanted);
        let up = serde_json::to_value(one(&links, "resolume-texts")).unwrap();
        assert_eq!(up["direction"], "up");
    }

    #[test]
    fn a_picture_that_nobody_takes_is_off() {
        let links = with(|status| {
            status.output.receivers = 0;
            status.wall.as_mut().unwrap().receivers = [0, 1];
        });
        assert_eq!(state(&links, "texts"), (PowerState::Off, Health::Ok));
        assert_eq!(state(&links, "background"), (PowerState::On, Health::Ok));
        assert_eq!(state(&links, "wall-texts"), (PowerState::Off, Health::Ok));
        assert_eq!(
            state(&links, "wall-background"),
            (PowerState::On, Health::Ok)
        );
    }

    /// Otherwise a broken output would look like one that nobody wants.
    #[test]
    fn a_picture_that_is_broken_is_on_although_nobody_can_take_it() {
        let broken = |output: &mut Output| {
            *output = Output {
                state: OutputState::Unavailable,
                error: Some("no NDI".into()),
                ..Output::default()
            }
        };
        let links = with(|status| broken(&mut status.output));
        assert_eq!(state(&links, "texts"), (PowerState::On, Health::Bad));
        let texts = one(&links, "texts");
        assert_eq!(texts.problems, ["Obraz sa kreslí, ale nevysiela: no NDI"]);
        assert_eq!(state(&links, "background"), (PowerState::On, Health::Ok));

        let links = with(|status| broken(&mut status.backgrounds.as_mut().unwrap().output));
        assert_eq!(state(&links, "texts"), (PowerState::On, Health::Ok));
        assert_eq!(state(&links, "background"), (PowerState::On, Health::Warn));

        let links = with_wall(|wall| {
            wall.shows = None;
            wall.receivers = [0, 0];
            wall.error = Some("no NDI".into());
        });
        for id in ["wall-texts", "wall-background"] {
            assert_eq!(state(&links, id), (PowerState::On, Health::Warn));
            assert_eq!(
                one(&links, id).problems,
                ["Prepínač steny nefunguje: no NDI"]
            );
            assert_eq!(one(&links, id).detail, "prijímače: 0");
        }
    }

    #[test]
    fn a_silent_resolume_is_said_where_it_comes_in() {
        let links = with_wall(|wall| {
            wall.resolume = Some(false);
            wall.shows = Some(Show::Resolume);
        });
        for id in ["resolume-texts", "resolume-background"] {
            assert_eq!(state(&links, id), (PowerState::On, Health::Warn));
        }
        // Nobody needs it while the wall has wall-songs.
        let links = with_wall(|wall| wall.resolume = Some(false));
        for id in ["resolume-texts", "resolume-background"] {
            assert_eq!(state(&links, id), (PowerState::Off, Health::Ok));
            assert_eq!(one(&links, id).detail, "vypnutý");
        }
        assert_eq!(state(&links, "wall-texts"), (PowerState::On, Health::Ok));

        let links = with_wall(|wall| wall.shows = Some(Show::Resolume));
        assert_eq!(one(&links, "resolume-texts").detail, "ide na stenu");
        let wall = &one(&links, "wall-texts").detail;
        assert_eq!(wall, "na stene je Resolume, prijímače: 2");
    }

    #[test]
    fn without_sources_of_ours_the_wall_is_not_our_link() {
        let ids = |links: Vec<Link>| links.iter().map(|link| link.id).collect::<Vec<_>>();
        let direct = with_wall(|wall| {
            wall.direct = true;
            wall.shows = None;
        });
        assert_eq!(ids(direct), ["texts", "background"]);
        let alone = Sources::from(&Config::default());
        let status = Status {
            backgrounds: None,
            wall: None,
            ..fine()
        };
        assert_eq!(ids(alone.links(&status)), ["texts"]);
    }

    /// The switch goes on without wall-songs.
    #[test]
    fn while_it_is_off_only_its_own_pictures_are_off() {
        let links = with(|status| {
            status.state = PowerState::Off;
            status.engine = Engine::default();
            status.output = Output::default();
            status.backgrounds.as_mut().unwrap().output = Output::default();
            status.wall.as_mut().unwrap().shows = Some(Show::Resolume);
        });
        for id in ["texts", "background"] {
            assert_eq!(state(&links, id), (PowerState::Off, Health::Ok));
        }
        for id in ["wall-texts", "resolume-texts"] {
            assert_eq!(state(&links, id), (PowerState::On, Health::Ok));
        }
    }
}
