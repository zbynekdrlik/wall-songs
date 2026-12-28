//! Finds in a recording when the words of a song are sung. The network that listens wants all it
//! can get of the processor and three gigabytes of memory, and the wall must never wait for that. So
//! it works in a process of its own, `wall-songs words`: one question comes in on the standard
//! input, and what is known goes out line by line, each one a [`News`].

mod clips;
mod job;
pub mod kept;
mod laid;
mod timed;

pub use clips::{Clips, clips};
pub use job::Singing;
pub use laid::{laid, over};
pub use timed::{Place, lines, timed};

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::PathBuf;
use ws_sound::{Cut, Excerpt};
use ws_words::{Line, Listener, Sung, to_rate};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// The folder of the network.
    pub network: PathBuf,
    /// The sound: files that follow each other, each from one second to another.
    pub sound: Vec<(PathBuf, f64, f64)>,
    /// What is sung there, one after another. The seconds are those of the sound.
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum News {
    /// So much of the sound was heard, from 0 to 1.
    Heard(f64),
    /// Where each line is. `None` when they do not fit into the sound.
    Found(Option<Vec<Sung>>),
}

/// What `wall-songs words` does.
pub fn answer(question: impl Read, mut out: impl Write) -> Result<(), String> {
    let question = serde_json::from_reader(question);
    let Question {
        network,
        sound,
        lines,
    } = question.map_err(|e| format!("the question cannot be read: {e}"))?;
    let mut tell = |news: &News| {
        let line = serde_json::to_string(news).map_err(|e| e.to_string())?;
        writeln!(out, "{line}")
            .and_then(|()| out.flush())
            .map_err(|e| format!("nobody listens any more: {e}"))
    };
    let cut = |(file, from, to)| Cut { file, from, to };
    let cuts: Vec<Cut> = sound.into_iter().map(cut).collect();
    let sound = to_rate(&Excerpt::read(&cuts)?.mono());
    let listener = Listener::open(&network).map_err(|e| e.to_string())?;
    let mut told = Ok(());
    let heard = listener.hear(&sound, |part| {
        told = tell(&News::Heard(part));
        told.is_ok()
    });
    let heard = heard.map_err(|e| e.to_string())?;
    told?;
    let found = heard.and_then(|heard| heard.find(&lines));
    tell(&News::Found(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_are_written_like_this() {
        let sung = Sung {
            words: vec![1.5],
            sure: 0.25,
        };
        for (news, line) in [
            (News::Heard(0.5), r#"{"heard":0.5}"#),
            (News::Found(None), r#"{"found":null}"#),
            (
                News::Found(Some(vec![sung])),
                r#"{"found":[{"words":[1.5],"sure":0.25}]}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&news).unwrap(), line);
            assert_eq!(serde_json::from_str::<News>(line).unwrap(), news);
        }
    }
}
