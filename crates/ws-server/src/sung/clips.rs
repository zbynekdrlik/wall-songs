//! What the band's set gets of a song that was timed by its singing: a clip for each line and one
//! for each word, for whoever puts them there.

use super::timed::list;
use crate::takes::steps;
use serde::Serialize;
use ws_api::prepare::Track;
use ws_model::Song;
use ws_rig::ableset::Word;

/// The last word of a line lasts so many beats at the most.
const LONGEST: f64 = 2.0;
/// A line that begins sooner after the last word of the one before is sung over it.
const APART: f64 = 0.1;

/// In beats of the song, each list in its order and nothing in it over another: a track of a set
/// has one clip at a time.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Clips {
    pub lines: Vec<Word>,
    pub words: Vec<Word>,
}

/// The clips of the texts of which it is known when they are sung. A line that is sung over
/// another one has no room and is left out.
pub fn clips(song: &Song) -> Clips {
    let course = steps(&song.course);
    let of = |track, phrases: &[ws_model::Phrase]| {
        let texts = list(&course, track).iter().filter_map(|(beat, number)| {
            let phrase = phrases.iter().find(|phrase| phrase.number == *number)?;
            let words: Vec<&str> = phrase.text.split_whitespace().collect();
            let sung: Vec<f64> = phrase.sung.iter().map(|word| beat + word).collect();
            let is_known = !words.is_empty() && words.len() == sung.len();
            let is_known = is_known && sung.windows(2).all(|two| two[0] < two[1]);
            let words = words.into_iter().map(String::from).zip(sung);
            is_known.then(|| words.collect::<Vec<_>>())
        });
        texts.collect::<Vec<_>>()
    };
    let mut lines = of(Track::Main, &song.main);
    lines.extend(of(Track::Second, &song.second));
    lines.sort_by(|a, b| a[0].1.total_cmp(&b[0].1));
    let mut clear = 0.0;
    lines.retain(|line| {
        let is_apart = line[0].1 >= clear;
        if is_apart {
            clear = line[line.len() - 1].1 + APART;
        }
        is_apart
    });
    let begins = lines.iter().skip(1).map(|next| next[0].1);
    let begins: Vec<f64> = begins.chain([f64::INFINITY]).collect();
    let mut clips = Clips::default();
    for (line, next) in lines.iter().zip(begins) {
        let end = (line[line.len() - 1].1 + LONGEST).min(next);
        let ends = line.iter().skip(1).map(|(_, beat)| *beat).chain([end]);
        let words = line.iter().zip(ends).map(|((text, beat), to)| Word {
            text: text.clone(),
            beat: *beat,
            to,
        });
        clips.words.extend(words);
        let text: Vec<&str> = line.iter().map(|(word, _)| word.as_str()).collect();
        clips.lines.push(Word {
            text: text.join(" "),
            beat: line[0].1,
            to: end,
        });
    }
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sung::over;

    #[test]
    fn a_song_has_a_clip_for_each_line_and_each_word() {
        let song = Song::from_toml(
            "number = 900\ntitle = \"x\"\nbpm = 60\n\
             [[main]]\nnumber = 1\ntext = \"Haleluja,\\nspievaj mu\"\nsung = [0.25, 1, 2.5]\n\
             [[main]]\nnumber = 2\ntext = \"nikto nepočul\"\n\
             [[main]]\nnumber = 3\ntext = \"dve slová\"\nsung = [0.25, 0.25]\n\
             [[second]]\nnumber = 1\ntext = \"Amen\"\nsung = [0.25]\n\
             [course]\nmain = [[4, 1], [8, 2], [12, 3], [20, 1], [28, 0], [40, 1]]\n\
             second = [[7.25, 1], [22, 1], [22.35, 1]]\n",
        )
        .unwrap();
        let clips = clips(&song);
        let told = |list: &[Word]| {
            let told = list
                .iter()
                .map(|word| (word.text.clone(), word.beat, word.to));
            told.collect::<Vec<_>>()
        };
        let line = |text: &str, beat, to| (text.to_string(), beat, to);
        // The one at 22 is sung over the first text, the one at 22.35 a moment after its end.
        let lines = [
            line("Haleluja, spievaj mu", 4.25, 7.5),
            line("Amen", 7.5, 9.5),
            line("Haleluja, spievaj mu", 20.25, 22.6),
            line("Amen", 22.6, 24.6),
            line("Haleluja, spievaj mu", 40.25, 44.5),
        ];
        assert_eq!(told(&clips.lines), lines);
        let first = [
            line("Haleluja,", 4.25, 5.0),
            line("spievaj", 5.0, 6.5),
            line("mu", 6.5, 7.5),
            line("Amen", 7.5, 9.5),
        ];
        assert_eq!(told(&clips.words)[..4], first);
        assert_eq!(clips.words.len(), 11);
        // From there they come back as they were.
        let untimed = {
            let mut song = song.clone();
            song.main[0].sung.clear();
            song
        };
        assert_eq!(over(untimed, &clips.words).main[0].sung, [0.25, 1.0, 2.5]);
    }
}
