//! How the small programs beside the service begin: `NAME [--root DIR]` and `NAME --version`.

use crate::default_root;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq)]
enum Asked {
    Work(PathBuf),
    Version,
}

/// `None` when it is not known what is asked.
fn asked(arguments: &[&str]) -> Option<Asked> {
    Some(match arguments {
        [] => Asked::Work(default_root()),
        ["--root", root] => Asked::Work(root.into()),
        ["--version"] => Asked::Version,
        _ => return None,
    })
}

/// The whole program. `work` gets the root folder and says why it ended.
pub fn main(name: &str, work: impl FnOnce(&Path) -> Result<(), String>) -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match asked(&words) {
        Some(Asked::Work(root)) => work(&root),
        Some(Asked::Version) => writeln!(std::io::stdout(), "{VERSION}").map_err(|e| e.to_string()),
        None => {
            eprintln!("{name} [--root DIR]\n{name} --version");
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Holds the file until it is dropped or the program `name` ends; `Err` while another one has it.
pub fn alone(name: &str, path: &Path) -> Result<File, String> {
    // Somebody else may have started it once, and then the file is theirs: reading is enough.
    let file = File::create(path).or_else(|e| File::open(path).map_err(|_| e));
    let file = file.map_err(|e| format!("{}: {e}", path.display()))?;
    file.try_lock().map_err(|e| {
        let path = path.display();
        format!("{name} is running already, or {path} cannot be locked: {e}")
    })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_arguments_it_works_in_the_usual_folder() {
        assert_eq!(asked(&[]), Some(Asked::Work(default_root())));
        let root = asked(&["--root", "/x"]);
        assert_eq!(root, Some(Asked::Work("/x".into())));
        assert_eq!(asked(&["--version"]), Some(Asked::Version));
        assert_eq!((asked(&["--root"]), asked(&["x"])), (None, None));
    }

    #[test]
    fn what_it_does_not_know_is_no_work() {
        // The arguments of this test are none of them.
        let code = main("x", |_| panic!("it works"));
        assert_eq!(code, ExitCode::from(2));
    }

    #[test]
    fn only_one_can_have_the_file() {
        let path = std::env::temp_dir().join(format!("ws-alone-{}", std::process::id()));
        let first = alone("x", &path).unwrap();
        let second = alone("x", &path).unwrap_err();
        assert!(second.contains("x is running already"), "{second}");
        drop(first);
        assert!(alone("x", &path).is_ok(), "the first one has ended");
        let mut rights = std::fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&path, rights.clone()).unwrap();
        let theirs = alone("x", &path).expect("a file of somebody else");
        assert!(alone("x", &path).is_err());
        drop(theirs);
        #[expect(
            clippy::permissions_set_readonly_false,
            reason = "it is deleted at once"
        )]
        rights.set_readonly(false);
        std::fs::set_permissions(&path, rights).unwrap();
        std::fs::remove_file(&path).unwrap();
        let nowhere = alone("x", &path.join("file")).unwrap_err();
        assert!(
            nowhere.starts_with(&path.display().to_string()),
            "{nowhere}"
        );
    }
}
