//! What the command line asks for.

use crate::clip::Clip;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Draw, send and serve the page until it is stopped.
    Serve,
    Version,
    /// The same as `Serve`, but the notes come from a file instead of the MIDI port, and the
    /// sound from another one.
    Replay {
        notes: PathBuf,
        sound: Option<PathBuf>,
    },
    /// Finds the lines of the question on the standard input in a recording ([`crate::sung`]).
    Words,
    /// The names of the MIDI inputs of this computer.
    Ports,
    /// Keeps the token of Cloudflare that stands on the standard input.
    CloudflareToken,
    /// The same with the key of the AI.
    AiKey,
    /// One picture into a PNG file: of the song that plays by itself, or of a file with notes.
    Still {
        at: f64,
        out: PathBuf,
        notes: Option<PathBuf>,
        sound: Option<PathBuf>,
    },
    /// A phrase or a stretch of a song as pictures.
    Clip(Clip),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Arguments {
    pub command: Command,
    pub root: Option<PathBuf>,
}

pub const USAGE: &str = "wall-songs [--root DIR]
wall-songs replay NOTES.txt [--sound SOUND.wav] [--root DIR]
wall-songs still --at SECONDS --out FILE.png [--notes NOTES.txt] [--sound SOUND.wav] [--root DIR]
wall-songs clip (--phrase NUMBER | --second NUMBER | --from SECONDS --to SECONDS)
                --out (FOLDER | -) [--song FILE] [--notes NOTES.txt] [--sound SOUND.wav]
                [--fps NUMBER] [--width PIXELS] [--root DIR]
wall-songs words < QUESTION.json
wall-songs ports
wall-songs cloudflare-token [--root DIR] < TOKEN.txt
wall-songs ai-key [--root DIR] < KEY.txt
wall-songs --version";

pub fn parse(arguments: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut arguments = arguments.peekable();
    if arguments.next_if(|a| a == "clip").is_some() {
        return Clip::parse(arguments);
    }
    let words = [
        "still",
        "replay",
        "words",
        "ports",
        "cloudflare-token",
        "ai-key",
    ];
    let word = arguments.next_if(|a| words.contains(&a.as_str()));
    let word = word.as_deref();
    let still = word == Some("still");
    let (mut at, mut out, mut notes, mut sound, mut root) = (None, None, None, None, None);
    let mut version = false;
    while let Some(argument) = arguments.next() {
        let mut value = || {
            let missing = || format!("{argument} needs a value");
            arguments.next().ok_or_else(missing)
        };
        match argument.as_str() {
            "--version" if word.is_none() => version = true,
            "--root" => root = Some(PathBuf::from(value()?)),
            "--out" if still => out = Some(PathBuf::from(value()?)),
            "--notes" if still => notes = Some(PathBuf::from(value()?)),
            "--sound" if still || word == Some("replay") => sound = Some(PathBuf::from(value()?)),
            "--at" if still => {
                let text = value()?;
                let seconds = text.parse::<f64>().ok().filter(|s| s.is_finite());
                at = Some(seconds.ok_or(format!("--at {text}: not a number of seconds"))?);
            }
            file if word == Some("replay") && notes.is_none() && !file.starts_with('-') => {
                notes = Some(PathBuf::from(file));
            }
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    let command = match word {
        Some("still") => Command::Still {
            at: at.ok_or("still needs --at SECONDS")?,
            out: out.ok_or("still needs --out FILE.png")?,
            notes,
            sound,
        },
        Some("replay") => Command::Replay {
            notes: notes.ok_or("replay needs a file with notes")?,
            sound,
        },
        Some("words") => Command::Words,
        Some("cloudflare-token") => Command::CloudflareToken,
        Some("ai-key") => Command::AiKey,
        Some(_) => Command::Ports,
        None if version => Command::Version,
        None => Command::Serve,
    };
    Ok(Arguments { command, root })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Arguments, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn without_arguments_it_serves() {
        let serve = |root: Option<&str>| Arguments {
            command: Command::Serve,
            root: root.map(PathBuf::from),
        };
        assert_eq!(read(""), Ok(serve(None)));
        assert_eq!(read("--root /x"), Ok(serve(Some("/x"))));
        assert_eq!(read("--version").unwrap().command, Command::Version);
    }

    #[test]
    fn a_still_needs_a_time_and_a_file() {
        let still = Command::Still {
            at: 2.5,
            out: "a.png".into(),
            notes: None,
            sound: None,
        };
        assert_eq!(read("still --at 2.5 --out a.png").unwrap().command, still);
        let of_notes = Command::Still {
            at: 1.0,
            out: "a.png".into(),
            notes: Some("n.txt".into()),
            sound: Some("s.wav".into()),
        };
        let line = "still --notes n.txt --at 1 --sound s.wav --out a.png";
        assert_eq!(read(line).unwrap().command, of_notes);
        for (line, reason) in [
            ("still --out a.png", "--at"),
            ("still --at 1", "--out"),
            ("still --at soon --out a.png", "soon"),
            ("still --at inf --out a.png", "inf"),
            ("still --out", "needs a value"),
            ("--at 1", "unknown argument --at"),
            ("--out a.png", "unknown argument --out"),
            ("still --version", "unknown argument --version"),
            ("serve", "unknown argument serve"),
            ("--notes n.txt", "unknown argument --notes"),
            ("--sound s.wav", "unknown argument --sound"),
            ("ports --sound s.wav", "unknown argument --sound"),
        ] {
            let error = read(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }

    #[test]
    fn a_replay_needs_its_file() {
        let replay = Command::Replay {
            notes: "n.txt".into(),
            sound: None,
        };
        assert_eq!(read("replay n.txt").unwrap().command, replay);
        let with_sound = Command::Replay {
            notes: "n.txt".into(),
            sound: Some("s.wav".into()),
        };
        let line = "replay n.txt --sound s.wav";
        assert_eq!(read(line).unwrap().command, with_sound);
        let elsewhere = read("replay --root /x n.txt").unwrap();
        assert_eq!(elsewhere.command, replay);
        assert_eq!(elsewhere.root, Some("/x".into()));
        for (line, reason) in [
            ("replay", "needs a file"),
            ("replay n.txt m.txt", "unknown argument m.txt"),
            ("replay --loop", "unknown argument --loop"),
            ("replay n.txt --sound", "needs a value"),
            ("replay --version", "unknown argument --version"),
            ("n.txt", "unknown argument n.txt"),
        ] {
            let error = read(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }

    #[test]
    fn a_secret_is_never_an_argument() {
        for (word, command) in [
            ("cloudflare-token", Command::CloudflareToken),
            ("ai-key", Command::AiKey),
        ] {
            let kept = read(&format!("{word} --root /x")).unwrap();
            assert_eq!(kept.command, command);
            assert_eq!(kept.root, Some("/x".into()));
            assert!(read(&format!("{word} abc")).is_err());
            assert!(read(&format!("{word} --token abc")).is_err());
        }
    }

    #[test]
    fn what_needs_no_arguments_takes_none() {
        assert_eq!(read("ports").unwrap().command, Command::Ports);
        assert!(read("ports x").unwrap_err().contains("argument x"));
        assert_eq!(read("words").unwrap().command, Command::Words);
        assert!(read("words x").unwrap_err().contains("argument x"));
    }
}
