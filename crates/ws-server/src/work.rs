//! Everything that is there only while wall-songs is on: the drawing with its stream, the notes,
//! the sound, and whoever is followed. It starts and stops as a whole ([`crate::switch`]), so
//! that afterwards nothing holds a device or a connection. The page stays.

use crate::behind::{self, Backdrop};
use crate::board::Board;
use crate::choices::Choices;
use crate::config::Config;
use crate::ears::{self, Ears};
use crate::engine::{self, Outside, Running};
use crate::films::Films;
use crate::hearing::{Hearing, Source as Sound};
use crate::input::{Arrived, Inlet, Input};
use crate::notes::{self, Notes, Source};
use crate::recording::Recording;
use crate::resume::{self, Before};
use crate::sung::kept;
use crate::texts::Texts;
use crate::{event, lights, link, presenter};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Instant, SystemTime};
use tokio::task::JoinSet;
use tracing::error;
use ws_rig::ableset::Words;
use ws_sound::Recorded;

/// What is played instead of the band.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub notes: PathBuf,
    pub sound: Option<PathBuf>,
}

pub struct Work {
    /// What it was started with.
    config: Config,
    followers: JoinSet<()>,
    notes: Notes,
    running: Running,
    behind: Option<Backdrop>,
    ears: Option<Ears>,
}

impl Work {
    /// Reads files and may take a moment. The followers run on the runtime of the caller. `films`
    /// learns which loops there are.
    pub fn start(
        root: &Path,
        config: Config,
        files: Option<&Files>,
        board: &Arc<Board>,
        films: Films,
    ) -> Result<Work, String> {
        let choices = Choices::left(root);
        let (source, sound, ears) = match files {
            Some(files) => {
                let start = Arc::new(OnceLock::new());
                let sound = match &files.sound {
                    Some(file) => Sound::File(Recorded::read(file)?, start.clone()),
                    None => Sound::Nothing,
                };
                let name = files.notes.display().to_string();
                let notes = Recording::read(&files.notes)?;
                (Source::File { name, notes, start }, sound, None)
            }
            None => {
                let (ears, news) =
                    ears::start(config.port, root, board).map_err(|e| e.to_string())?;
                let midi = &config.midi;
                let source = Source::Port(midi.listen.then(|| midi.port.clone()));
                (source, Sound::Band(news), Some(ears))
            }
        };
        // A file has its own beginning.
        let (before, texts) = match &source {
            Source::File { notes, .. } => (Vec::new(), Texts::recorded(notes, choices.clone())),
            Source::Port(_) => {
                let Before { list, live } = resume::before(root, Instant::now(), SystemTime::now());
                let texts = Texts {
                    live,
                    ahead: Vec::new(),
                    choices: choices.clone(),
                };
                (list, texts)
            }
        };
        let (notes, arriving) = notes::start(source, root, choices, board)?;
        let outside = Outside::new(arriving, before, texts, Hearing::new(sound));
        let behind = behind::start(root, &config, board, films).map_err(|e| e.to_string())?;
        let (asker, behind) = behind.unzip();
        let name = config.ndi.name.clone();
        let running = engine::start(root.into(), name, board.clone(), outside, asker);
        let running = running.map_err(|e| e.to_string())?;
        // What is played from a file comes from there alone.
        let inlet = files.is_none().then(|| notes.inlet());
        Ok(Work {
            followers: follow(root, &config, board, inlet),
            config,
            notes,
            running,
            behind,
            ears,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// For what comes from the page.
    pub fn inlet(&self) -> Inlet {
        self.notes.inlet()
    }

    /// Returns when everything is given back and nobody writes on the board any more.
    pub async fn stop(self) {
        let Work {
            mut followers,
            notes,
            running,
            behind,
            ears,
            ..
        } = self;
        followers.shutdown().await;
        // They wait for their threads.
        let rest = tokio::task::spawn_blocking(move || {
            drop(notes);
            drop(running);
            drop(behind);
            drop(ears);
        });
        if let Err(e) = rest.await {
            error!(error = %e, "the work did not end in order");
        }
    }
}

/// Without an inlet only the event is followed, for the page.
fn follow(root: &Path, config: &Config, board: &Arc<Board>, inlet: Option<Inlet>) -> JoinSet<()> {
    let mut followers = JoinSet::new();
    let (event, desk, inlet_of_event) = (config.clone(), board.clone(), inlet.clone());
    let folder = root.to_path_buf();
    followers.spawn(async move {
        let take = |input| {
            if let Some(inlet) = &inlet_of_event {
                let at = Instant::now();
                inlet(Arrived { at, input });
            }
        };
        let ahead = |texts| take(Input::Ahead(texts));
        let sung = |words: &Words| kept::keep(&folder, words);
        match event::follow(&event, &desk, ahead, take, sung).await {}
    });
    if let Some(inlet) = inlet {
        // Without the notes nobody misses the computer that sends them.
        let from = config.midi.from.clone().filter(|_| config.midi.listen);
        let board_of_link = board.clone();
        followers.spawn(async move { match link::follow(from.as_ref(), &board_of_link).await {} });
        let (of_lights, root, desk) = (config.lights.clone(), root.to_path_buf(), board.clone());
        followers.spawn(async move { match lights::follow(&of_lights, &root, &desk).await {} });
        let (config, board) = (config.presenter.clone(), board.clone());
        followers.spawn(async move { match presenter::follow(&config, &inlet, &board).await {} });
    }
    followers
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[tokio::test]
    async fn nobody_has_the_board_after_a_stop() {
        let root = Folder::new("stop");
        // The engine starts again and again, and no graphics card is needed.
        root.write("config.toml", "width = 0");
        let files = Files {
            notes: root.write("notes.txt", ""),
            sound: None,
        };
        let board = Arc::new(Board::default());
        let work = Work::start(
            &root.0,
            Config::default(),
            Some(&files),
            &board,
            Films::default(),
        )
        .unwrap();
        // The follower of the event has begun.
        tokio::task::yield_now().await;
        assert!(Arc::strong_count(&board) > 1);
        work.stop().await;
        assert_eq!(Arc::strong_count(&board), 1);
    }

    #[tokio::test]
    async fn everything_that_draws_or_sends_is_watched() {
        let root = Folder::new("watched");
        let text = r#"
            width = 64
            height = 36
            [ndi]
            name = "T"
            runtime = "no-ndi-here"
            [backgrounds]
            name = "B"
            folders = ["."]
            [spout]
            texts = "ST"
            background = "SB"
        "#;
        root.write("config.toml", text);
        let files = Files {
            notes: root.write("notes.txt", ""),
            sound: None,
        };
        let (board, films) = (Arc::new(Board::default()), Films::default());
        let config = Config::load(&root.0).unwrap();
        let work = Work::start(&root.0, config, Some(&files), &board, films).unwrap();
        let all = [
            "the drawing of the backgrounds",
            "the drawing of the texts",
            "the sending of B",
            "the sending of SB over Spout",
            "the sending of ST over Spout",
            "the sending of T",
        ];
        let begin = Instant::now();
        loop {
            let mut beating = board.guard.beating();
            beating.sort();
            if beating == all {
                break;
            }
            assert!(begin.elapsed().as_secs() < 60, "{beating:?}");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        work.stop().await;
        assert_eq!(
            board.guard.beating(),
            [""; 0],
            "what is off may stand still"
        );
    }
}
