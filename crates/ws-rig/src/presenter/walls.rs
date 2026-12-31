//! The computers with a Resolume into which Presenter writes its texts itself. It calls them walls
//! and has them in its settings, where each can be switched on and off.

use super::Reader;
use crate::http::reason;
use serde::{Deserialize, Serialize};

const PATH: &str = "/integrations/resolume/hosts";

/// One of them. A change has to say all of it again but the id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wall {
    #[serde(skip_serializing)]
    pub id: String,
    pub label: String,
    /// The name of the computer in the network, or its address.
    pub host: String,
    pub port: u16,
    pub is_enabled: bool,
}

pub struct Walls(Reader);

impl Walls {
    /// `address` is `http://name` or `http://name:port`.
    pub fn new(address: &str) -> Result<Walls, String> {
        Reader::new(address).map(Walls)
    }

    pub async fn all(&self) -> Result<Vec<Wall>, String> {
        self.0.get(PATH).await
    }

    /// Switches one on or off. The rest of it stays as it was read.
    pub async fn turn(&self, wall: &Wall, on: bool) -> Result<(), String> {
        let Reader { client, address } = &self.0;
        let wall = Wall {
            is_enabled: on,
            ..wall.clone()
        };
        let url = format!("{address}{PATH}/{}", wall.id);
        let answer = client.put(url).json(&wall).send().await;
        let answer = answer.and_then(reqwest::Response::error_for_status);
        answer.map(drop).map_err(|e| reason(&e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::{Json, Path};
    use axum::http::StatusCode;
    use axum::routing::{get, put};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn one_is_switched_and_the_rest_of_it_stays() {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let desk = asked.clone();
        let change = async move |Path(id): Path<String>, Json(wall): Json<Value>| {
            let known = id == "a0";
            desk.lock().unwrap().push((id, wall));
            match known {
                true => StatusCode::OK,
                false => StatusCode::NOT_FOUND,
            }
        };
        // So much more Presenter tells about each.
        let all = json!([{ "id": "a0", "label": "songs", "host": "songs-pc.lan", "port": 8091,
            "isEnabled": false, "createdAt": "x", "status": { "state": "disabled" } }]);
        let router = Router::new()
            .route(PATH, get(async || Json(all)))
            .route(&format!("{PATH}/{{id}}"), put(change));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async { axum::serve(listener, router).await });

        let walls = Walls::new(&address).unwrap();
        let all = walls.all().await.unwrap();
        let wall = Wall {
            id: "a0".into(),
            label: "songs".into(),
            host: "songs-pc.lan".into(),
            port: 8091,
            is_enabled: false,
        };
        assert_eq!(all, std::slice::from_ref(&wall));
        assert_eq!(walls.turn(&wall, true).await, Ok(()));
        assert_eq!(walls.turn(&wall, false).await, Ok(()));
        let gone = Wall {
            id: "b1".into(),
            ..wall
        };
        let error = walls.turn(&gone, true).await.unwrap_err();
        assert!(error.contains("404"), "{error}");
        let said =
            |on| json!({ "label": "songs", "host": "songs-pc.lan", "port": 8091, "isEnabled": on });
        let expected = [("a0", true), ("a0", false), ("b1", true)];
        let expected = expected.map(|(id, on)| (id.to_string(), said(on)));
        assert_eq!(*asked.lock().unwrap(), expected);
    }
}
