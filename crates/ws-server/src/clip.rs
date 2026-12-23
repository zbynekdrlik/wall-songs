//! `wall-songs clip`: a phrase or a stretch of a song as pictures, so that its motion can be
//! looked at without the wall. They are drawn by the code that draws the stream, as they look on
//! a black wall.

use crate::choices::Choices;
use crate::command::Arguments;
use crate::config::Config;
use crate::cues::Want;
use crate::library::{Library, Prepared};
use crate::run::Run;
use crate::show::{phrase, place};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ws_engine::{Renderer, Still};
use ws_model::{Playing, Track};

/// As many as the five digits of a file name can count.
const MOST: f64 = 99_999.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub part: Part,
    /// Instead of the song of the configuration.
    pub song: Option<PathBuf>,
    /// The notes of a run: they lead, as Ableton does.
    pub notes: Option<PathBuf>,
    /// What the motions follow; without it a made-up drum.
    pub sound: Option<PathBuf>,
    /// Pictures a second and the width of one, instead of those of the stream.
    pub fps: Option<u32>,
    pub width: Option<u32>,
    pub out: Out,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// One phrase by its number, from its start to its end, and nothing else.
    Phrase(Track, u16),
    /// Seconds of the song as it plays by itself, or of the run of the notes, with everything
    /// that is on.
    Times { from: f64, to: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// `00001.png` and so on, in a folder with nothing else in it.
    Folder(PathBuf),
    /// One picture after another to the standard output: rows from the top, four bytes a pixel
    /// (red, green, blue, 255), nothing in between.
    Raw,
}

impl Clip {
    /// Reads what follows the word `clip`.
    pub fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Arguments, String> {
        let (mut song, mut fps, mut width, mut out, mut root) = (None, None, None, None, None);
        let (mut phrase, mut from, mut to) = (None, None, None);
        let (mut notes, mut sound) = (None, None);
        while let Some(argument) = arguments.next() {
            let mut value = || {
                let missing = || format!("{argument} needs a value");
                arguments.next().ok_or_else(missing)
            };
            match argument.as_str() {
                "--phrase" => phrase = Some((Track::Main, number(&argument, &value()?)?)),
                "--second" => phrase = Some((Track::Second, number(&argument, &value()?)?)),
                "--from" => from = Some(number::<f64>(&argument, &value()?)?),
                "--to" => to = Some(number::<f64>(&argument, &value()?)?),
                "--song" => song = Some(PathBuf::from(value()?)),
                "--notes" => notes = Some(PathBuf::from(value()?)),
                "--sound" => sound = Some(PathBuf::from(value()?)),
                "--fps" => fps = Some(number(&argument, &value()?)?),
                "--width" => width = Some(number(&argument, &value()?)?),
                "--root" => root = Some(PathBuf::from(value()?)),
                "--out" => {
                    out = Some(match value()?.as_str() {
                        "-" => Out::Raw,
                        folder => Out::Folder(folder.into()),
                    });
                }
                _ => return Err(format!("unknown argument {argument}")),
            }
        }
        let part = match (phrase, from, to) {
            (Some(_), None, None) if notes.is_some() => {
                return Err("a phrase is drawn alone: --notes needs --from and --to".into());
            }
            (Some((track, number)), None, None) => Part::Phrase(track, number),
            (None, Some(from), Some(to)) if 0.0 <= from && from < to && to.is_finite() => {
                Part::Times { from, to }
            }
            (None, Some(from), Some(to)) => {
                return Err(format!("from {from} to {to} is not a stretch of a song"));
            }
            _ => {
                let one_of = "--phrase NUMBER, --second NUMBER, or --from and --to SECONDS";
                return Err(format!("clip needs one of {one_of}"));
            }
        };
        let clip = Clip {
            part,
            song,
            notes,
            sound,
            fps,
            width,
            out: out.ok_or("clip needs --out FOLDER, or --out - for raw pictures")?,
        };
        Ok(Arguments {
            command: crate::command::Command::Clip(clip),
            root,
        })
    }

    /// The configuration with what the clip wants differently.
    pub fn adapt(&self, mut config: Config) -> Result<Config, String> {
        if let Some(song) = &self.song {
            config.song = Some(song.clone());
        }
        if let Some(fps) = self.fps {
            if !(1..=240).contains(&fps) {
                return Err(format!("--fps {fps} is not between 1 and 240"));
            }
            config.fps = fps;
        }
        if let Some(width) = self.width {
            // Even, because most video formats want it so.
            let half = f64::from(width) * f64::from(config.height) / f64::from(config.width) / 2.0;
            let height = half.round() as u32 * 2;
            if !(16..=8192).contains(&width) || !(16..=8192).contains(&height) {
                return Err(format!(
                    "a picture of {width} x {height} cannot be drawn (--width)"
                ));
            }
            (config.width, config.height) = (width, height);
        }
        Ok(config)
    }

    /// Draws the clip. Size and pictures a second are those of the configuration.
    pub fn write(
        &self,
        library: &mut Library,
        config: &Config,
        choices: Choices,
    ) -> Result<(), String> {
        let mut run = Run::read(self.notes.as_deref(), self.sound.as_deref(), choices)?;
        match &self.out {
            Out::Folder(folder) => {
                let named = |e: &dyn std::fmt::Display| format!("{}: {e}", folder.display());
                std::fs::create_dir_all(folder).map_err(|e| named(&e))?;
                // Pictures of an earlier clip would continue this one.
                let mut files = std::fs::read_dir(folder).map_err(|e| named(&e))?;
                if files.next().is_some() {
                    return Err(named(&"there is something in this folder already"));
                }
                self.draw(&mut run, library, config, |number, picture| {
                    let path = folder.join(format!("{number:05}.png"));
                    save(&picture, &path)
                })
            }
            Out::Raw => {
                let mut out = std::io::stdout().lock();
                self.draw(&mut run, library, config, |_, picture| {
                    out.write_all(&picture.rgba).map_err(|e| e.to_string())
                })?;
                out.flush().map_err(|e| e.to_string())
            }
        }
    }

    fn song(&self, library: &mut Library, want: &Want) -> Result<Arc<Prepared>, String> {
        let none = "there is no song: config.toml names none, say which with --song";
        match library.song(want).and_then(|song| song.ok_or(none.into())) {
            // As on the wall: nothing is shown until a note asks for a song that is there.
            Err(why) if self.notes.is_some() => {
                eprintln!("{why}");
                library.nothing()
            }
            song => song,
        }
    }

    /// Gives every picture with its number, from 1.
    fn draw(
        &self,
        run: &mut Run,
        library: &mut Library,
        config: &Config,
        mut each: impl FnMut(u32, Still) -> Result<(), String>,
    ) -> Result<(), String> {
        let (from, length, one) = match self.part {
            Part::Times { from, to } => (from, to - from, None),
            Part::Phrase(track, number) => {
                let song = self.song(library, &Want::Alone)?;
                let song = song.song();
                let at = place(song, track, number)?;
                let length = song.track(track)[at].seconds_alone(song.bpm);
                (0.0, length, Some((track, at)))
            }
        };
        let fps = f64::from(config.fps);
        let count = count(length * fps)?;
        if let Some(warning) = without_sound(run.quiet_from(), from, length) {
            eprintln!("{warning}");
        }
        let open = |song: &Prepared| {
            Renderer::new(&song.content, config.width, config.height).map_err(|e| e.to_string())
        };
        run.go_to(from, library)?;
        let mut song = self.song(library, run.want())?;
        let mut renderer = open(&song)?;
        for i in 0..count {
            let seconds = from + f64::from(i) / fps;
            if run.go_to(seconds, library)? {
                song = self.song(library, run.want())?;
                renderer = open(&song)?;
            }
            let scene = match one {
                None => run.scene(&song),
                Some((track, place)) => {
                    let playing = Playing::new(place, seconds);
                    phrase(&song, track, playing, run.sounds())
                }
            };
            let picture = renderer.still(&scene).map_err(|e| e.to_string())?;
            each(i + 1, picture.on_black())?;
        }
        Ok(())
    }
}

/// What to say when the sound is over at `end`, before the clip is.
fn without_sound(end: Option<f64>, from: f64, length: f64) -> Option<String> {
    let end = end.filter(|end| *end < from + length)?;
    Some(format!(
        "the sound ends after {end:.1} s, the rest of the clip has none"
    ))
}

/// How many pictures there are, at least one.
fn count(pictures: f64) -> Result<u32, String> {
    let count = pictures.round().max(1.0);
    if count > MOST {
        return Err(format!("{count} pictures are too many for one clip"));
    }
    Ok(count as u32)
}

fn number<T: std::str::FromStr>(argument: &str, text: &str) -> Result<T, String> {
    let refused = |_| format!("{argument} {text}: this number cannot be used");
    text.parse().map_err(refused)
}

fn save(picture: &Still, path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    picture
        .write_png(BufWriter::new(file))
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, parse};
    use crate::show::pulse;
    use crate::testing::{Folder, tone};
    use ws_model::{Sound, Stage};

    fn read(line: &str) -> Result<Clip, String> {
        match parse(line.split_whitespace().map(String::from))?.command {
            Command::Clip(clip) => Ok(clip),
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn a_sound_that_ends_before_the_clip_is_told() {
        let told = |end| without_sound(end, 2.0, 3.0);
        assert!(told(Some(4.9)).unwrap().contains("after 4.9 s"));
        assert_eq!(told(Some(5.0)), None);
        assert_eq!(told(None), None, "there is no sound at all");
    }

    const SONG: &str = "title = \"x\"\nbpm = 120\n\
                    [[main]]\nnumber = 1\ntext = \"Radujme sa!\"\nbeats = 1\nmotion = []\n\
                    [[main]]\nnumber = 5\ntext = \"Narodil sa\"\nbeats = 2\nmotion = \"rise\"\n\
                    [[main]]\nnumber = 9\ntext = \"Radujme\"\nbeats = 4\nmotion = \"breathe\"\n\
                    [[second]]\nnumber = 5\ntext = \"Pán\"\nbeats = 3";

    /// The song 7 plays by itself; it is in deck 6, and the same phrases as song 8 in deck 7.
    fn library(folder: &Folder) -> Library {
        for (name, number) in [("song.toml", 7), ("songs/7.toml", 7), ("songs/8.toml", 8)] {
            folder.write(name, &format!("number = {number}\n{SONG}"));
        }
        folder.write("decks.toml", "6 = 7\n7 = 8");
        let song = Some(folder.0.join("song.toml"));
        let config = Config {
            song,
            ..Config::default()
        };
        Library::open(&folder.0, &config).unwrap()
    }

    /// Draws a clip of the library in this folder.
    fn draw(folder: &Folder, clip: &Clip) -> Result<(Vec<(u32, Still)>, Want), String> {
        let config = clip.adapt(Config::default())?;
        let (notes, sound) = (clip.notes.as_deref(), clip.sound.as_deref());
        let mut run = Run::read(notes, sound, Choices::default())?;
        let mut pictures = Vec::new();
        clip.draw(
            &mut run,
            &mut library(folder),
            &config,
            |number, picture| {
                pictures.push((number, picture));
                Ok(())
            },
        )?;
        Ok((pictures, run.want().clone()))
    }

    const SMALL: &str = "--fps 10 --width 160 --out -";

    /// The numbers and the pictures of a clip.
    fn pictures(part: &str) -> Vec<(u32, Still)> {
        let clip = read(&format!("clip {part} {SMALL}")).unwrap();
        // One folder for each picture: the tests run at the same time.
        let name: String = part.chars().filter(char::is_ascii_alphanumeric).collect();
        let (pictures, _) = draw(&Folder::new(&format!("clip-{name}")), &clip).unwrap();
        pictures
    }

    fn expected(stage: &Stage, sound: &Sound) -> Still {
        let name = format!("clip-expected-{:?}", std::thread::current().id());
        let folder = Folder::new(&name.replace(['(', ')'], "-"));
        let song = library(&folder).song(&Want::Alone).unwrap().unwrap();
        let mut renderer = Renderer::new(&song.content, 160, 90).unwrap();
        let picture = renderer.still(&song.content.scene(stage, sound)).unwrap();
        picture.on_black()
    }

    #[test]
    fn a_phrase_is_drawn_alone_from_its_start_to_its_end() {
        for (part, track, at, count) in [("--phrase 5", 0, 1, 10), ("--second 5", 1, 0, 15)] {
            let pictures = pictures(part);
            // Beats of half a second, ten pictures a second.
            let numbers = pictures.iter().map(|(number, _)| *number);
            assert!(numbers.eq(1..=count), "{part}: {}", pictures.len());
            for i in [0, 3, count - 1] {
                let seconds = f64::from(i) / 10.0;
                let mut stage: Stage = [None, None];
                stage[track] = Some(Playing::new(at, seconds));
                let picture = &pictures[i as usize].1;
                let expected = expected(&stage, &pulse(seconds, 120.0));
                assert!(*picture == expected, "{part}, picture {}", i + 1);
            }
        }
    }

    #[test]
    fn a_stretch_shows_everything_that_is_on() {
        let pictures = pictures("--from 0.4 --to 0.7");
        assert_eq!(pictures.len(), 3);
        // The second main phrase begins after half a second; the other track goes on.
        let stage = |main, seconds, second| {
            let playing = |phrase, seconds| Some(Playing::new(phrase, seconds));
            [playing(main, seconds), playing(0, second)]
        };
        let first = expected(&stage(0, 0.4, 0.4), &pulse(0.4, 120.0));
        let last = 0.4 + 2.0 / 10.0;
        let third = expected(&stage(1, last - 0.5, last), &pulse(last, 120.0));
        assert!(pictures[0].1 == first);
        assert!(pictures[2].1 == third);
        assert!(first != third);
    }

    #[test]
    fn a_phrase_and_a_stretch_follow_the_sound_of_a_file() {
        let folder = Folder::new("clip-sound");
        let silent = folder.write_sound("silence.wav", &tone(4.0, 4.0));
        // The phrase begins after three beats when the song plays by itself. It is two seconds
        // long, and the tone comes in its second half.
        for (part, start) in [("--phrase 9", 0.0), ("--from 1.5 --to 3.5", 1.5)] {
            let file = folder.write_sound("tone.wav", &tone(start + 1.0, start + 2.0));
            let with = |file: &Path| pictures(&format!("{part} --sound {}", file.display()));
            let (tone, silence, drum) = (with(&file), with(&silent), pictures(part));
            assert_eq!(
                (tone.len(), silence.len(), drum.len()),
                (20, 20, 20),
                "{part}"
            );
            assert!(tone[..10] == silence[..10], "{part}: before the tone");
            for i in 11..20 {
                assert!(tone[i].1 != silence[i].1, "{part}, picture {}", i + 1);
            }
            assert!(silence[0].1 != drum[0].1, "{part}: no made-up drum");
        }
        let error = {
            let clip = read(&format!("clip --phrase 9 --sound /nowhere.wav {SMALL}")).unwrap();
            let config = Config::default();
            clip.write(&mut library(&folder), &config, Choices::default())
        };
        assert!(error.unwrap_err().starts_with("/nowhere.wav: "));
    }

    #[test]
    fn a_run_of_notes_goes_from_song_to_song() {
        let folder = Folder::new("clip-notes");
        let notes = folder.write(
            "notes.txt",
            "0.15 deck 6\n0.35 main 1\n0.65 deck 7\n0.85 main 5\n",
        );
        let clip = format!(
            "clip --from 0.1 --to 1.5 --notes {} {SMALL}",
            notes.display()
        );
        let (pictures, last) = draw(&folder, &read(&clip).unwrap()).unwrap();
        let pictures: Vec<Still> = pictures.into_iter().map(|(_, picture)| picture).collect();
        assert_eq!(last, Want::Phrases(8));
        assert_eq!(pictures.len(), 14);
        let nothing = expected(&[None, None], &Sound::SILENCE);
        assert!(pictures[0] != nothing, "it plays by itself");
        assert!(
            pictures[2] == nothing,
            "the song is known, its phrase is not"
        );
        assert!(pictures[5] != nothing && pictures[13] != nothing);
        assert!(pictures[6] == nothing, "another song empties the picture");
    }

    #[test]
    fn a_run_shows_nothing_where_the_wall_shows_nothing() {
        let folder = Folder::new("clip-song");
        folder.write("songs/a.toml", "number = 7\ntitle = \"x\"\nbpm = 60");
        folder.write("decks.toml", "6 = 7");
        let mut library = Library::open(&folder.0, &Config::default()).unwrap();
        let clip = |line: &str| read(&format!("clip --from 0 --to 1 --out a {line}")).unwrap();
        let number = |song: Arc<Prepared>| song.song().number;
        let run = clip("--notes n.txt");
        for (want, expected) in [
            (Want::Alone, 0),
            (Want::Unknown, 0),
            (Want::Deck(7), 0),
            (Want::Phrases(7), 7),
        ] {
            assert_eq!(number(run.song(&mut library, &want).unwrap()), expected);
        }
        let error = clip("").song(&mut library, &Want::Alone).err();
        assert!(error.unwrap().contains("--song"));
    }

    #[test]
    fn the_command_line_says_what_where_and_how() {
        let clip = read(
            "clip --second 12 --song a.toml --fps 25 --width 640 --out - --from 1 --to 2 --root /x",
        );
        assert!(clip.unwrap_err().contains("one of"));
        let line = "clip --second 12 --song a.toml --fps 25 --width 640 --out - --root /x \
                    --sound s.wav";
        let clip = Clip {
            part: Part::Phrase(Track::Second, 12),
            song: Some("a.toml".into()),
            notes: None,
            sound: Some("s.wav".into()),
            fps: Some(25),
            width: Some(640),
            out: Out::Raw,
        };
        assert_eq!(read(line).unwrap(), clip);
        let root = parse(line.split_whitespace().map(String::from));
        assert_eq!(root.unwrap().root, Some("/x".into()));
        let clip = read("clip --from 0 --to 2.5 --out a --notes n.txt").unwrap();
        assert_eq!((clip.notes, clip.sound), (Some("n.txt".into()), None));
        let clip = read("clip --from 0 --to 2.5 --out pictures").unwrap();
        assert_eq!(clip.part, Part::Times { from: 0.0, to: 2.5 });
        assert_eq!(clip.out, Out::Folder("pictures".into()));
        assert_eq!((clip.song, clip.fps, clip.width), (None, None, None));
        for (line, reason) in [
            ("clip --out a", "clip needs one of"),
            ("clip --from 1 --out a", "clip needs one of"),
            ("clip --phrase 1", "--out"),
            ("clip --phrase x --out a", "--phrase x"),
            ("clip --phrase", "needs a value"),
            ("clip --from 2 --to 2 --out a", "from 2 to 2"),
            ("clip --from -1 --to 2 --out a", "from -1 to 2"),
            ("clip --from 1 --to inf --out a", "from 1 to inf"),
            ("clip --from nan --to 2 --out a", "from NaN to 2"),
            ("clip --at 1", "unknown argument --at"),
            ("clip --phrase 1 --notes n.txt --out a", "--from and --to"),
            ("clip --sound", "needs a value"),
        ] {
            let error = read(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }

    #[test]
    fn the_clip_takes_from_the_configuration_what_it_does_not_say_itself() {
        let config = || Config {
            song: Some("/config.toml".into()),
            ..Config::default()
        };
        let adapt = |line: &str| {
            let clip = read(&format!("clip --phrase 1 --out a {line}")).unwrap();
            clip.adapt(config())
        };
        assert_eq!(adapt(""), Ok(config()));
        let all = adapt("--song b.toml --fps 240 --width 854").unwrap();
        assert_eq!(all.song, Some("b.toml".into()));
        // 480.375 rows.
        assert_eq!((all.fps, all.width, all.height), (240, 854, 480));
        assert_eq!(adapt("--width 8192").unwrap().height, 4608);
        assert_eq!(adapt("--width 29").unwrap().height, 16);
        for (line, reason) in [
            ("--fps 0", "--fps 0"),
            ("--fps 241", "--fps 241"),
            ("--width 8193", "8193 x 4608"),
            ("--width 26", "26 x 14"),
        ] {
            let error = adapt(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }

    #[test]
    fn a_clip_has_as_many_pictures_as_a_file_name_can_count() {
        assert_eq!([count(0.0), count(2.4), count(2.6)], [Ok(1), Ok(2), Ok(3)]);
        assert_eq!(count(99_999.0), Ok(99_999));
        assert!(count(100_000.0).unwrap_err().contains("100000"));
    }

    #[test]
    fn what_cannot_be_drawn_is_refused_before_the_first_picture() {
        let refused = |part: &str| {
            let clip = read(&format!("clip {part} {SMALL}")).unwrap();
            let done = draw(&Folder::new("clip-refused"), &clip);
            done.map(|(pictures, _)| pictures.len()).unwrap_err()
        };
        assert_eq!(refused("--phrase 2"), "song 7 has no main phrase 2");
        assert_eq!(refused("--second 1"), "song 7 has no second phrase 1");
        let error = refused("--from 0 --to 10000");
        assert!(error.starts_with("100000 pictures"), "{error}");
    }
}
