//! The sound of a whole song for the player of the page. A song has tens of megabytes, so the
//! player gets them from the place on at which it is, and only as fast as it takes them.

use super::{Refused, Shared, parse, saved, work};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::stream::try_unfold;
use serde::Deserialize;
use std::io::Error;
use std::ops::Range;
use std::sync::Arc;
use tracing::warn;
use ws_sound::Whole;

/// So many bytes are read at once, about a second of the sound.
const PIECE: u64 = 200_000;
/// It is the sound of the band: no other web site may play it in the browser of somebody here.
const ONLY_HERE: (HeaderName, &str) = (
    HeaderName::from_static("cross-origin-resource-policy"),
    "same-origin",
);

#[derive(Deserialize)]
pub struct Time {
    /// Which time that the song was played, by the moment of its beat 0.
    zero: u64,
}

pub async fn heard(
    State(shared): State<Shared>,
    Path(number): Path<u16>,
    Query(Time { zero }): Query<Time>,
    headers: HeaderMap,
) -> Result<Response, Refused> {
    let whole = work(shared.bench, move |bench| {
        let library = bench.open()?.1;
        let song = parse(&saved(bench, &library, number)?)?;
        let whole = bench.takes().heard(&song, zero);
        whole.map_err(Refused::Unheard)
    });
    let whole = whole.await?;
    let size = whole.size();
    let asked = headers.get(header::RANGE).and_then(|it| it.to_str().ok());
    let kind = [
        (header::CONTENT_TYPE, "audio/wav"),
        (header::CACHE_CONTROL, "no-store"),
        (header::ACCEPT_RANGES, "bytes"),
        ONLY_HERE,
    ];
    let answer = |status, part: Range<u64>| {
        let length = [(header::CONTENT_LENGTH, part.end - part.start)];
        (status, kind, length, body(whole, part)).into_response()
    };
    Ok(match asked.and_then(|asked| part(asked, size)) {
        None => answer(StatusCode::OK, 0..size),
        Some(part) if part.is_empty() => {
            let all = [(header::CONTENT_RANGE, format!("bytes */{size}"))];
            (StatusCode::RANGE_NOT_SATISFIABLE, all).into_response()
        }
        Some(part) => {
            let last = part.end - 1;
            let range = format!("bytes {}-{last}/{size}", part.start);
            let range = [(header::CONTENT_RANGE, range)];
            (range, answer(StatusCode::PARTIAL_CONTENT, part)).into_response()
        }
    })
}

/// The bytes that a player asks for, none when they are behind the end. `None` when it asks in
/// another way than players do: then it gets all of them, which is always right.
fn part(asked: &str, size: u64) -> Option<Range<u64>> {
    let (from, to) = asked.strip_prefix("bytes=")?.split_once('-')?;
    let from: u64 = from.trim().parse().ok()?;
    let to = match to.trim() {
        "" => size,
        last => last.parse::<u64>().ok()?.saturating_add(1).min(size),
    };
    Some(from.min(to)..to)
}

fn body(whole: Whole, part: Range<u64>) -> Body {
    let whole = Arc::new(whole);
    Body::from_stream(try_unfold(part, move |left| {
        let whole = whole.clone();
        async move {
            if left.is_empty() {
                return Ok(None);
            }
            let to = left.end.min(left.start + PIECE);
            let read = tokio::task::spawn_blocking(move || whole.bytes(left.start..to));
            let read = read.await.map_err(|e| e.to_string()).flatten();
            let bytes = read.map_err(|why| {
                warn!(why, "a recording cannot be heard");
                Error::other(why)
            })?;
            Ok::<_, Error>(Some((bytes, to..left.end)))
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_says_which_bytes_it_wants() {
        for (asked, expected) in [
            ("bytes=0-", Some(0..100)),
            ("bytes=40-", Some(40..100)),
            ("bytes=40-49", Some(40..50)),
            ("bytes=40-900", Some(40..100)),
            ("bytes=100-", Some(100..100)),
            ("bytes=900-", Some(100..100)),
            ("bytes=50-40", Some(41..41)),
            ("bytes=-10", None),
            ("bytes=0-1,5-9", None),
            ("seconds=1-", None),
            ("bytes", None),
        ] {
            assert_eq!(part(asked, 100), expected, "{asked}");
        }
        let last = format!("bytes=1-{}", u64::MAX);
        assert_eq!(part(&last, 100), Some(1..100));
    }
}
