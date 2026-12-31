use super::*;
use crate::testing::Folder;
use serde_json::json;

/// Everything that can be there is there.
fn full() -> Config {
    let text = "fps = 50\nsong = \"songs/900.toml\"\n\
                [midi]\nfrom = \"foh:37000\"\n\
                [sound]\ndevice = \"wall\"\ninterface = \"Dante\"\nslot = 3\n\
                own = [\"FFT L\"]\nearly_ms = 177\n\
                [ableset]\nurl = \"http://ableset\"\n[presenter]\nurl = \"http://presenter\"\n\
                [machine]\nname = \"songs\"\naddresses = [\"10.0.0.7\"]\n\
                [tls]\nname = \"songs.example.org\"\n[wall]\n[spout]";
    Config::parse(text).unwrap()
}

fn json_of(config: &Config) -> Value {
    serde_json::from_str(&told(config).unwrap()).unwrap()
}

fn at<'a>(value: &'a mut Value, path: &[String]) -> &'a mut Value {
    path.iter().fold(value, |value, key| &mut value[key])
}

/// What is said when this key gets this value.
fn with(path: &[String], value: Value) -> Result<Config, String> {
    let now = full();
    let mut body = json_of(&now);
    *at(&mut body, path) = value;
    asked(Path::new("/root"), &now, body)
}

/// Every key that has a value of its own, with its part of the schema.
fn leaves(schema: &Value, path: &[String], found: &mut Vec<(Vec<String>, Value)>) {
    let Some(keys) = schema["properties"].as_object() else {
        found.push((path.into(), schema.clone()));
        return;
    };
    assert_eq!(schema["additionalProperties"], false, "{path:?}");
    for (key, inner) in keys {
        let path = [path, std::slice::from_ref(key)].concat();
        assert!(inner["title"].is_string(), "{path:?} has a title");
        leaves(inner, &path, found);
    }
}

fn schema() -> (Value, Vec<(Vec<String>, Value)>) {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let mut found = Vec::new();
    leaves(&schema, &[], &mut found);
    (schema, found)
}

#[test]
fn the_schema_has_the_keys_and_the_defaults_of_the_configuration() {
    let (schema, leaves) = schema();
    fn keys(value: &Value, path: &str, found: &mut Vec<String>) {
        match value.as_object() {
            None => found.push(path.into()),
            Some(object) => {
                for (key, value) in object {
                    keys(value, &format!("{path}/{key}"), found);
                }
            }
        }
    }
    let mut there = Vec::new();
    keys(&json_of(&full()), "", &mut there);
    let mut told: Vec<String> = leaves
        .iter()
        .map(|(path, _)| format!("/{}", path.join("/")))
        .collect();
    there.sort_unstable();
    told.sort_unstable();
    assert_eq!(told, there);

    // The values without a file, and those of a part that is not there at first.
    let mut usual = json_of(&Config::default());
    for part in ["sound", "spout", "machine", "tls", "wall"] {
        assert_eq!(schema["properties"][part]["default"], usual[part]);
        assert_eq!(usual[part], Value::Null, "{part}");
        assert_eq!(
            schema["properties"][part]["type"],
            json!(["object", "null"])
        );
    }
    let least = json!({ "device": "wall", "interface": "Dante" });
    let sound: ws_wire::Settings = serde_json::from_value(least.clone()).unwrap();
    usual["sound"] = serde_json::to_value(sound).unwrap();
    for part in ["spout", "tls", "wall"] {
        usual[part] = json_of(&full())[part].clone();
    }
    for (path, leaf) in &leaves {
        match leaf.get("default") {
            Some(default) => assert_eq!(default, at(&mut usual, path), "{path:?}"),
            None => {
                let must = &schema["properties"][&path[0]]["required"];
                let must = must
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!(path[1])));
                assert!(leaf.get("const").is_some() || must, "{path:?}");
            }
        }
    }
}

#[test]
fn the_limits_of_the_schema_are_those_of_the_configuration() {
    let (_, leaves) = schema();
    let mut numbers = 0;
    for (path, leaf) in &leaves {
        let name = path.join(".");
        let refused = |value: Value| {
            let error = with(path, value.clone()).expect_err(&format!("{name} = {value}"));
            assert!(error.starts_with(&name), "{name} = {value}: {error}");
        };
        let taken = |value: Value| {
            let config = with(path, value.clone());
            let config = config.unwrap_or_else(|e| panic!("{name} = {value}: {e}"));
            assert_eq!(*at(&mut json_of(&config), path), value, "{name}");
        };
        if leaf["readOnly"] == true {
            refused(match name.as_str() {
                "ndi.runtime" | "tls.name" => json!("other.example.org"),
                "backgrounds.folders" | "wall.start" => json!(["elsewhere"]),
                _ => json!(2),
            });
            continue;
        }
        let types = &leaf["type"];
        let is = |name: &str| {
            *types == name || types.as_array().is_some_and(|t| t.contains(&json!(name)))
        };
        match is("null") {
            true => taken(Value::Null),
            false => refused(Value::Null),
        }
        refused(json!({}));
        if let Some(values) = leaf["enum"].as_array() {
            numbers += 1;
            for value in values {
                taken(value.clone());
                refused(json!(value.as_u64().unwrap() + 1));
            }
        } else if is("integer") {
            numbers += 1;
            let limit = |key: &str| {
                leaf[key]
                    .as_i64()
                    .unwrap_or_else(|| panic!("{name}: {key}"))
            };
            let (least, most) = (limit("minimum"), limit("maximum"));
            taken(json!(least));
            taken(json!(most));
            refused(json!(least - 1));
            refused(json!(most + 1));
        }
        if leaf["minLength"] == 1 {
            refused(json!(" "));
        }
        if let Some(most) = leaf["maxLength"].as_u64() {
            taken(json!("x".repeat(most as usize)));
            refused(json!("x".repeat(most as usize + 1)));
        }
        if leaf["minItems"] == 1 {
            refused(json!([]));
            refused(json!(["a", ""]));
        }
        if leaf["pattern"] == "^http://" {
            taken(json!("http://x"));
            refused(json!("https://x"));
        }
    }
    assert_eq!(numbers, 6, "width, height, fps, early_ms, rate and slot");
}

#[test]
fn what_can_be_chosen_is_in_the_sources() {
    let (_, leaves) = schema();
    let names: Vec<&Value> = leaves
        .iter()
        .filter_map(|(_, leaf)| leaf.get("x-options"))
        .collect();
    assert_eq!(names, ["midi_ports", "themes"]);

    let root = Folder::new("sources");
    let ports = || Ok(vec!["Ableton-FOH 1".to_string()]);
    let told = |ports| serde_json::to_value(sources(&root.0, ports)).unwrap();
    let nothing = json!({ "midi_ports": ["Ableton-FOH 1"], "themes": [], "errors": [] });
    assert_eq!(told(ports()), nothing);
    for name in ["b.toml", "a.toml", "a.toml.2026", "notes.txt"] {
        root.write(&format!("themes/{name}"), "");
    }
    let themes = json!(["themes/a.toml", "themes/b.toml"]);
    let expected = json!({ "midi_ports": [], "themes": themes, "errors": ["no MIDI here"] });
    assert_eq!(told(Err("no MIDI here".into())), expected);

    std::fs::remove_dir_all(root.0.join("themes")).unwrap();
    root.write("themes", "a file");
    let sources = sources(&root.0, ports());
    assert_eq!(sources.themes, [""; 0]);
    assert!(sources.errors[0].starts_with("themes: "), "{sources:?}");
}

#[test]
fn only_a_whole_configuration_of_this_shape_is_taken() {
    let now = full();
    let ask = |body: Value| asked(Path::new("/root"), &now, body);
    assert_eq!(ask(json_of(&now)).unwrap(), now);
    assert_eq!(json_of(&now)["version"], 1);

    let without = |path: &[&str]| {
        let mut body = json_of(&now);
        let (key, tables) = path.split_last().unwrap();
        let table = tables.iter().fold(&mut body, |value, key| &mut value[*key]);
        table.as_object_mut().unwrap().remove(*key).unwrap();
        ask(body).unwrap_err()
    };
    for path in [
        &["version"][..],
        &["fps"],
        &["midi", "from"],
        &["sound", "slot"],
    ] {
        let error = without(path);
        let expected = format!("{} is missing", path.join("."));
        assert!(error.starts_with(&expected), "{error}");
    }
    assert!(ask(json!([])).unwrap_err().contains("not an object"));
    let mut newer = json_of(&now);
    newer["version"] = json!(2);
    assert_eq!(ask(newer).unwrap_err(), "version = 2 is not 1");

    // A key that is not known, and a kind that is wrong, begin with the key as well.
    let mut odd = json_of(&now);
    odd["midi"]["prt"] = json!(1);
    let error = ask(odd).unwrap_err();
    assert!(
        error.starts_with("midi.prt: ") && error.contains("unknown"),
        "{error}"
    );
    let mut odd = json_of(&now);
    odd["fps"] = json!("many");
    assert!(ask(odd).unwrap_err().starts_with("fps: "));

    // A part that is new does not have to say what is usual.
    let quiet = Config {
        sound: None,
        ..now.clone()
    };
    let mut body = json_of(&quiet);
    body["sound"] = json!({
        "device": "wall", "interface": "Dante", "slot": 3, "own": ["FFT L"], "early_ms": 177,
    });
    assert_eq!(asked(Path::new("/root"), &quiet, body).unwrap(), now);
}

#[test]
fn the_public_name_neither_comes_nor_goes_from_outside() {
    let named = full();
    let plain = Config {
        tls: None,
        ..named.clone()
    };
    for (now, new) in [(&named, &plain), (&plain, &named)] {
        let error = asked(Path::new("/root"), now, json_of(new)).unwrap_err();
        assert!(error.starts_with("tls.port is read only"), "{error}");
    }
    let same = asked(Path::new("/root"), &named, json_of(&named));
    assert_eq!(same.unwrap(), named);
}

#[test]
fn the_key_of_the_ai_goes_nowhere_else_from_outside() {
    let now = full();
    let mut new = now.clone();
    new.ai.model = "maker/other".into();
    assert_eq!(asked(Path::new("/root"), &now, json_of(&new)).unwrap(), new);
    new.ai.address = "https://ai.example.org".into();
    let error = asked(Path::new("/root"), &now, json_of(&new)).unwrap_err();
    assert!(error.starts_with("ai.address is read only"), "{error}");
}

#[test]
fn what_starts_resolume_is_never_said_from_outside() {
    let starts = |program: &str| {
        let mut config = full();
        config.wall.as_mut().unwrap().start = vec![program.into()];
        config
    };
    let ask = |now: &Config, new: &Config| asked(Path::new("/root"), now, json_of(new));
    let (now, other) = (starts("arena"), starts("other"));
    let gone = Config {
        wall: None,
        ..now.clone()
    };
    for (now, new) in [
        (&now, &other),
        (&now, &full()),
        (&full(), &now),
        (&gone, &now),
    ] {
        let error = ask(now, new).unwrap_err();
        assert!(error.starts_with("wall.start is read only"), "{error}");
    }
    // The other names can change beside it, and the whole part can go and come without it.
    let mut named = now.clone();
    named.wall.as_mut().unwrap().texts = "Wall".into();
    for (now, new) in [(&now, &named), (&now, &gone), (&gone, &full())] {
        assert_eq!(&ask(now, new).unwrap(), new);
    }
}

#[test]
fn only_files_of_its_folder_can_be_named_from_outside() {
    let root = Folder::new("named");
    root.write("themes/good.toml", crate::library::SAMPLE_THEME);
    root.write("themes/bad.toml", "nothing = 1");
    let ask = |now: &Config, key: &str, value: &str| {
        let mut body = json_of(now);
        body[key] = json!(value);
        asked(&root.0, now, body)
    };
    let now = full();
    let song = ask(&now, "song", "songs/901.toml").unwrap().song;
    assert_eq!(song, Some("songs/901.toml".into()));
    let theme = ask(&now, "theme", "themes/good.toml").unwrap().theme;
    assert_eq!(theme, Some("themes/good.toml".into()));
    for key in ["song", "theme"] {
        for outside in ["", "/etc/x.toml", "../x.toml", "songs/../../x.toml"] {
            let error = ask(&now, key, outside).unwrap_err();
            let expected = format!("{key}: {outside:?} is not in the folder");
            assert!(error.starts_with(&expected), "{error}");
        }
    }
    for wrong in ["themes/bad.toml", "themes/gone.toml"] {
        let error = ask(&now, "theme", wrong).unwrap_err();
        assert!(error.starts_with(&format!("theme: {wrong}: ")), "{error}");
    }
    // What somebody has written into the file stays possible.
    let far = Config {
        song: Some("/songs/900.toml".into()),
        theme: Some("/gone.toml".into()),
        ..now
    };
    let same = ask(&far, "song", "/songs/900.toml").unwrap();
    assert_eq!(same, far);
}

#[test]
fn a_slip_in_the_file_keeps_no_other_change_away() {
    let mut now = full();
    now.ndi.name = " ".into();
    now.sound.as_mut().unwrap().rate = 32_000;
    let mut body = json_of(&now);
    body["fps"] = json!(25);
    let ask = |body: &Value| asked(Path::new("/root"), &now, body.clone());
    assert_eq!(ask(&body).unwrap().fps, 25);
    // Whoever changes that part can put it right.
    body["sound"]["device"] = json!("another");
    let refused = ask(&body).unwrap_err();
    assert!(refused.starts_with("sound.rate = 32000 "), "{refused}");
}

#[test]
fn only_a_name_that_somebody_writes_has_to_be_one() {
    for part in ["ndi", "backgrounds"] {
        // It stood so in the file already.
        let mut now = full();
        let name = match part {
            "ndi" => &mut now.ndi.name,
            _ => &mut now.backgrounds.name,
        };
        *name = " ".into();
        let ask = |body: &Value| asked(Path::new("/root"), &now, body.clone());
        let mut body = json_of(&now);
        body["fps"] = json!(25);
        assert_eq!(ask(&body).unwrap().fps, 25, "{part}");
        body[part]["name"] = json!("Another");
        assert!(ask(&body).is_ok(), "{part}");
        body[part]["name"] = json!("");
        let refused = ask(&body).unwrap_err();
        assert!(refused.starts_with(&format!("{part}.name: ")), "{refused}");
    }
}

#[test]
fn channels_that_are_recorded_have_names_of_their_own() {
    let record = |names: &[&str]| {
        let path = ["sound", "record"].map(String::from);
        with(&path, json!(names)).map(|config| config.sound.unwrap().record)
    };
    let names = ["PA L", "PA R"];
    assert_eq!(record(&names).unwrap(), names);
    assert!(record(&[]).unwrap().is_empty());
    // The first of the others is "L".
    for wrong in [
        ["PA L", " "],
        ["PA L", "PA L"],
        ["PA L", "L"],
        ["PA L", "FFT L"],
    ] {
        let refused = record(&wrong).unwrap_err();
        assert!(refused.starts_with("sound.record: "), "{wrong:?} {refused}");
    }
}

#[test]
fn a_sound_that_comes_early_is_that_of_the_band_s_own_track() {
    let own = |names: Value| {
        let path = ["sound", "own"].map(String::from);
        with(&path, names).map(|config| config.sound.unwrap().own)
    };
    assert_eq!(own(json!(["FFT L", "FFT R"])).unwrap(), ["FFT L", "FFT R"]);
    let refused = own(json!([])).unwrap_err();
    assert!(refused.starts_with("sound.early_ms: "), "{refused}");
}
