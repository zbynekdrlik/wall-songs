//! The tools for an AI that writes the songs, over the Model Context Protocol at `/mcp`. They are
//! thin: the work is in [`bench`](crate::bench) and [`event`](crate::event).
//!
//! There is no login, like everywhere in the network of the site. But a browser of somebody there
//! could be led here by any page of the internet, so requests of browsers are refused: they say
//! where they come from (`Origin`), programs do not.

use crate::VERSION;
use crate::bench::{Bench, Drawn, OFF, Phrase};
use crate::board::Board;
use crate::library::SAMPLE_SONG;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use ws_api::{EngineState, EventState, Status};
use ws_model::Track;
use ws_rig::presenter::Presentation;

const GUIDE: &str = include_str!("../../../docs/songs.md");
const MOTIONS: &str = include_str!("../../../assets/motions.toml");
const INSTRUCTIONS: &str = "wall-songs draws the animated song texts of a band on an LED wall. \
    Start with `event`: it says which songs the band plays next and which of them have no \
    animated text, or other words than the slides of Presenter. `slides` gives the texts for a \
    new song, `passages` its parts in AbleSet, `guide` says how a song file is written. Work on a draft and look at it with `draw_phrase` and `draw_row`. The owner decides \
    about the texts: show him the pictures before you save anything, because `write_song` puts it \
    on the wall within seconds, also when the song is just being played.";

#[derive(Clone)]
pub struct Tools {
    board: Arc<Board>,
    bench: Arc<Bench>,
}

pub fn service(
    board: Arc<Board>,
    bench: Arc<Bench>,
) -> StreamableHttpService<Tools, NeverSessionManager> {
    let tools = Tools { board, bench };
    // Every request stands for itself, so nothing is left behind by a client that goes away.
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts()
        .enforce_origin_validation();
    StreamableHttpService::new(move || Ok(tools.clone()), Arc::default(), config)
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct OfEvent {
    /// The number of a song of the event.
    number: u16,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReadSong {
    /// The number of the song, as in AbleSet and in Presenter.
    number: u16,
    /// 0 is the song as it is now, 1 the version before it, 2 the one before that.
    #[serde(default)]
    back: u32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WriteSong {
    /// The whole song file (TOML). The number of the song is the one in it.
    toml: String,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum TrackName {
    #[default]
    Main,
    Second,
}

/// Which phrase to draw.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct Which {
    /// The number of the song.
    song: u16,
    /// The number of the phrase in its track.
    phrase: u16,
    #[serde(default)]
    track: TrackName,
    /// A whole song file (TOML) that is not saved, to draw this instead of the saved one.
    draft: Option<String>,
    /// The beat of the song at which the phrase starts, for a song file with passages
    /// (`[[part]]`). Without it the phrase is as in the rest of the song.
    beat: Option<f64>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DrawPhrase {
    #[serde(flatten)]
    which: Which,
    /// Seconds since the start of the phrase.
    second: f64,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DrawRow {
    #[serde(flatten)]
    which: Which,
    /// Seconds since the start of the phrase of the first picture.
    #[serde(default)]
    from: f64,
    /// Seconds of the last picture; without it the end of the phrase.
    to: Option<f64>,
    /// How many pictures, 2 to 12.
    #[serde(default = "eight")]
    count: u32,
}

fn eight() -> u32 {
    8
}

impl From<Which> for Phrase {
    fn from(which: Which) -> Phrase {
        Phrase {
            song: which.song,
            draft: which.draft,
            track: match which.track {
                TrackName::Main => Track::Main,
                TrackName::Second => Track::Second,
            },
            number: which.phrase,
            beat: which.beat,
        }
    }
}

#[tool_router]
impl Tools {
    /// The songs of the nearest event in the order in which they are played, and for each of them
    /// what would be on the wall now: `broken` (its file cannot be used), `textless` (nothing can
    /// start a text: neither phrases for the notes of Ableton nor slides in Presenter), `deckless`
    /// (an animated text, but the song is not in decks.toml, so the note of Ableton does not
    /// start it), `unknown` (no animated text, and Presenter does not answer), `slides` (no
    /// animated text, the slides of Presenter are shown), `differs` (other words than the slides;
    /// where the slides start the phrases, a slide without a phrase that has all of its words) or
    /// `ready`.
    #[tool(annotations(read_only_hint = true))]
    async fn event(&self) -> Result<String, String> {
        pretty(&self.status()?.event)
    }

    /// The slides that Presenter has for a song of the event, in its order: the texts a new song
    /// file starts from. An empty one is where nothing is shown.
    #[tool(annotations(read_only_hint = true))]
    async fn slides(
        &self,
        Parameters(OfEvent { number }): Parameters<OfEvent>,
    ) -> Result<String, String> {
        self.status()?;
        let of = |presentation: &Presentation| {
            let texts = presentation.pages.iter().map(|page| page.text.as_str());
            json!({ "name": presentation.name, "slides": texts.collect::<Vec<_>>() })
        };
        let slides = self.board.event(|desk| desk.presentation(number).map(of));
        pretty(
            &slides
                .ok_or_else(|| format!("no slides of song {number} are known: `event` says why"))?,
        )
    }

    /// The passages of a song of the event, as AbleSet names them, with the beats of the song from
    /// which and up to which each of them goes: the beats of `[[part]]` in a song file. A phrase
    /// often starts a beat or two before the passage it belongs to.
    #[tool(annotations(read_only_hint = true))]
    async fn passages(
        &self,
        Parameters(OfEvent { number }): Parameters<OfEvent>,
    ) -> Result<String, String> {
        self.status()?;
        let passages = self
            .board
            .event(|desk| desk.passages(number).map(<[_]>::to_vec));
        let passages = passages.ok_or_else(|| format!("song {number} is not in the event"))?;
        let ends = passages.iter().skip(1).map(|next| Some(next.beat));
        let lines = passages.iter().zip(ends.chain([None]));
        let lines = lines
            .map(|(passage, to)| json!({ "name": passage.name, "from": passage.beat, "to": to }));
        pretty(&lines.collect::<Vec<_>>())
    }

    /// The song files, and everything that the service cannot use, with the reason.
    #[tool(annotations(read_only_hint = true))]
    async fn songs(&self) -> Result<String, String> {
        let broken = self.status()?.songs.broken;
        let files = self.work(Bench::list).await?;
        pretty(&json!({ "files": files, "broken": broken }))
    }

    /// How a song file is written, with a complete example and every motion that has a name.
    #[tool(annotations(read_only_hint = true))]
    async fn guide(&self) -> String {
        let files = [
            ("assets/sample/song.toml", SAMPLE_SONG),
            ("assets/motions.toml", MOTIONS),
        ];
        let files = files.map(|(name, text)| format!("\n# {name}\n\n```toml\n{text}```\n"));
        format!("{GUIDE}{}", files.concat())
    }

    /// The text of a song file.
    #[tool(annotations(read_only_hint = true))]
    async fn read_song(
        &self,
        Parameters(ReadSong { number, back }): Parameters<ReadSong>,
    ) -> Result<String, String> {
        self.work(move |bench| bench.read(number, back)).await
    }

    /// Saves a song that the owner has seen as pictures. The wall takes it over within seconds.
    /// It is refused with the reason when it cannot be made ready for drawing; what the graphics
    /// card refuses later is named by `songs`. The version before is kept beside it, see `back`
    /// of `read_song`.
    #[tool(annotations(destructive_hint = true))]
    async fn write_song(
        &self,
        Parameters(WriteSong { toml }): Parameters<WriteSong>,
    ) -> Result<String, String> {
        let written = self.work(move |bench| bench.write(&toml)).await?;
        let mut text = format!("Saved as {}.", written.file);
        if let Some(kept) = written.kept {
            text += &format!(" The version before is {kept}.");
        }
        Ok(text + &notes(&written.notes))
    }

    /// One picture of a phrase, as it looks on the black wall with a drum on every beat.
    #[tool(annotations(read_only_hint = true))]
    async fn draw_phrase(
        &self,
        Parameters(DrawPhrase { which, second }): Parameters<DrawPhrase>,
    ) -> Result<CallToolResult, String> {
        let phrase = which.into();
        let drawn = self.work(move |bench| bench.picture(&phrase, second));
        Ok(shown(drawn.await?))
    }

    /// The motion of a phrase as pictures next to each other in reading order, four in a line,
    /// evenly between two times. A short time shows how the text comes or leaves.
    #[tool(annotations(read_only_hint = true))]
    async fn draw_row(
        &self,
        Parameters(DrawRow {
            which,
            from,
            to,
            count,
        }): Parameters<DrawRow>,
    ) -> Result<CallToolResult, String> {
        let phrase = which.into();
        let drawn = self.work(move |bench| bench.row(&phrase, from, to, count));
        Ok(shown(drawn.await?))
    }

    /// Not while it is off or did not start: then it would say that there is no event and nothing
    /// is broken, only because nobody looks.
    fn status(&self) -> Result<Status, String> {
        let status = self.board.status();
        if status.is_off() {
            return Err(OFF.into());
        }
        let engine = &status.engine;
        if engine.state == EngineState::Failed && status.event.state == EventState::Off {
            let why = engine.error.as_deref().unwrap_or_default();
            return Err(format!("wall-songs does not work now: {why}"));
        }
        Ok(status)
    }

    /// Files and the graphics card take their time: not on the threads of the page.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Bench) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let bench = self.bench.clone();
        let done = tokio::task::spawn_blocking(move || work(&bench)).await;
        done.map_err(|e| e.to_string())?
    }
}

#[tool_handler]
impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("wall-songs", VERSION))
            .with_instructions(INSTRUCTIONS)
    }
}

fn pretty(value: &impl serde::Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|e| e.to_string())
}

fn shown(drawn: Drawn) -> CallToolResult {
    let seconds = drawn.seconds.iter().map(|second| format!("{second:.2}"));
    let seconds = seconds.collect::<Vec<_>>().join(", ");
    let text = format!("Seconds: {seconds}.{}", notes(&drawn.notes));
    let picture = ContentBlock::image(BASE64_STANDARD.encode(&drawn.png), "image/png");
    CallToolResult::success(vec![picture, ContentBlock::text(text)])
}

/// What is done differently than the song asks, each on a line of its own.
fn notes(notes: &[String]) -> String {
    notes.iter().map(|note| format!("\nNote: {note}")).collect()
}

#[cfg(test)]
mod tests;
