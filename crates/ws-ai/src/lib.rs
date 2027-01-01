//! A language model on the internet: one question, one answer in a fixed form. It is asked the way
//! OpenRouter wants it (`POST …/chat/completions`), which other providers understand too.
//!
//! It costs money, so nothing here asks twice, and nothing asks by itself.

use axum::http::{Request, StatusCode, header};
use http_body_util::Full;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use tracing::{info, warn};
use wstack_https::Token;
use wstack_https::http::{client, exchange};

/// A model thinks and writes for up to a minute, longer only when something is wrong there. A
/// browser behind the tunnel of Cloudflare gets no answer after 100 seconds.
const PATIENCE: Duration = Duration::from_secs(90);
/// So much it may write, in its own pieces of words, with what it thinks before that.
const LONGEST: u32 = 12_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    /// `https://openrouter.ai/api/v1`
    pub address: String,
    /// `anthropic/claude-sonnet-5.6`
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    /// What its money is for, in a fixed word: whoever pays sees the costs by it. Nothing of a
    /// person or a song.
    pub purpose: &'static str,
    /// What the model is there for and what it has to keep to.
    pub rules: String,
    /// What is wanted this time.
    pub text: String,
    /// The JSON schema of the answer.
    pub form: Value,
}

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Silence {
    /// The provider does not accept the key.
    Key,
    /// What was paid is used up.
    Credit,
    /// Too many questions; later there is an answer again.
    Busy,
    /// The provider cannot be reached or does not work.
    Away(String),
    /// There is an answer, but not in the form that was asked for.
    Nonsense(String),
}

/// Asks once. When this is dropped, nobody waits for the answer any more.
pub async fn ask(model: Model, key: Token, question: Question) -> Result<Value, Silence> {
    // Windows can take ten seconds to check whom it talks to, and the thread waits with it: so
    // this has one of its own, as the keeper of the certificate has.
    let (_here, gone) = oneshot::channel::<()>();
    let (tell, told) = oneshot::channel();
    let work = move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let answered = match runtime {
            Err(e) => Err(Silence::Away(e.to_string())),
            Ok(runtime) => runtime.block_on(async {
                tokio::select! {
                    answered = asked(&model, &key, &question) => answered,
                    _ = gone => Err(Silence::Away("nobody waits for it".into())),
                }
            }),
        };
        // Nobody is there any more when it was dropped.
        let _ = tell.send(answered);
    };
    let thread = std::thread::Builder::new().name("ai".into()).spawn(work);
    thread.map_err(|e| Silence::Away(e.to_string()))?;
    let answered = told.await;
    answered.unwrap_or_else(|_| Err(Silence::Away("the question was lost".into())))
}

async fn asked(model: &Model, key: &Token, question: &Question) -> Result<Value, Silence> {
    let Question {
        purpose,
        rules,
        text,
        form,
    } = question;
    let body = json!({
        "model": model.name,
        "user": purpose,
        "messages": [
            { "role": "system", "content": rules },
            { "role": "user", "content": text },
        ],
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "answer", "strict": true, "schema": form },
        },
        "max_tokens": LONGEST,
        // Only those who keep to the form, and who do not keep the texts of the band.
        "provider": { "require_parameters": true, "data_collection": "deny" },
    });
    let request = Request::post(format!("{}/chat/completions", model.address))
        .header(header::AUTHORIZATION, format!("Bearer {}", key.secret()))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::from(body.to_string()))
        .map_err(|e| Silence::Away(e.to_string()))?;
    let begin = Instant::now();
    let http = client().map_err(Silence::Away)?;
    let answered = exchange(&http, request, PATIENCE).await;
    let took_ms = begin.elapsed().as_millis();
    let (status, body) = answered.map_err(|why| {
        warn!(took_ms, why, "the AI did not answer");
        Silence::Away(why)
    })?;
    let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
    let usage = &answer["usage"];
    info!(
        %status,
        took_ms,
        model = model.name,
        purpose,
        read = %usage["prompt_tokens"],
        written = %usage["completion_tokens"],
        cost = %usage["cost"],
        "the AI answered"
    );
    let read = answer_in(status, &answer);
    if let Err(why) = &read {
        warn!(?why, "the answer of the AI is of no use");
    }
    read
}

/// What the model has written, out of what the provider sends with it.
fn answer_in(status: StatusCode, answer: &Value) -> Result<Value, Silence> {
    let choice = &answer["choices"][0];
    // Something can go wrong after the provider has begun to answer.
    let errors = [&answer["error"], &choice["error"]];
    let error = errors.into_iter().find(|error| !error.is_null());
    if status.is_success() && error.is_none() {
        if choice["finish_reason"] == "length" {
            return Err(Silence::Nonsense("it is cut off".into()));
        }
        let text = choice["message"]["content"].as_str().unwrap_or_default();
        return serde_json::from_str(text).map_err(|e| Silence::Nonsense(e.to_string()));
    }
    let told = error.and_then(|error| error["code"].as_u64());
    let told = told.filter(|_| status.is_success());
    Err(match told.unwrap_or(status.as_u16().into()) {
        401 => Silence::Key,
        402 => Silence::Credit,
        429 => Silence::Busy,
        code => {
            let why = error.and_then(|error| error["message"].as_str());
            Silence::Away(format!("{code} {}", why.unwrap_or_default()))
        }
    })
}

#[cfg(test)]
mod tests;
