use super::*;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

/// Who asked, and what.
type Seen = Arc<Mutex<Vec<(HeaderMap, Value)>>>;

/// A provider on the loopback that always answers the same.
async fn provider(status: u16, answer: &str) -> (Model, Seen) {
    let seen = Seen::default();
    let (status, answer) = (StatusCode::from_u16(status).unwrap(), answer.to_string());
    let hear = move |State(seen): State<Seen>, headers: HeaderMap, body: String| async move {
        let body = serde_json::from_str(&body).unwrap();
        seen.lock().unwrap().push((headers, body));
        (status, answer)
    };
    let router = Router::new()
        .route("/v1/chat/completions", post(hear))
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    let name = "maker/model".into();
    (Model { address, name }, seen)
}

fn key() -> Token {
    Token::parse(&"k".repeat(24)).unwrap()
}

fn question() -> Question {
    Question {
        purpose: "counting",
        rules: "Be brief.".into(),
        text: "How many?".into(),
        form: json!({ "type": "object" }),
    }
}

async fn answer(status: u16, answer: &str) -> Result<Value, Silence> {
    let (model, _) = provider(status, answer).await;
    ask(model, key(), question()).await
}

/// What a provider sends around the text of the model.
fn around(text: &str) -> String {
    let choice = json!({ "finish_reason": "stop", "message": { "content": text } });
    json!({ "choices": [choice], "usage": { "cost": 0.01 } }).to_string()
}

#[tokio::test]
async fn a_question_goes_out_with_the_key_and_its_form() {
    let (model, seen) = provider(200, &around(r#"{"count":3}"#)).await;
    let answered = ask(model, key(), question()).await;
    assert_eq!(answered, Ok(json!({ "count": 3 })));
    let seen = seen.lock().unwrap();
    let [(headers, body)] = &seen[..] else {
        panic!("it asked {} times", seen.len());
    };
    let bearer = format!("Bearer {}", "k".repeat(24));
    assert_eq!(headers[header::AUTHORIZATION], bearer.as_str());
    assert_eq!(body["model"], "maker/model");
    assert_eq!(body["user"], "counting");
    let messages = json!([
        { "role": "system", "content": "Be brief." },
        { "role": "user", "content": "How many?" },
    ]);
    assert_eq!(body["messages"], messages);
    let form = &body["response_format"]["json_schema"];
    assert_eq!(form["schema"], json!({ "type": "object" }));
    assert_eq!(form["strict"], true);
    assert_eq!(body["provider"]["data_collection"], "deny");
    // Whoever is asked learns nothing about the site.
    assert!(!headers.contains_key(header::REFERER), "{headers:?}");
}

#[tokio::test]
async fn every_refusal_has_its_reason() {
    let refused = |message: &str| json!({ "error": { "message": message } }).to_string();
    assert_eq!(answer(401, &refused("x")).await, Err(Silence::Key));
    assert_eq!(answer(402, &refused("x")).await, Err(Silence::Credit));
    assert_eq!(answer(429, "").await, Err(Silence::Busy));
    let away = |why: &str| Err(Silence::Away(why.into()));
    let nobody = answer(503, &refused("no provider")).await;
    assert_eq!(nobody, away("503 no provider"));
    assert_eq!(answer(500, "<html>").await, away("500 "));
    // It went wrong after the answer had begun.
    let late = json!({ "error": { "code": 429, "message": "x" } });
    assert_eq!(answer(200, &late.to_string()).await, Err(Silence::Busy));
    let late = json!({ "choices": [{ "error": { "code": 502, "message": "gone" } }] });
    assert_eq!(answer(200, &late.to_string()).await, away("502 gone"));
}

#[tokio::test]
async fn an_answer_in_another_form_is_nonsense() {
    let cut = json!({ "finish_reason": "length", "message": { "content": "{}" } });
    let cut = json!({ "choices": [cut] }).to_string();
    for text in [&around("Three."), "{}", "", &cut] {
        let answered = answer(200, text).await;
        let nonsense = matches!(answered, Err(Silence::Nonsense(_)));
        assert!(nonsense, "{text}: {answered:?}");
    }
}

#[tokio::test]
async fn nobody_at_the_address_is_told() {
    let nobody = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", nobody.local_addr().unwrap());
    drop(nobody);
    let name = String::new();
    let answered = ask(Model { address, name }, key(), question()).await;
    assert!(matches!(answered, Err(Silence::Away(_))), "{answered:?}");
}
