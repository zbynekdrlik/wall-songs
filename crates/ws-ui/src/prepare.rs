//! The pages for preparation: `/prepare` with all songs, `/prepare/<number>` with the phrases of
//! one song, a film of a phrase and its timeline, and the backgrounds of the song. Here is what they know and count; what they
//! look like, and the finger on them, is in `browser::prepare`.

pub mod film;
pub mod loops;
pub mod songs;
pub mod takes;
pub mod timeline;
pub mod words;
pub mod work;

/// Which song a path is about: `Some(None)` is the list of all, `None` another page.
pub fn song_of(path: &str) -> Option<Option<u16>> {
    let rest = path.strip_prefix("/prepare")?;
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        return Some(None);
    }
    Some(rest.strip_prefix('/')?.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_says_which_song_it_is() {
        for path in ["/", "/live", "/prepared"] {
            assert_eq!(song_of(path), None, "{path}");
        }
        for path in ["/prepare", "/prepare/", "/prepare/x", "/prepare/70000"] {
            assert_eq!(song_of(path), Some(None), "{path}");
        }
        for path in ["/prepare/54", "/prepare/054/"] {
            assert_eq!(song_of(path), Some(Some(54)), "{path}");
        }
    }
}
