use super::*;
use rig_service::Machine;
use ws_wire::Settings;

/// As people leave it: remarks everywhere, a table in braces and one without a header.
const FILE: &str = "\
# The wall of the songs.
fps = 50   # the wall runs at 50
width = 1920

[midi]
# Ask the FOH before you touch this.
port = 'Ableton-FOH'
from = \"foh:37000\" # Bome

# [presenter]
# url = \"http://presenter\"

[sound] # our own device
# its name in Dante
device = \"wall\"
interface = \"Dante\"
channels = [
  \"L\", # left
  \"R\",
]
# the end
";

fn apply(text: &str, change: impl FnOnce(&mut Config)) -> Result<String, String> {
    let mut config = Config::parse(text).unwrap();
    change(&mut config);
    super::apply(text, &config)
}

/// What becomes of the text; the same with the ends of lines of Windows.
fn changed(text: &str, change: impl Fn(&mut Config)) -> String {
    let done = apply(text, &change).unwrap();
    let windows = |text: &str| text.replace('\n', "\r\n");
    if text.contains('\n') {
        assert_eq!(apply(&windows(text), &change).unwrap(), windows(&done));
    }
    done
}

#[test]
fn a_value_is_replaced_and_everything_else_stays() {
    let done = changed(FILE, |config| {
        config.fps = 60;
        config.midi.port = "Say \"hi\"".into();
        config.sound.as_mut().unwrap().channels = vec!["a".into(), "b".into()];
    });
    // A list is written anew; the remarks around it stay.
    let expected = FILE
        .replace("fps = 50 ", "fps = 60 ")
        .replace("'Ableton-FOH'", "'Say \"hi\"'")
        .replace("[\n  \"L\", # left\n  \"R\",\n]", "[\"a\", \"b\"]");
    assert_eq!(done, expected);
    assert_eq!(changed(FILE, |_| {}), FILE);
}

#[test]
fn a_new_value_comes_under_the_others_of_its_table() {
    let done = changed(FILE, |config| {
        config.height = 540;
        config.sound.as_mut().unwrap().slot = Some(3);
        config.ndi.name = "TEST".into();
        config.presenter.url = Some("http://presenter:8080".into());
    });
    let expected = FILE
        .replace("width = 1920\n", "width = 1920\nheight = 540\n")
        .replace("  \"R\",\n]\n", "  \"R\",\n]\nslot = 3\n")
        + "\n[ndi]\nname = \"TEST\"\n\n[presenter]\nurl = \"http://presenter:8080\"\n";
    assert_eq!(done, expected);
    // A remark behind the last value belongs to it.
    let done = changed("[midi]\nport = \"a\" # b", |config| {
        config.midi.from = Some("foh:1".to_string().try_into().unwrap());
    });
    assert_eq!(done, "[midi]\nport = \"a\" # b\nfrom = \"foh:1\"");
    // A table that is there and empty.
    let done = changed("[midi] # a\n# b\n[ndi]\n", |config| {
        config.midi.port = "x".into();
    });
    assert_eq!(done, "[midi] # a\nport = \"x\"\n# b\n[ndi]\n");
}

#[test]
fn the_first_value_of_the_file_comes_before_its_tables() {
    let fps = |config: &mut Config| config.fps = 50;
    assert_eq!(changed("", fps), "fps = 50\n");
    let file = "# All of it\n[ndi]\nname = \"a\"\n";
    assert_eq!(changed(file, fps), format!("fps = 50\n{file}"));
    // Some editors of Windows put a mark before everything.
    let marked = format!("\u{feff}{file}");
    assert_eq!(changed(&marked, fps), format!("\u{feff}fps = 50\n{file}"));
    let name = |config: &mut Config| config.ndi.name = "a".into();
    assert_eq!(changed("", name), "[ndi]\nname = \"a\"\n");
    assert_eq!(
        changed("fps = 50", name),
        "fps = 50\n\n[ndi]\nname = \"a\"\n"
    );
}

#[test]
fn what_goes_away_leaves_its_remarks() {
    let done = changed(FILE, |config| {
        config.midi.from = None;
        config.sound = None;
    });
    let expected = "\
# The wall of the songs.
fps = 50   # the wall runs at 50
width = 1920

[midi]
# Ask the FOH before you touch this.
port = 'Ableton-FOH'
# Bome

# [presenter]
# url = \"http://presenter\"

# our own device
# its name in Dante
# the end
";
    assert_eq!(done, expected);
    let theme = "theme = \"a.toml\"\nfps = 50";
    let without = |config: &mut Config| config.theme = None;
    assert_eq!(changed(theme, without), "fps = 50");
    let theme = "theme = \"a.toml\"    # of the band\nfps = 50";
    assert_eq!(changed(theme, without), "# of the band\nfps = 50");
    let theme = "fps = 50\n  theme = \"a.toml\"";
    assert_eq!(changed(theme, without), "fps = 50\n");
}

#[test]
fn other_ways_to_write_a_table_are_kept() {
    let file = "fps = 50\nmidi = { port = \"a\", from = \"foh:1\" } # b\nndi.name = \"c\" # d\n";
    let done = changed(file, |config| {
        config.midi.port = "x".into();
        config.midi.from = None;
        config.ndi.name = "y".into();
        config.ndi.runtime = Some("z".into());
        config.width = 640;
    });
    let expected = "fps = 50\nmidi = { port = \"x\" } # b\nwidth = 640\n\
                    ndi.name = \"y\" # d\nndi.runtime = \"z\"\n";
    assert_eq!(done, expected);

    let machine = "machine = { name = 'songs', addresses = ['10.0.0.7'] } # b\n";
    let done = changed(machine, |config| {
        let machine = config.machine.as_mut().unwrap();
        machine.addresses.push("10.0.0.8".into());
    });
    let more = machine.replace("'10.0.0.7'", "\"10.0.0.7\", \"10.0.0.8\"");
    assert_eq!(done, more);

    let machine = "machine = { name = \"songs\", addresses = [] } # a\n";
    let done = changed(machine, |config| config.machine = None);
    assert_eq!(done, "# a\n");
    let machine = "machine.name = \"songs\"\n# a\nmachine.addresses = []\nfps = 50\n";
    let done = changed(machine, |config| config.machine = None);
    assert_eq!(done, "# a\nfps = 50\n");
    let done = changed("fps = 50\n", |config| {
        config.machine = Some(Machine {
            name: "songs".into(),
            addresses: vec!["10.0.0.7".into()],
        });
        config.sound = Some(Settings {
            device: "wall".into(),
            interface: "Dante".into(),
            channels: vec!["L".into()],
            own: vec![],
            record: vec![],
            rate: 48_000,
            slot: None,
            early_ms: None,
        });
    });
    let expected = "fps = 50\n\n[machine]\naddresses = [\"10.0.0.7\"]\nname = \"songs\"\n\n\
                    [sound]\nchannels = [\"L\"]\ndevice = \"wall\"\ninterface = \"Dante\"\n\
                    own = []\nrate = 48000\nrecord = []\n";
    assert_eq!(done, expected);
}

#[test]
fn a_file_that_cannot_be_read_is_not_changed() {
    let config = Config::default();
    assert!(
        super::apply("fps = 0", &config)
            .unwrap_err()
            .contains("fps = 0")
    );
    let odd = Config {
        song: Some("a\nb".into()),
        ..Config::default()
    };
    let done = super::apply("", &odd).unwrap();
    assert_eq!(Config::parse(&done).unwrap(), odd, "any text comes back");
}
