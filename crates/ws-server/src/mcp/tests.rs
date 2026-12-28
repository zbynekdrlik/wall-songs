//! With a client of the protocol, over HTTP, as an AI uses the tools.

use super::*;
use crate::decks::Decks;
use crate::event::{File, Files};
use crate::report::Service;
use crate::testing::{film, soon};
use crate::web;
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;
use std::path::PathBuf;
use ws_rig::ableset;
use ws_rig::presenter::Page;

const SONG: &str = "number = 900\ntitle = \"Koleda\"\nbpm = 60\n\
                    [[main]]\nnumber = 1\ntext = \"Radujme sa!\"\n\
                    [[second]]\nnumber = 1\ntext = \"Veseľme sa!\"\n";

struct Site {
    root: PathBuf,
    board: Arc<Board>,
    bench: Arc<Bench>,
    client: RunningService<RoleClient, ()>,
}

impl Site {
    async fn new(name: &str) -> Site {
        let root = std::env::temp_dir().join(format!("ws-mcp-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("songs")).unwrap();
        let board = Arc::new(Board::default());
        let bench = Arc::new(Bench::new(root.clone()));
        let router = web::router(
            board.clone(),
            Arc::new(Service::default()),
            Arc::new(|_| {}),
            bench.clone(),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await });
        let transport = StreamableHttpClientTransport::from_uri(format!("http://{address}/mcp"));
        let client = ().serve(transport).await.unwrap();
        Site {
            root,
            board,
            bench,
            client,
        }
    }

    /// What a tool answers, or the reason why it did not do it.
    async fn call(&self, tool: &'static str, with: Value) -> Result<Vec<ContentBlock>, String> {
        let Value::Object(with) = with else {
            panic!("the arguments have names");
        };
        let call = CallToolRequestParams::new(tool).with_arguments(with);
        let answer = self.client.call_tool(call).await;
        let answer = answer.map_err(|e| e.to_string())?;
        if answer.is_error == Some(true) {
            return Err(text(&answer.content[0]).to_string());
        }
        Ok(answer.content)
    }

    /// The answer of a tool that only says something.
    async fn told(&self, tool: &'static str, with: Value) -> String {
        let answer = self.call(tool, with).await.unwrap();
        assert_eq!(answer.len(), 1, "{answer:?}");
        text(&answer[0]).to_string()
    }

    /// The picture of a tool that draws, and what it says about it.
    async fn drawn(&self, tool: &'static str, with: Value) -> (Vec<u8>, String) {
        let answer = self.call(tool, with).await.unwrap();
        assert_eq!(answer.len(), 2, "{answer:?}");
        let image = answer[0].as_image().unwrap();
        let picture = BASE64_STANDARD.decode(&image.data).unwrap();
        let is_png = picture[1..4] == *b"PNG";
        let kind = if is_png { "image/png" } else { "image/jpeg" };
        assert_eq!(image.mime_type, kind);
        (picture, text(&answer[1]).to_string())
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{}: {e}", self.root.display());
        }
    }
}

fn text(content: &ContentBlock) -> &str {
    &content.as_text().unwrap().text
}

#[tokio::test]
async fn an_ai_reads_what_it_can_do_here() {
    let site = Site::new("tools").await;
    let server = site.client.peer_info().unwrap();
    let named = server.server_info.as_ref().unwrap();
    assert_eq!(
        (named.name.as_str(), named.version.as_str()),
        ("wall-songs", VERSION)
    );
    assert_eq!(server.instructions.as_deref(), Some(INSTRUCTIONS));

    let mut tools = site.client.list_all_tools().await.unwrap();
    tools.sort_by(|a, b| a.name.cmp(&b.name));
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    let expected = [
        "draw_background",
        "draw_phrase",
        "draw_row",
        "draw_songs",
        "event",
        "guide",
        "lights",
        "loops",
        "passages",
        "read_song",
        "show_loops",
        "slides",
        "songs",
        "style",
        "write_song",
        "write_style",
    ];
    assert_eq!(names, expected);
    for tool in &tools {
        assert!(tool.description.is_some(), "{}", tool.name);
        let hints = tool.annotations.as_ref().unwrap();
        // Another text on the wall in the middle of a song is not an addition.
        let (reads, destroys) = match tool.name.as_ref() {
            "write_song" | "write_style" => (None, Some(true)),
            _ => (Some(true), None),
        };
        let told = (hints.read_only_hint, hints.destructive_hint);
        assert_eq!(told, (reads, destroys), "{}", tool.name);
    }

    let guide = site.told("guide", json!({})).await;
    for part in [GUIDE, SAMPLE_SONG, MOTIONS] {
        assert!(guide.contains(part));
    }
}

#[tokio::test]
async fn the_event_and_the_songs_are_told() {
    let site = Site::new("event").await;
    let song = |number| ableset::Song {
        number,
        title: "Koleda".into(),
        bpm: Some(90.0),
        passages: [("Verse 1", 2.0), ("Chorus", 34.0)]
            .map(|(name, beat)| ableset::Passage {
                name: name.into(),
                beat,
                to: (beat < 34.0).then_some(34.0),
            })
            .into(),
    };
    let event = ableset::Event {
        songs: vec![song(900), song(901)],
        unknown: vec![],
    };
    site.board.event(|desk| {
        desk.files(
            Files::from([(900, File::Broken("x".into()))]),
            Decks::default(),
        );
        desk.setlist(ableset::Told::Event(event));
    });
    let told: Value = serde_json::from_str(&site.told("event", json!({})).await).unwrap();
    assert_eq!(
        told,
        serde_json::to_value(site.board.status().event).unwrap()
    );
    assert_eq!(told["songs"][0]["readiness"]["state"], "broken");
    assert_eq!(told["songs"][1]["readiness"]["state"], "unknown");

    let page = |text: &str| Page {
        id: "s".into(),
        text: text.into(),
    };
    let presentation = Presentation {
        id: "p".into(),
        name: "901 Koleda".into(),
        library: None,
        number: Some(901),
        pages: ["Radujme\nsa!", ""].map(page).into(),
    };
    let slides = [(901, Some(Arc::new(presentation))), (900, None)].into();
    site.board.event(|desk| {
        desk.slides(crate::event::Answer {
            slides,
            trouble: None,
        })
    });
    let slides = site.told("slides", json!({ "number": 901 })).await;
    let slides: Value = serde_json::from_str(&slides).unwrap();
    let expected = json!({ "name": "901 Koleda", "slides": ["Radujme\nsa!", ""] });
    assert_eq!(slides, expected);
    for number in [900, 902] {
        let why = site.call("slides", json!({ "number": number })).await;
        let why = why.unwrap_err();
        assert!(why.contains(&format!("song {number} ")), "{why}");
    }

    let passages = site.told("passages", json!({ "number": 901 })).await;
    let passages: Value = serde_json::from_str(&passages).unwrap();
    let expected = json!([{ "name": "Verse 1", "from": 2.0, "to": 34.0 },
                          { "name": "Chorus", "from": 34.0, "to": null }]);
    assert_eq!(passages, expected);
    let why = site.call("passages", json!({ "number": 902 })).await;
    assert_eq!(why, Err("song 902 is not in the event".into()));

    std::fs::write(site.root.join("songs/900.toml"), SONG).unwrap();
    let broken = vec!["songs/901.toml: x".to_string()];
    site.board.songs(ws_api::Songs {
        broken: broken.clone(),
        ..ws_api::Songs::default()
    });
    let songs: Value = serde_json::from_str(&site.told("songs", json!({})).await).unwrap();
    let file = std::path::Path::new("songs").join("900.toml");
    let listed = json!({ "number": 900, "title": "Koleda", "phrases": 2, "file": file });
    assert_eq!(songs, json!({ "files": [listed], "broken": broken }));

    // An empty event would be the wrong answer.
    site.board.clear(ws_api::PowerState::Off);
    for tool in ["event", "songs"] {
        assert_eq!(site.call(tool, json!({})).await, Err(OFF.into()));
    }
    let song = site.told("read_song", json!({ "number": 900 })).await;
    assert_eq!(song, SONG, "a file is there all the same");
    site.board.clear(ws_api::PowerState::On);
    assert!(
        site.call("event", json!({})).await.is_ok(),
        "it only starts"
    );
    site.board.failed("no notes".into());
    for tool in ["event", "songs"] {
        let why = site.call(tool, json!({})).await.unwrap_err();
        assert_eq!(why, "wall-songs does not work now: no notes");
    }
    // The drawing alone fails: the event is known all the same.
    site.board
        .event(|desk| desk.setlist(ableset::Told::Lost("x".into())));
    assert!(site.call("event", json!({})).await.is_ok());
}

#[tokio::test]
async fn a_song_is_written_and_read() {
    let site = Site::new("write").await;
    let file = std::path::Path::new("songs").join("900.toml");
    let file = file.display();
    let saved = site.told("write_song", json!({ "toml": SONG })).await;
    assert_eq!(saved, format!("Saved as {file}."));
    let other = SONG.replace("[[main]]", "[style]\nfont = \"Nowhere\"\n[[main]]");
    let saved = site.told("write_song", json!({ "toml": other })).await;
    let start = format!("Saved as {file}. The version before is {file}.2");
    assert!(saved.starts_with(&start), "{saved}");
    let notes: Vec<&str> = saved.lines().skip(1).collect();
    let [note] = notes[..] else {
        panic!("{saved}");
    };
    assert!(
        note.starts_with("Note: ") && note.contains("Nowhere"),
        "{note}"
    );
    assert_eq!(
        site.told("read_song", json!({ "number": 900 })).await,
        other
    );
    let before = json!({ "number": 900, "back": 1 });
    assert_eq!(site.told("read_song", before).await, SONG);

    // The reason is told to the AI, so that it can do better.
    for (tool, with, reason) in [
        ("read_song", json!({ "number": 901 }), "no file of song 901"),
        ("read_song", json!({ "number": "../config" }), "u16"),
        ("write_song", json!({ "toml": "number = 1" }), "title"),
        (
            "draw_phrase",
            json!({ "song": 900, "phrase": 7, "second": 1 }),
            "no main phrase 7",
        ),
        (
            "draw_row",
            json!({ "song": 900, "phrase": 1, "count": 1 }),
            "1 pictures",
        ),
    ] {
        let refused = site.call(tool, with).await.unwrap_err();
        assert!(refused.contains(reason), "{reason}: {refused}");
    }
}

#[tokio::test]
async fn a_phrase_can_be_looked_at() {
    let site = Site::new("draw").await;
    std::fs::write(site.root.join("songs/900.toml"), SONG).unwrap();
    let wall = "width = 1920\nheight = 288";
    std::fs::write(site.root.join("config.toml"), wall).unwrap();
    let main = json!({ "song": 900, "phrase": 1, "second": 1.5 });
    let (main, told) = site.drawn("draw_phrase", main).await;
    assert_eq!(told, "Seconds: 1.50.");
    let second = json!({ "song": 900, "phrase": 1, "track": "second", "second": 1.5 });
    let (second, _) = site.drawn("draw_phrase", second).await;
    let draft = SONG.replace("Radujme sa!", "@");
    let draft = draft.replace("Veseľme sa!", "Radujme sa!");
    let draft = draft.replace('@', "Veseľme sa!");
    let draft = json!({ "song": 900, "phrase": 1, "second": 1.5, "draft": draft });
    let (draft, _) = site.drawn("draw_phrase", draft).await;
    // Both tracks stand in the same place, so the same text is the same picture. The draft has
    // the two texts swapped and with that the same letters.
    assert!(main != second && second == draft);

    // In a passage the same phrase moves in another way, but only where it starts there.
    let part = "[[part]]\nfrom = 8\nto = 16\nmotion = { use = \"float\", strength = 3 }\n[[main]]";
    let parts = SONG.replacen("[[main]]", part, 1);
    let mut at = Vec::new();
    for beat in [json!(null), json!(7.4), json!(8), json!(16)] {
        let draft =
            json!({ "song": 900, "phrase": 1, "second": 1.5, "draft": parts, "beat": beat });
        at.push(site.drawn("draw_phrase", draft).await.0);
    }
    assert!(at[0] == main && at[1] == main && at[3] == main);
    assert!(at[2] != main);

    let row = json!({ "song": 900, "phrase": 1 });
    let (_, told) = site.drawn("draw_row", row).await;
    assert_eq!(
        told,
        "Seconds: 0.00, 1.14, 2.29, 3.43, 4.57, 5.71, 6.86, 8.00."
    );
    let row = json!({ "song": 900, "phrase": 1, "from": 1, "to": 2, "count": 3 });
    let (_, told) = site.drawn("draw_row", row).await;
    assert_eq!(told, "Seconds: 1.00, 1.50, 2.00.");
}

#[tokio::test]
async fn an_ai_finds_loops_and_looks_at_a_background() {
    let site = Site::new("loops").await;
    assert_eq!(site.told("lights", json!({})).await, "[]");
    let none = site.told("loops", json!({})).await;
    let (count, drawings) = none.split_once('\n').unwrap();
    assert_eq!((count, drawings.lines().count()), ("0 of 0", 6));
    let rays = site.told("loops", json!({ "words": "lúče" })).await;
    let start = "0 of 0\n{\"about\":";
    assert!(
        rays.starts_with(start) && rays.ends_with("\"label\":\"Lúče\",\"live\":\"rays\"}"),
        "{rays}"
    );
    let shown = site
        .call("show_loops", json!({ "names": ["rays"] }))
        .await
        .unwrap();
    assert_eq!((shown.len(), text(&shown[0])), (2, "rays"));
    let jpeg = BASE64_STANDARD.decode(&shown[1].as_image().unwrap().data);
    assert!(jpeg.unwrap().starts_with(&[0xff, 0xd8]));
    let folder = site.root.join("loops");
    std::fs::create_dir(&folder).unwrap();
    film(
        &folder.join("Glitter Gold 02 - Slow.mov"),
        [16, 16],
        &[0xfd00],
    );
    film(&folder.join("Glitter Blue - Fast.mov"), [16, 16], &[0x001f]);
    std::fs::write(folder.join("broken.mov"), "nothing").unwrap();
    let films = site.bench.films().clone();
    // The folder was found and nobody has looked at the files yet.
    let stop = std::sync::atomic::AtomicBool::new(true);
    films.look_through(std::slice::from_ref(&folder), &stop);
    let unseen = site.told("loops", json!({})).await;
    assert!(
        unseen.starts_with("3 of 3, nobody has looked at 3 yet\n"),
        "{unseen}"
    );
    let running = crate::films::start(vec![folder], films.clone()).unwrap();
    soon(|| {
        let loops = films.loops();
        (loops.files.len() == 3 && loops.unseen == 0).then_some(())
    });
    drop(running);

    let gold = site.told("loops", json!({ "words": "GOLD glitter" })).await;
    let line = r#"{"colour":"gold","file":"Glitter Gold 02 - Slow.mov","pace":"slow"}"#;
    assert_eq!(gold, format!("1 of 3\n{line}"));
    let all = site.told("loops", json!({})).await;
    let lines: Vec<&str> = all.lines().collect();
    assert_eq!((lines.len(), lines[0]), (10, "3 of 3"));
    assert!(lines[1].contains("\"live\":\"aurora\""), "{all}");
    assert!(lines[7].contains("trouble"), "{all}");

    let names = json!({ "names": ["glitter blue - fast.mov", "broken.mov", "gone.mov"] });
    let shown = site.call("show_loops", names).await.unwrap();
    assert_eq!(shown.len(), 4, "{shown:?}");
    assert_eq!(text(&shown[0]), "glitter blue - fast.mov");
    let image = shown[1].as_image().unwrap();
    assert_eq!(image.mime_type, "image/jpeg");
    let jpeg = BASE64_STANDARD.decode(&image.data).unwrap();
    assert!(jpeg.starts_with(&[0xff, 0xd8]));
    assert!(text(&shown[2]).starts_with("broken.mov: "));
    assert!(text(&shown[3]).contains("gone.mov: there is no such file"));
    let many = json!({ "names": vec!["x"; MOST_LOOPS] });
    let shown = site.call("show_loops", many).await.unwrap();
    assert_eq!(shown.len(), MOST_LOOPS);
    let too_many = json!({ "names": vec!["x"; MOST_LOOPS + 1] });
    let refused = site.call("show_loops", too_many).await.unwrap_err();
    assert_eq!(refused, "13 loops: up to 12 at a time");

    let behind = "[[background]]\nnumber = 2\nloops = [{ file = \"Glitter Blue - Fast.mov\" }]\n";
    std::fs::write(site.root.join("songs/900.toml"), format!("{SONG}{behind}")).unwrap();
    let wall = "width = 1920\nheight = 288";
    std::fs::write(site.root.join("config.toml"), wall).unwrap();
    let background = json!({ "song": 900, "number": 2 });
    let (saved, told) = site.drawn("draw_background", background).await;
    assert_eq!(told, "Seconds: 0.00, 1.50, 3.00, 4.50.");
    let draft = behind.replace("Glitter Blue - Fast", "Glitter Gold 02 - Slow");
    let draft = json!({ "song": 900, "number": 2, "draft": format!("{SONG}{draft}") });
    assert!(site.drawn("draw_background", draft).await.0 != saved);
    let phrase =
        |behind: Value| json!({ "song": 900, "phrase": 1, "second": 0.5, "behind": behind });
    let (black, _) = site.drawn("draw_phrase", phrase(json!(null))).await;
    let (blue, _) = site.drawn("draw_phrase", phrase(json!(2))).await;
    assert!(black != blue);
    let refused = site.call("draw_phrase", phrase(json!(3))).await;
    assert_eq!(refused.unwrap_err(), "song 900 has no background 3");
}

#[tokio::test]
async fn an_ai_changes_the_style_of_the_event() {
    let site = Site::new("style").await;
    std::fs::write(site.root.join("songs/900.toml"), SONG).unwrap();
    let own = SONG
        .replace("900", "901")
        .replace("bpm = 60\n", "bpm = 60\nstyle = { colour = \"#00ff00\" }\n");
    std::fs::write(site.root.join("songs/901.toml"), own).unwrap();
    let told = site.told("style", json!({})).await;
    assert!(told.starts_with(crate::library::SAMPLE_THEME), "{told}");
    for line in [
        r#"{"number":900,"own":[],"title":"Koleda"}"#,
        r#"{"number":901,"own":["colour"],"title":"Koleda"}"#,
        r#"{"font":"Anton","missing":"","weight":400.0}"#,
    ] {
        assert!(told.lines().any(|told| told == line), "{line} in {told}");
    }
    let red = crate::library::SAMPLE_THEME.replace("#fff4dc", "#ff0000");
    let (now, names) = site.drawn("draw_songs", json!({})).await;
    assert_eq!(
        names,
        "In reading order: 900 phrase 1 (main), 901 phrase 1 (main)."
    );
    let (draft, _) = site.drawn("draw_songs", json!({ "draft": red })).await;
    assert!(now != draft);
    let written = site.told("write_style", json!({ "toml": red })).await;
    assert!(written.starts_with("Saved as themes"), "{written}");
    assert!(site.drawn("draw_songs", json!({})).await.0 == draft);
    let before = site.told("style", json!({ "back": 1 })).await;
    assert!(before.starts_with(crate::library::SAMPLE_THEME), "{before}");
    let wrong = site
        .call("write_style", json!({ "toml": "name = 1" }))
        .await;
    assert!(wrong.unwrap_err().contains("the theme cannot be read"));
}
