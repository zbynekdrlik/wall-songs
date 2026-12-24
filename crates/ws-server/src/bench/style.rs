//! The style of the event on the bench: its file, and how the songs look with another one.

use super::{Bench, COLUMNS, Film, Sheet, WIDTH, Written, alone, height, replace, with_card};
use crate::config::Config;
use crate::library::{Library, SAMPLE_THEME};
use crate::show;
use std::path::PathBuf;
use std::time::Instant;
use tracing::info;
use ws_model::{Playing, Song, Theme, Track};

/// At this part of its time a phrase has come whole and does not leave yet.
const MOMENT: f64 = 0.6;
/// So many of them can be asked for at a time.
const MOST: usize = 64;

impl Bench {
    /// The text of the style that counts, or of the version that many steps before it.
    pub fn theme(&self, library: &Library, back: u32) -> Result<String, String> {
        let Some(older) = back.checked_sub(1) else {
            return Ok(library.theme_text().into());
        };
        let path = self.theme_file()?;
        let version = self.version(&path, older)?;
        std::fs::read_to_string(&version).map_err(|e| self.told(&version, &e))
    }

    /// Changes the style of the event. As with [`Bench::rewrite`] nobody else writes meanwhile,
    /// and the version before is kept, also when it was the built-in one.
    pub fn restyle<E: From<String>>(
        &self,
        change: impl FnOnce(&Library) -> Result<String, E>,
    ) -> Result<Written, E> {
        let _alone = self.alone_with_files();
        let library = self.open()?.1;
        let text = change(&library)?;
        Ok(self.save_theme(&library, &text)?)
    }

    fn save_theme(&self, library: &Library, text: &str) -> Result<Written, String> {
        let theme = Theme::from_toml(text).map_err(|e| e.to_string())?;
        let mut notes = Vec::new();
        let font = &theme.style.font;
        if library.fonts().find(font, theme.style.weight).is_none() {
            let instead = library.fonts().fallback_family();
            notes.push(format!("font {font:?} is not here, {instead:?} is used"));
        }
        let path = self.theme_file()?;
        let written = || {
            if let Some(folder) = path.parent() {
                std::fs::create_dir_all(folder)?;
            }
            // One that cannot be read would be lost.
            match crate::files::read(&path)? {
                Some(before) if before == text.as_bytes() => Ok(None),
                before => {
                    let before = before.unwrap_or_else(|| SAMPLE_THEME.into());
                    replace(&path, Some(&before), text)
                }
            }
        };
        let kept = written().map_err(|e| self.told(&path, &e))?;
        let written = Written {
            file: self.name(&path),
            kept: kept.map(|kept| self.name(&kept)),
            notes,
        };
        info!(?written, "the style of the event was written from outside");
        Ok(written)
    }

    fn theme_file(&self) -> Result<PathBuf, String> {
        Ok(Config::load(&self.root)?.theme_file(&self.root))
    }

    /// One picture of each of these phrases on one sheet, in their order. A phrase is a song and
    /// the place of one of its phrases. `None` as with [`Bench::film`].
    pub fn posters(
        &self,
        library: &Library,
        phrases: Vec<(Song, Track, usize)>,
        turn: u64,
    ) -> Result<Option<Film>, String> {
        if phrases.is_empty() || phrases.len() > MOST {
            return Err(format!("{} pictures: 1 to {MOST}", phrases.len()));
        }
        let mut cards = self.alone();
        if !self.is_newest(turn) {
            return Ok(None);
        }
        let start = Instant::now();
        let config = Config::load(&self.root)?;
        let size = [WIDTH[1], height(&config, WIDTH[1])];
        let count = phrases.len();
        let mut sheet = Sheet::new(count, COLUMNS, size, 0);
        for (i, (song, track, place)) in phrases.into_iter().enumerate() {
            if !self.is_newest(turn) {
                return Ok(None);
            }
            let song = alone(song, track, place);
            let seconds = song.track(track)[0].seconds_alone(song.bpm) * MOMENT;
            let prepared = library.check(song)?;
            let scene = show::phrase(&prepared, track, Playing::new(0, seconds), None);
            let still = with_card(&mut cards, size, &prepared, |card| card.still(&scene))?;
            sheet.put(i, &still.on_black());
        }
        drop(cards);
        let film = Film::of(&sheet, count)?;
        let took_ms = start.elapsed().as_millis();
        info!(count, took_ms, "songs were drawn in a style");
        Ok(Some(film))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;
    use ws_model::Property;

    fn swap(text: &str, one: &str, other: &str) -> Result<String, String> {
        assert!(text.contains(one), "{one}");
        Ok(text.replace(one, other))
    }

    #[test]
    fn the_built_in_style_can_be_changed_and_comes_back() {
        let root = Folder::new("bench-style");
        let bench = Bench::new(root.0.clone());
        let theme = |back| bench.theme(&bench.open()?.1, back);
        assert_eq!(theme(0).unwrap(), SAMPLE_THEME);
        assert!(theme(1).is_err(), "nobody has changed it");

        let blue = |library: &Library| swap(library.theme_text(), "#fff4dc", "#0000ff");
        let written = bench.restyle(blue).unwrap();
        let file = PathBuf::from("themes").join("event.toml");
        assert_eq!(written.file, file.display().to_string());
        assert!(written.kept.unwrap().starts_with(&written.file));
        assert_eq!(written.notes, [""; 0]);
        let now = std::fs::read_to_string(root.0.join(&file)).unwrap();
        assert_eq!(now, SAMPLE_THEME.replace("#fff4dc", "#0000ff"));
        assert_eq!(
            (theme(0).unwrap(), theme(1).unwrap()),
            (now.clone(), SAMPLE_THEME.into())
        );

        // The same once more is no new version.
        let same = bench.restyle(|library| Ok::<_, String>(library.theme_text().into()));
        assert_eq!(same.unwrap().kept, None);
        assert_eq!(theme(1).unwrap(), SAMPLE_THEME);
        assert!(theme(2).is_err());

        // One that cannot be used changes nothing, and a font that is not here is told.
        let broken = bench.restyle(|library| swap(library.theme_text(), "size = 1.0", "size = 0"));
        assert!(broken.unwrap_err().contains("`size`"));
        assert_eq!(theme(0).unwrap(), now);
        let gone = bench.restyle(|library| swap(library.theme_text(), "Anton", "Gone"));
        let told = "font \"Gone\" is not here, \"Anton\" is used";
        assert_eq!(gone.unwrap().notes, [told]);
    }

    #[test]
    fn the_file_that_the_configuration_names_is_the_one_that_changes() {
        let root = Folder::new("bench-named-style");
        root.write("config.toml", "theme = \"themes/a.toml\"");
        let bench = Bench::new(root.0.clone());
        assert!(bench.open().is_err(), "it has to be there");
        root.write("themes/a.toml", SAMPLE_THEME);
        let blue = |library: &Library| swap(library.theme_text(), "#fff4dc", "#0000ff");
        bench.restyle(blue).unwrap();
        let theme = bench.open().unwrap().1.theme().style.colour.to_string();
        assert_eq!(theme, "#0000ff");
        assert!(!root.0.join("themes/event.toml").exists());
    }

    /// The light of a picture on the sheet: red, green and blue. A JPEG mixes them a little.
    fn light(film: &Film, place: u32) -> [u64; 3] {
        let picture = crate::bench::tests::picture_of(film, place);
        let mut light = [0; 3];
        for point in picture.rgba.as_chunks::<4>().0 {
            for (sum, value) in light.iter_mut().zip(point) {
                *sum += u64::from(*value);
            }
        }
        light
    }

    #[test]
    fn every_song_is_seen_in_a_style_that_is_not_saved() {
        let root = Folder::new("bench-posters");
        root.write("config.toml", "width = 1920\nheight = 288");
        let bench = Bench::new(root.0.clone());
        let song = |rest: &str| {
            let head = "number = 900\ntitle = \"Koleda\"\nbpm = 60\nmotion = []\n";
            Song::from_toml(&format!("{head}{rest}")).unwrap()
        };
        let green = "[style]\ncolour = \"#00ff00\"\nglow = \"#00ff00\"\n";
        let text = "[[main]]\nnumber = 1\ntext = \"Pokoj\"\n[[second]]\nnumber = 1\n\
                    text = \"Radujme sa!\"\n";
        let phrases = || {
            vec![
                (song(text), Track::Main, 0),
                (song(&format!("{green}{text}")), Track::Main, 0),
                (song(text), Track::Second, 0),
            ]
        };
        let library = || bench.open().unwrap().1;
        let mut theme = library().theme().clone();
        theme.style.colour = "#ff0000".to_string().try_into().unwrap();
        theme.style.glow = theme.style.colour;
        let draw = |theme: &Theme| {
            let library = library().with_theme(theme.clone());
            let film = bench.posters(&library, phrases(), bench.turn(false));
            film.unwrap().unwrap()
        };
        let film = draw(&theme);
        assert_eq!((film.count, film.columns, film.size), (3, 3, [480, 72]));
        let [event, own, second] = [0, 1, 2].map(|place| light(&film, place));
        assert!(event[0] > 10 * event[1].max(1), "{event:?}");
        assert!(own[1] > 10 * own[0].max(1), "the song has its own: {own:?}");
        assert!(second[0] > event[0], "a longer text: {second:?}");
        // The event has the last word.
        theme.everywhere = [Property::Colour, Property::Glow].into();
        let film = draw(&theme);
        assert_eq!(light(&film, 1), light(&film, 0));

        let old = bench.turn(true);
        bench.turn(false);
        let library = library();
        assert_eq!(bench.posters(&library, phrases(), old), Ok(None));
        let now = bench.turn(true);
        assert!(bench.posters(&library, Vec::new(), now).is_err());
        let many = vec![phrases().remove(0); MOST + 1];
        assert!(bench.posters(&library, many, now).is_err());
    }
}
