//! What the programs beside the service and the service tell each other, on one computer.
//!
//! `wall-songs-switch` makes the sources that the wall takes ([`wall`]). It is a program of its
//! own because it has to go on when the service ends.
//!
//! `wall-songs-ears` listens to the band. It is a program of its own because the Dante network
//! lets in programs by their whole path, and that of the service changes with every version. Values
//! cross over, and the sound of the hall only while a page listens to it ([`hall`]). Every message is
//! one datagram to the loopback address, at the number of the service's page. Nobody waits: a
//! message that nobody reads is gone, and the next one says everything again.
//!
//! The other way there are only that wish, which song is played ([`own`]), and files: `[sound]` of `config.toml`, whether wall-songs is on
//! ([`power`]) and until when the real sound of the songs is recorded ([`recording`]).

pub mod clock;
pub mod file;
pub mod hall;
mod message;
pub mod own;
pub mod power;
pub mod program;
pub mod recording;
mod settings;
pub mod wall;

pub use message::{EVERY, Message, State, Tape, VERSION};
pub use settings::{EARLIEST, SLOTS, Settings};

/// Where the configuration, the logs and everything else is unless `--root` says otherwise.
pub fn default_root() -> std::path::PathBuf {
    let base = |name: &str| std::env::var_os(name).map(std::path::PathBuf::from);
    if cfg!(windows) {
        base("ProgramData")
            .unwrap_or_else(|| r"C:\ProgramData".into())
            .join("wall-songs")
    } else {
        base("HOME")
            .unwrap_or_default()
            .join(".local/share/wall-songs")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_usual_root_is_a_directory_of_its_own() {
        let root = super::default_root();
        assert!(
            root.is_absolute() && root.ends_with("wall-songs"),
            "{root:?}"
        );
    }
}
