//! The style of the event on its page: what is changed there and not saved yet, and which songs it
//! reaches.

use ws_api::prepare::{
    EventStyle, Look, POSTERS, Poster, Posters, Property, Style, StyleDraft, Styled, Wall,
};

/// The part of our picture that the LED wall shows; nothing when no text has room on it.
fn part(wall: Wall) -> Option<ws_model::Area> {
    let wall = ws_model::Wall {
        width: wall.width,
        height: wall.height,
    };
    wall.is_possible().then(|| wall.shown())
}

/// How far the wall is from the edges of a picture, for the style sheet. Nothing when it shows
/// all of it.
pub fn frame(wall: Wall) -> Option<String> {
    let part = part(wall)?;
    let from_top = part.top / 10.80;
    let from_side = part.left / 19.20;
    (from_top > 0.0 || from_side > 0.0).then(|| format!("{from_top:.3}% {from_side:.3}%"))
}

/// What a size of the wall means for the texts.
pub fn measured(wall: Wall) -> String {
    match part(wall) {
        Some(part) => format!(
            "V obraze skladby je to {:.0} × {:.0} bodov v strede. Každý text sa tam celý zmestí.",
            part.right - part.left,
            part.bottom - part.top
        ),
        None => "Na takej stene by nebolo miesto na text.".into(),
    }
}

/// The style that is worked on.
#[derive(Debug, Clone, PartialEq)]
pub struct Styling {
    /// As the service told it.
    told: EventStyle,
    /// As it is on the page.
    now: Style,
    /// What the service told is the version before the one that counts.
    before: bool,
}

/// A picture on the page and the song it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub number: u16,
    pub title: String,
    /// The phrase has a look of its own.
    pub own: bool,
}

impl Styling {
    pub fn new(told: EventStyle) -> Styling {
        let now = told.style.clone();
        Styling {
            told,
            now,
            before: false,
        }
    }

    /// The version before the one that counts. It counts itself when it is saved.
    pub fn before(told: EventStyle) -> Styling {
        Styling {
            before: true,
            ..Styling::new(told)
        }
    }

    pub fn is_before(&self) -> bool {
        self.before
    }

    pub fn told(&self) -> &EventStyle {
        &self.told
    }

    pub fn look(&self) -> &Look {
        &self.now.look
    }

    pub fn dress(&mut self, look: Look) {
        self.now.look = look;
    }

    pub fn wall(&self) -> Wall {
        self.now.wall
    }

    /// Another size of the LED wall. One without room for a text is not taken.
    pub fn measure(&mut self, wall: Wall) {
        if part(wall).is_some() {
            self.now.wall = wall;
        }
    }

    pub fn is_everywhere(&self, property: Property) -> bool {
        self.now.everywhere.contains(&property)
    }

    /// Whether a property is the same in every phrase, or each song may have its own.
    pub fn hold(&mut self, property: Property, everywhere: bool) {
        match everywhere {
            true => self.now.everywhere.insert(property),
            false => self.now.everywhere.remove(&property),
        };
    }

    pub fn unsaved(&self) -> bool {
        self.before || self.now != self.told.style
    }

    pub fn draft(&self) -> StyleDraft {
        StyleDraft {
            version: self.told.version.clone(),
            before: self.before,
            style: self.now.clone(),
        }
    }

    /// What to ask for the pictures; nothing when there is no song.
    pub fn question(&self) -> Option<Posters> {
        let songs = self.told.songs.iter();
        let phrases = songs.flat_map(|song| {
            song.shown.iter().map(|(track, phrase)| Poster {
                song: song.number,
                track: *track,
                phrase: *phrase,
            })
        });
        let phrases: Vec<Poster> = phrases.take(POSTERS).collect();
        (!phrases.is_empty()).then(|| Posters {
            style: self.now.clone(),
            phrases,
        })
    }

    /// The pictures in the order of the question.
    pub fn shown(&self) -> Vec<Shown> {
        let songs = self.told.songs.iter();
        let shown = songs.flat_map(|song| {
            (0..song.shown.len()).map(|place| Shown {
                number: song.number,
                title: song.title.clone(),
                own: place > 0,
            })
        });
        shown.take(POSTERS).collect()
    }

    /// There are more of them than are drawn at a time.
    pub fn is_cut(&self) -> bool {
        let all = self.told.songs.iter().map(|song| song.shown.len());
        all.sum::<usize>() > POSTERS
    }

    /// Which songs a change of a property reaches.
    pub fn reach(&self, property: Property) -> String {
        let songs = &self.told.songs;
        let own = |song: &&Styled| song.own.contains(&property);
        let own: Vec<String> = songs
            .iter()
            .filter(own)
            .map(|song| format!("{:03}", song.number))
            .collect();
        match () {
            () if self.is_everywhere(property) => "Platí v každej fráze každej skladby.".into(),
            () if own.is_empty() => "Platí vo všetkých skladbách, žiadna nemá vlastné.".into(),
            () if own.len() == songs.len() => {
                "Každá skladba tu má niečo vlastné, zmena sa v nej nemusí ukázať.".into()
            }
            () => {
                let have = if own.len() == 1 { "má" } else { "majú" };
                format!("Niečo vlastné tu {have} {}.", own.join(", "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_api::prepare::Track;

    fn told() -> EventStyle {
        let song = |number, own: &[Property], shown: &[(Track, u16)]| Styled {
            number,
            title: "Koleda".into(),
            own: own.iter().copied().collect(),
            shown: shown.to_vec(),
        };
        EventStyle {
            version: "a1".into(),
            songs: vec![
                song(
                    20,
                    &[Property::Font],
                    &[(Track::Main, 3), (Track::Second, 1)],
                ),
                song(143, &[Property::Font, Property::Glow], &[(Track::Main, 1)]),
            ],
            ..EventStyle::default()
        }
    }

    #[test]
    fn what_is_changed_is_not_saved_until_it_is_as_before() {
        let mut styling = Styling::new(told());
        assert!(!styling.unsaved());
        assert_eq!(styling.told(), &told());
        styling.dress(Look {
            size: 0.8,
            ..Look::default()
        });
        assert_eq!((styling.unsaved(), styling.look().size), (true, 0.8));
        let expected = StyleDraft {
            version: "a1".into(),
            before: false,
            style: Style {
                look: Look {
                    size: 0.8,
                    ..Look::default()
                },
                ..Style::default()
            },
        };
        assert_eq!(styling.draft(), expected);
        styling.dress(Look::default());
        assert!(!styling.unsaved());
        styling.hold(Property::Font, true);
        assert!(styling.unsaved() && styling.is_everywhere(Property::Font));
        styling.hold(Property::Font, false);
        assert!(!styling.unsaved() && !styling.is_everywhere(Property::Font));
        assert!(!styling.is_before() && !styling.draft().before);
        // The version before counts only when it is saved.
        let before = Styling::before(told());
        assert!(before.unsaved() && before.is_before() && before.draft().before);
    }

    #[test]
    fn the_size_of_the_wall_says_what_is_seen_of_a_picture() {
        let wall = |width, height| Wall { width, height };
        assert_eq!(frame(wall(2560, 380)).as_deref(), Some("36.806% 0.000%"));
        assert_eq!(frame(wall(500, 1000)).as_deref(), Some("0.000% 35.938%"));
        assert_eq!(frame(wall(1920, 1080)), None);
        assert_eq!(frame(wall(0, 0)), None);
        let expected = "V obraze skladby je to 1920 × 285 bodov v strede. \
                        Každý text sa tam celý zmestí.";
        assert_eq!(measured(wall(2560, 380)), expected);
        assert!(measured(wall(2560, 0)).contains("nebolo miesto"));

        let mut styling = Styling::new(told());
        styling.measure(wall(2560, 380));
        assert_eq!((styling.wall(), styling.unsaved()), (wall(2560, 380), true));
        assert_eq!(styling.draft().style.wall, wall(2560, 380));
        assert_eq!(styling.question().unwrap().style.wall, wall(2560, 380));
        // What is typed on the way to a number.
        styling.measure(wall(2560, 3));
        assert_eq!(styling.wall(), wall(2560, 380));
    }

    #[test]
    fn every_picture_knows_its_song() {
        let styling = Styling::new(told());
        let asked = styling.question().unwrap().phrases;
        let asked: Vec<_> = asked.iter().map(|p| (p.song, p.track, p.phrase)).collect();
        let expected = [
            (20, Track::Main, 3),
            (20, Track::Second, 1),
            (143, Track::Main, 1),
        ];
        assert_eq!(asked, expected);
        let shown = styling.shown();
        let shown: Vec<_> = shown.iter().map(|s| (s.number, s.own)).collect();
        assert_eq!(shown, [(20, false), (20, true), (143, false)]);
        assert_eq!(Styling::new(EventStyle::default()).question(), None);
    }

    #[test]
    fn of_very_many_songs_the_first_ones_are_drawn() {
        let songs = |count| {
            let mut told = told();
            // Two pictures of the first one, and one of each of the others.
            told.songs.resize(count, told.songs[1].clone());
            Styling::new(told)
        };
        assert!(!songs(POSTERS - 1).is_cut());
        let many = songs(POSTERS);
        assert!(many.is_cut());
        assert_eq!(many.question().unwrap().phrases.len(), POSTERS);
        assert_eq!(many.shown().len(), POSTERS);
    }

    #[test]
    fn a_person_reads_which_songs_a_change_reaches() {
        let mut styling = Styling::new(told());
        let text = |styling: &Styling, property| styling.reach(property);
        assert_eq!(
            text(&styling, Property::Size),
            "Platí vo všetkých skladbách, žiadna nemá vlastné."
        );
        assert_eq!(text(&styling, Property::Glow), "Niečo vlastné tu má 143.");
        assert!(text(&styling, Property::Font).starts_with("Každá skladba"));
        let mut more = told();
        more.songs.push(Styled::default());
        let more = Styling::new(more);
        assert_eq!(
            text(&more, Property::Font),
            "Niečo vlastné tu majú 020, 143."
        );
        styling.hold(Property::Font, true);
        assert_eq!(
            text(&styling, Property::Font),
            "Platí v každej fráze každej skladby."
        );
    }
}
