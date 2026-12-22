//! `wall-songs clip` with the real program.

use std::path::PathBuf;
use std::process::{Command, Output};

/// A folder of its own with two songs; it is removed at the end.
struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> Root {
        let path = std::env::temp_dir().join(format!("wall-songs-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let song = |text: &str| {
            format!(
                "number = 7\ntitle = \"x\"\nbpm = 60\n\
                 [[main]]\nnumber = 4\ntext = \"{text}\"\nbeats = 1\nmotion = \"rise\""
            )
        };
        let config = "width = 320\nheight = 180\nfps = 5\nsong = \"song.toml\"";
        std::fs::write(path.join("config.toml"), config).unwrap();
        std::fs::write(path.join("song.toml"), song("Radujme sa!")).unwrap();
        std::fs::write(path.join("other.toml"), song("Pán")).unwrap();
        Root(path)
    }

    fn clip(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_wall-songs"))
            .arg("clip")
            .args(arguments)
            .args(["--root", "."])
            .current_dir(&self.0)
            .output()
            .unwrap()
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            eprintln!("{}: {e}", self.0.display());
        }
    }
}

#[test]
fn a_folder_and_the_standard_output_get_the_same_pictures() {
    let root = Root::new("clip");
    let done = root.clip(&["--phrase", "4", "--out", "new/pictures"]);
    assert!(done.status.success(), "{done:?}");
    let folder = root.0.join("new/pictures");
    let files = std::fs::read_dir(&folder).unwrap();
    let mut names: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
    names.sort();
    let numbered = [
        "00001.png",
        "00002.png",
        "00003.png",
        "00004.png",
        "00005.png",
    ];
    assert_eq!(names, numbered);

    let raw = root.clip(&["--phrase", "4", "--out", "-"]);
    assert!(raw.status.success(), "{:?}", raw.status);
    let pictures: Vec<&[u8]> = raw.stdout.chunks(320 * 180 * 4).collect();
    assert_eq!(pictures.len(), 5);
    for (name, raw) in numbered.iter().zip(&pictures) {
        let file = std::io::BufReader::new(std::fs::File::open(folder.join(name)).unwrap());
        let mut file = png::Decoder::new(file).read_info().unwrap();
        let mut picture = vec![0; file.output_buffer_size().unwrap()];
        let read = file.next_frame(&mut picture).unwrap();
        assert_eq!((read.width, read.height), (320, 180));
        assert!(picture == *raw, "{name}");
    }
    // It moves, and nothing is transparent.
    assert!(pictures[0] != pictures[1]);
    assert!(
        raw.stdout
            .iter()
            .skip(3)
            .step_by(4)
            .all(|alpha| *alpha == 255)
    );

    let again = root.clip(&["--phrase", "4", "--out", "new/pictures"]);
    assert_eq!(again.status.code(), Some(1));
    let error = String::from_utf8(again.stderr).unwrap();
    assert!(error.contains("something in this folder"), "{error}");
}

#[test]
fn another_song_and_size_can_be_named() {
    let root = Root::new("clip-other");
    let part = [
        "--from", "0.5", "--to", "0.9", "--fps", "5", "--width", "160", "--out", "-",
    ];
    let configured = root.clip(&part);
    assert!(configured.status.success(), "{:?}", configured.status);
    assert_eq!(configured.stdout.len(), 2 * 160 * 90 * 4);
    let other = root.clip(&[&part[..], &["--song", "other.toml"]].concat());
    assert!(other.status.success(), "{:?}", other.status);
    assert_eq!(other.stdout.len(), configured.stdout.len());
    assert!(other.stdout != configured.stdout);

    let missing = root.clip(&["--phrase", "5", "--out", "-"]);
    assert_eq!(missing.status.code(), Some(1));
    let error = String::from_utf8(missing.stderr).unwrap();
    assert!(error.contains("no main phrase 5"), "{error}");
    assert_eq!(root.clip(&["--phrase", "4"]).status.code(), Some(2));
}
