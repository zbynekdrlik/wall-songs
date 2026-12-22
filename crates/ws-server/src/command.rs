//! What the command line asks for.

use crate::clip::Clip;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Draw, send and serve the page until it is stopped.
    Serve,
    Version,
    /// One picture of the show into a PNG file.
    Still {
        at: f64,
        out: PathBuf,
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
wall-songs still --at SECONDS --out FILE.png [--root DIR]
wall-songs clip (--phrase NUMBER | --second NUMBER | --from SECONDS --to SECONDS)
                --out (FOLDER | -) [--song FILE] [--fps NUMBER] [--width PIXELS] [--root DIR]
wall-songs --version";

pub fn parse(arguments: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut arguments = arguments.peekable();
    if arguments.next_if(|a| a == "clip").is_some() {
        return Clip::parse(arguments);
    }
    let still = arguments.next_if(|a| a == "still").is_some();
    let (mut at, mut out, mut root, mut version) = (None, None, None, false);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            let missing = || format!("{argument} needs a value");
            arguments.next().ok_or_else(missing)
        };
        match argument.as_str() {
            "--version" if !still => version = true,
            "--root" => root = Some(PathBuf::from(value()?)),
            "--out" if still => out = Some(PathBuf::from(value()?)),
            "--at" if still => {
                let text = value()?;
                let seconds = text.parse::<f64>().ok().filter(|s| s.is_finite());
                at = Some(seconds.ok_or(format!("--at {text}: not a number of seconds"))?);
            }
            _ => return Err(format!("unknown argument {argument}")),
        }
    }
    let command = match (still, version) {
        (true, _) => Command::Still {
            at: at.ok_or("still needs --at SECONDS")?,
            out: out.ok_or("still needs --out FILE.png")?,
        },
        (false, true) => Command::Version,
        (false, false) => Command::Serve,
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
        };
        assert_eq!(read("still --at 2.5 --out a.png").unwrap().command, still);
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
        ] {
            let error = read(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }
}
