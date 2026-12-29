//! The colour scenes of the lights. The people at the lights make and name them in BlinderKitten;
//! a small service beside it lists them and starts one (zbynekdrlik/blinderkitten#49), and takes
//! the tempo of a song (zbynekdrlik/blinderkitten#56). Nothing else of the lights can be reached
//! there: no brightness, no strobe, nobody's own light.

use crate::http::{client, reason};
use reqwest::{RequestBuilder, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The service is on the same computer. What takes longer is too late for the beginning of a
/// background.
const PATIENCE: Duration = Duration::from_secs(1);
/// To say that BlinderKitten is closed the service needs two seconds, sometimes twice. A look has
/// the time for it.
const LOOKING: Duration = Duration::from_secs(5);
/// The longest fade that the service takes.
const LONGEST: Duration = Duration::from_secs(10);

/// A scene, with colours of red, green and blue from 0 to 1.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Scene {
    /// It stays when somebody renames or sorts the scenes.
    pub id: String,
    pub name: String,
    /// The whole stage.
    pub base: [f32; 3],
    /// The lights that stand out from it.
    pub effect: [f32; 3],
}

/// What is on.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Now {
    /// `None` while it is no scene of the list.
    pub id: Option<String>,
    pub name: Option<String>,
    #[serde(default)]
    pub by: By,
    /// `false` while the people at the lights keep it for themselves.
    pub enabled: bool,
    /// `None` until somebody gives one, and from a service that does not take any.
    #[serde(default)]
    pub tempo: Option<Tempo>,
}

/// The tempo that the lights go by.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Tempo {
    pub bpm: f64,
    #[serde(default)]
    pub by: By,
}

/// Who started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum By {
    WallSongs,
    #[default]
    #[serde(other)]
    Hand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Taken,
    /// The people at the lights keep them for themselves.
    Off,
    /// It would not be taken a moment later either.
    Never(String),
    NotNow(String),
}

#[derive(Serialize)]
struct Start<'a> {
    id: &'a str,
    fade_s: f64,
}

#[derive(Serialize)]
struct Pace {
    bpm: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    beat_in_s: Option<f64>,
}

#[derive(Deserialize)]
struct Told {
    taken: bool,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
struct List {
    scenes: Vec<Scene>,
}

/// The service at an address, `http://name:port`.
pub struct Lights {
    address: String,
    client: reqwest::Client,
}

impl Lights {
    pub fn new(address: &str) -> Result<Lights, String> {
        Ok(Lights {
            address: address.trim_end_matches('/').into(),
            client: client(PATIENCE)?,
        })
    }

    /// In the order of the people at the lights. `None` while BlinderKitten is closed.
    pub async fn scenes(&self) -> Result<Option<Vec<Scene>>, String> {
        let list: Option<List> = self.ask("/api/scenes").await?;
        Ok(list.map(|list| list.scenes))
    }

    /// `None` while BlinderKitten is closed.
    pub async fn now(&self) -> Result<Option<Now>, String> {
        self.ask("/api/scene").await
    }

    /// The lights go over to this scene. It is asked for once: whether it is still wanted a moment
    /// later is known only to the caller.
    pub async fn start(&self, scene: &str, fade: Duration) -> Result<Answer, String> {
        let start = Start {
            id: scene,
            fade_s: fade.min(LONGEST).as_secs_f64(),
        };
        let url = format!("{}/api/scene", self.address);
        let answer = answered(self.client.post(url).json(&start)).await?;
        read(answer).await.map(meant)
    }

    /// The lights go by this tempo, in beats a minute, and take the beat that comes after `one` as
    /// the first of a bar. Without it the beat stays where it is. `None` from a service that is too
    /// old for it.
    pub async fn tempo(&self, bpm: f64, one: Option<Duration>) -> Result<Option<Answer>, String> {
        let beat_in_s = one.map(|one| one.as_secs_f64());
        let url = format!("{}/api/tempo", self.address);
        let question = self.client.post(url).json(&Pace { bpm, beat_in_s });
        let answer = answered(question).await?;
        if answer.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        read(answer).await.map(|told| Some(meant(told)))
    }

    async fn ask<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, String> {
        let question = self.client.get(format!("{}{path}", self.address));
        let answer = answered(question.timeout(LOOKING)).await?;
        if answer.status() == StatusCode::SERVICE_UNAVAILABLE {
            return Ok(None);
        }
        read(answer).await.map(Some)
    }
}

fn meant(Told { taken, reason }: Told) -> Answer {
    match (taken, reason.as_str()) {
        (true, _) => Answer::Taken,
        (false, "off") => Answer::Off,
        (false, "unknown scene") => Answer::Never(reason),
        (false, _) => Answer::NotNow(reason),
    }
}

async fn answered(question: RequestBuilder) -> Result<Response, String> {
    question.send().await.map_err(|e| reason(&e))
}

async fn read<T: DeserializeOwned>(answer: Response) -> Result<T, String> {
    let answer = answer.error_for_status().map_err(|e| reason(&e))?;
    answer.json().await.map_err(|e| reason(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::Json;
    use axum::routing::{get, post};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

    async fn at(router: Router) -> Lights {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, router).await });
        Lights::new(&address).unwrap()
    }

    /// Answers like the service beside BlinderKitten.
    async fn service() -> Lights {
        let scenes = json!({ "scenes": [
            { "id": "scene-06", "name": "jantárová", "base": [1.0, 0.42, 0], "effect": [1, 1, 1],
              "cue": 6 },
        ] });
        let now = json!({ "id": null, "name": null, "by": "hand", "since": "x", "enabled": false });
        let start = async |Json(start): Json<Value>| {
            let reason = match start["id"].as_str() {
                Some("scene-06") => {
                    assert_eq!(start, json!({ "id": "scene-06", "fade_s": 2.5 }));
                    return (StatusCode::OK, Json(json!({ "taken": true })));
                }
                Some("scene-07") => {
                    assert_eq!(start["fade_s"], 10.0, "a longer one is not taken");
                    "off"
                }
                Some("scene-08") => "blinderkitten not ready",
                Some("broken") => return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({}))),
                _ => "unknown scene",
            };
            let told = json!({ "taken": false, "reason": reason });
            (StatusCode::OK, Json(told))
        };
        let router = Router::new()
            .route("/api/scenes", get(async || Json(scenes)))
            .route("/api/scene", get(async || Json(now)).post(start));
        at(router).await
    }

    #[tokio::test]
    async fn the_scenes_and_what_is_on_are_read() {
        let lights = service().await;
        let scene = Scene {
            id: "scene-06".into(),
            name: "jantárová".into(),
            base: [1.0, 0.42, 0.0],
            effect: [1.0; 3],
        };
        assert_eq!(lights.scenes().await, Ok(Some(vec![scene])));
        let now = Now {
            id: None,
            name: None,
            by: By::Hand,
            enabled: false,
            tempo: None,
        };
        assert_eq!(lights.now().await, Ok(Some(now)));
        let by = |by: &str| serde_json::from_value::<By>(json!(by)).unwrap();
        assert_eq!(by("wall-songs"), By::WallSongs);
        assert_eq!(by("somebody new"), By::Hand);
    }

    #[tokio::test]
    async fn a_scene_is_taken_or_the_reason_says_whether_to_ask_again() {
        let lights = service().await;
        let start = |scene: &'static str, seconds| {
            let fade = Duration::from_secs_f64(seconds);
            lights.start(scene, fade)
        };
        assert_eq!(start("scene-06", 2.5).await, Ok(Answer::Taken));
        assert_eq!(start("scene-07", 60.0).await, Ok(Answer::Off));
        let later = Answer::NotNow("blinderkitten not ready".into());
        assert_eq!(start("scene-08", 1.0).await, Ok(later));
        let never = Answer::Never("unknown scene".into());
        assert_eq!(start("scene-99", 1.0).await, Ok(never));
        let error = start("broken", 1.0).await.unwrap_err();
        assert!(error.contains("500"), "{error}");
    }

    #[tokio::test]
    async fn a_tempo_goes_with_the_next_one_or_without_it() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let desk = asked.clone();
        let take = async move |Json(tempo): Json<Value>| {
            desk.lock().unwrap().push(tempo.clone());
            let told = match tempo["bpm"].as_f64() {
                Some(128.0) => json!({ "taken": true }),
                Some(83.0) => json!({ "taken": false, "reason": "off" }),
                _ => json!({ "taken": false, "reason": "blinderkitten not ready" }),
            };
            Json(told)
        };
        let now = json!({ "id": "x", "name": "x", "by": "wall-songs", "enabled": true,
            "tempo": { "bpm": 128.0, "by": "wall-songs" } });
        let router = Router::new()
            .route("/api/tempo", post(take))
            .route("/api/scene", get(async || Json(now)));
        let lights = at(router).await;
        let one = Some(Duration::from_millis(310));
        assert_eq!(lights.tempo(128.0, one).await, Ok(Some(Answer::Taken)));
        assert_eq!(lights.tempo(83.0, None).await, Ok(Some(Answer::Off)));
        let later = Answer::NotNow("blinderkitten not ready".into());
        assert_eq!(lights.tempo(70.5, None).await, Ok(Some(later)));
        let sent = [
            json!({ "bpm": 128.0, "beat_in_s": 0.31 }),
            json!({ "bpm": 83.0 }),
            json!({ "bpm": 70.5 }),
        ];
        assert_eq!(*asked.lock().unwrap(), sent);
        let tempo = lights.now().await.unwrap().unwrap().tempo;
        let by = By::WallSongs;
        assert_eq!(tempo, Some(Tempo { bpm: 128.0, by }));
        // It takes scenes alone.
        assert_eq!(service().await.tempo(128.0, one).await, Ok(None));
    }

    #[tokio::test]
    async fn a_closed_program_is_no_error() {
        let closed = async || (StatusCode::SERVICE_UNAVAILABLE, "{}");
        let router = Router::new()
            .route("/api/scenes", get(closed))
            .route("/api/scene", get(async || StatusCode::NOT_FOUND));
        let lights = at(router).await;
        assert_eq!(lights.scenes().await, Ok(None));
        assert!(lights.now().await.unwrap_err().contains("404"));
    }

    #[tokio::test]
    async fn a_look_has_more_time_than_a_start() {
        // The service looks for a closed BlinderKitten for two seconds.
        let slow = async || {
            tokio::time::sleep(PATIENCE * 2).await;
            (StatusCode::SERVICE_UNAVAILABLE, "{}")
        };
        let router = Router::new().route("/api/scene", get(slow).post(slow));
        let lights = at(router).await;
        let start = lights.start("scene-03", Duration::ZERO);
        let (now, start) = tokio::join!(lights.now(), start);
        assert_eq!(now, Ok(None));
        assert!(start.unwrap_err().contains("timed out"));
    }

    #[tokio::test]
    async fn lights_that_are_not_there_are_told() {
        let nobody = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", nobody.local_addr().unwrap());
        drop(nobody);
        let lights = Lights::new(&address).unwrap();
        assert!(lights.now().await.is_err());
        let start = lights.start("scene-06", Duration::ZERO).await;
        assert!(start.unwrap_err().contains("error sending request"));
    }
}
