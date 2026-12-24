//! The first version of a song that nobody has prepared: its slides in Presenter become phrases,
//! which the slides go on starting. Each of them moves as it does on the wall already, so the
//! song looks the same until somebody tunes a phrase.

use crate::change::motions;
use crate::words;
use toml_edit::{ArrayOfTables, DocumentMut, Table, value};
use ws_model::Song;
use ws_model::motion::Uses;

const REMARK: &str = "\
# Begun on the page from the slides of Presenter. A slide with the words of a phrase moves as that
# phrase says.
";

/// What AbleSet and Presenter say of the song.
#[derive(Debug, Clone, PartialEq)]
pub struct First {
    pub number: u16,
    pub title: String,
    /// Beats a minute.
    pub bpm: f64,
    /// In their order.
    pub slides: Vec<String>,
}

/// The text of the file. `saved` is what is there already, for example a style without a phrase:
/// it stays. `None` when the song has phrases, which nobody may write over.
pub fn text(saved: Option<&str>, first: &First, motion: &Uses) -> Result<Option<String>, String> {
    let there = saved.map(Song::from_toml).transpose();
    let there = there.map_err(|e| e.to_string())?;
    if there.is_some_and(|song| !song.main.is_empty() || !song.second.is_empty()) {
        return Ok(None);
    }
    let phrases = phrases(&first.slides)?;
    if phrases.is_empty() {
        return Err(format!("song {} has no slide with a text", first.number));
    }
    let file = saved.unwrap_or_default().parse::<DocumentMut>();
    let mut file = file.map_err(|e| e.to_string())?;
    if saved.is_none() {
        file["number"] = value(i64::from(first.number));
        file["title"] = value(&first.title);
        file["bpm"] = value(crate::change::number(first.bpm));
    }
    file["led_by"] = value("presenter");
    if !file.contains_key("motion") {
        file["motion"] = value(motions(motion)?);
    }
    file["main"] = phrases.into();
    let remark = if saved.is_none() { REMARK } else { "" };
    Ok(Some(format!("{remark}{file}")))
}

/// A slide that comes again with the same words is the same phrase.
fn phrases(slides: &[String]) -> Result<ArrayOfTables, String> {
    let mut heard = Vec::new();
    let mut phrases = ArrayOfTables::new();
    for slide in slides.iter().filter(|slide| !slide.trim().is_empty()) {
        let words = words::of(slide);
        if heard.contains(&words) {
            continue;
        }
        heard.push(words);
        let number = i64::try_from(heard.len()).map_err(|e| e.to_string())?;
        let mut phrase = Table::new();
        phrase["number"] = value(number);
        phrase["text"] = value(slide);
        phrases.push(phrase);
    }
    Ok(phrases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ws_model::motion::Use;
    use ws_model::{LedBy, Phrase};

    fn first(slides: &[&str]) -> First {
        First {
            number: 900,
            title: "Koleda \"stará\"".into(),
            bpm: 92.5,
            slides: slides.iter().map(|slide| slide.to_string()).collect(),
        }
    }

    fn calm() -> Uses {
        let slow = Use {
            strength: 0.5,
            ..Use::of("drift")
        };
        Uses(vec![Use::of("fade"), slow])
    }

    fn begun(saved: Option<&str>, slides: &[&str]) -> String {
        text(saved, &first(slides), &calm()).unwrap().unwrap()
    }

    #[test]
    fn every_different_slide_is_a_phrase_with_its_text_as_it_is() {
        let hard = "Radujme \"sa\"\\\n'''haj\"\"\", haj'\t#1";
        let file = begun(
            None,
            &[
                "",
                "Nám, nám\nnarodil sa",
                hard,
                " \n",
                "nám nám narodil sa!",
            ],
        );
        assert!(file.starts_with("# Begun on the page"), "{file}");
        let song = Song::from_toml(&file).unwrap();
        assert_eq!((song.number, &*song.title), (900, "Koleda \"stará\""));
        assert_eq!((song.bpm, song.led_by), (92.5, LedBy::Presenter));
        assert_eq!(song.motion, Some(calm()));
        let phrases = [Phrase::new(1, "Nám, nám\nnarodil sa"), Phrase::new(2, hard)];
        assert_eq!(song.main, phrases);
        assert_eq!(song.second, []);
    }

    #[test]
    fn a_style_that_is_there_stays_with_its_remarks() {
        let saved = "number = 900 # the carol\ntitle = \"Moja\"\nbpm = 60\nmotion = \"rise\"\n\n\
                     # gold\n[style]\nglow = \"#ffaa00\"\n";
        let file = begun(Some(saved), &["Haj"]);
        for kept in [
            "number = 900 # the carol\n",
            "# gold\n[style]\nglow = \"#ffaa00\"\n",
        ] {
            assert!(file.contains(kept), "{file}");
        }
        assert!(!file.contains("Begun"), "{file}");
        let before = Song::from_toml(saved).unwrap();
        let expected = Song {
            led_by: LedBy::Presenter,
            main: vec![Phrase::new(1, "Haj")],
            ..before
        };
        assert_eq!(Song::from_toml(&file).unwrap(), expected);
    }

    #[test]
    fn phrases_that_are_there_are_never_written_over() {
        for track in ["main", "second"] {
            let saved = format!(
                "number = 900\ntitle = \"x\"\nbpm = 60\n[[{track}]]\nnumber = 1\ntext = \"Haj\"\n"
            );
            assert_eq!(text(Some(&saved), &first(&["Iné"]), &calm()), Ok(None));
        }
    }

    #[test]
    fn without_a_text_there_is_nothing_to_begin_with() {
        for slides in [&[][..], &["", "\n"]] {
            let why = text(None, &first(slides), &calm()).unwrap_err();
            assert_eq!(why, "song 900 has no slide with a text");
        }
    }
}
