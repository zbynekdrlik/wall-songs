//! The pages for preparation: `/prepare` with all songs, `/prepare/<number>` with the phrases of
//! one song, a film of a phrase and its timeline, and the backgrounds of the song, and
//! `/prepare/style` with the style of the event. Here is what they know and count; what they look
//! like, and the finger on them, is in `browser::prepare`.

pub mod film;
pub mod ideas;
pub mod look;
pub mod loops;
pub mod songs;
pub mod stretch;
pub mod sung;
pub mod takes;
pub mod timeline;
pub mod words;
pub mod work;

/// One of these pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Songs,
    Song(u16),
    Style,
}

/// Which of these pages a path leads to; `None` is another page.
pub fn page_of(path: &str) -> Option<Page> {
    let rest = path.strip_prefix("/prepare")?;
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        return Some(Page::Songs);
    }
    Some(match rest.strip_prefix('/')? {
        "style" => Page::Style,
        number => number.parse().map_or(Page::Songs, Page::Song),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_says_which_page_it_is() {
        for path in ["/", "/live", "/prepared"] {
            assert_eq!(page_of(path), None, "{path}");
        }
        for path in ["/prepare", "/prepare/", "/prepare/x", "/prepare/70000"] {
            assert_eq!(page_of(path), Some(Page::Songs), "{path}");
        }
        for path in ["/prepare/54", "/prepare/054/"] {
            assert_eq!(page_of(path), Some(Page::Song(54)), "{path}");
        }
        for path in ["/prepare/style", "/prepare/style/"] {
            assert_eq!(page_of(path), Some(Page::Style), "{path}");
        }
    }
}
