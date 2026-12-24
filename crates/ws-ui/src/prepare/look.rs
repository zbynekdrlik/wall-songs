//! The style of the event on its page: what is changed there and not saved yet, and which songs it
//! reaches.

use std::collections::BTreeSet;
use ws_api::prepare::{
    EventStyle, Look, POSTERS, Poster, Posters, Property, Style, StyleDraft, Styled,
};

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

const ALL: [Property; 8] = [
    Property::Font,
    Property::Size,
    Property::Capitals,
    Property::Colour,
    Property::Glow,
    Property::Accent,
    Property::Outline,
    Property::Shadow,
];

/// Gives a look one property of another one.
pub fn take(look: &mut Look, from: &Look, property: Property) {
    let from = from.clone();
    match property {
        Property::Font => (look.font, look.weight) = (from.font, from.weight),
        Property::Size => look.size = from.size,
        Property::Capitals => look.capitals = from.capitals,
        Property::Colour => look.colour = from.colour,
        Property::Glow => look.glow = from.glow,
        Property::Accent => look.accent = from.accent,
        Property::Outline => look.outline = from.outline,
        Property::Shadow => (look.shadow, look.shadow_colour) = (from.shadow, from.shadow_colour),
    }
}

/// What is different in two looks.
pub fn differ(one: &Look, other: &Look) -> BTreeSet<Property> {
    let differs = |property: &Property| {
        let mut taken = one.clone();
        take(&mut taken, other, *property);
        taken != *one
    };
    ALL.into_iter().filter(differs).collect()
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
    fn a_property_goes_from_one_look_to_another_whole() {
        let one = Look::default();
        let text = |text: &str| text.to_string();
        let other = Look {
            font: text("Anton"),
            weight: 400.0,
            size: 0.5,
            capitals: true,
            colour: text("#000001"),
            glow: text("#000002"),
            accent: text("#000003"),
            outline: text("#000004"),
            shadow: 0.25,
            shadow_colour: text("#000005"),
        };
        assert_eq!(differ(&one, &one), [].into());
        assert_eq!(differ(&one, &other), ALL.into());
        let mut all = one.clone();
        for property in ALL {
            let mut look = one.clone();
            take(&mut look, &other, property);
            assert_eq!(differ(&one, &look), [property].into());
            take(&mut all, &other, property);
        }
        assert_eq!(all, other, "no value is forgotten");
        // One half of a property is the property.
        let darker = Look {
            shadow_colour: text("#000005"),
            ..one.clone()
        };
        assert_eq!(differ(&one, &darker), [Property::Shadow].into());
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
