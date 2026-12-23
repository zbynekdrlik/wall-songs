//! A list of texts in `config.toml`, such as addresses, that somebody changed in a form. People
//! write what each of them is for behind it or above it, so every one keeps its remarks.

use super::{line_end, rest_of_line};
use toml_edit::{Array, Value};

/// One text of the list with what is written around it.
struct Entry {
    /// The space and the remarks on the lines before it.
    above: String,
    /// As it is written, in its quotes.
    value: String,
    /// The rest of its line, after the comma.
    behind: String,
}

/// The list `old` with the texts of `new`, both as they are written. `None` when one of them is
/// something else.
pub fn written(old: &str, new: &str) -> Option<String> {
    let line_end = line_end(old);
    let (old, new): (Value, Value) = (old.parse().ok()?, new.parse().ok()?);
    let (old, new) = (old.as_array()?, new.as_array()?);
    let (before, after) = (texts(old)?, texts(new)?);
    let trailing_comma = old.trailing_comma();

    // From the end, so that the places before stay what they are.
    let (mut entries, mut tail) = split(old);
    let (mut old_end, mut new_end) = (before.len(), after.len());
    let start = [None];
    let stays = kept(&before, &after);
    let stays = start.into_iter().chain(stays.into_iter().map(Some)).rev();
    for stays in stays {
        // What is between two that stay takes the places that are there, one for one.
        let (old, new) = stays.map_or((0, 0), |(old, new)| (old + 1, new + 1));
        let both = (old_end - old).min(new_end - new);
        for (entry, text) in entries[old..].iter_mut().zip(&after[new..new + both]) {
            entry.value = quoted(text);
        }
        for place in (old + both..old_end).rev() {
            remove(&mut entries, &mut tail, place);
        }
        for (more, text) in after[new + both..new_end].iter().enumerate() {
            insert(&mut entries, old + both + more, quoted(text), line_end);
        }
        // The one that stays is before them.
        (old_end, new_end) = stays.unwrap_or_default();
    }
    Some(join(&entries, &tail, trailing_comma, line_end))
}

/// The places in both lists of the texts that stay: as many as can keep their order.
fn kept(before: &[&str], after: &[&str]) -> Vec<(usize, usize)> {
    // How many can stay from these two places on.
    let mut most = vec![vec![0; after.len() + 1]; before.len() + 1];
    for (i, old) in before.iter().enumerate().rev() {
        for (j, new) in after.iter().enumerate().rev() {
            most[i][j] = match old == new {
                true => most[i + 1][j + 1] + 1,
                false => most[i + 1][j].max(most[i][j + 1]),
            };
        }
    }
    let (mut i, mut j, mut kept) = (0, 0, Vec::new());
    while i < before.len() && j < after.len() {
        if before[i] == after[j] {
            kept.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if most[i + 1][j] == most[i][j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    kept
}

fn texts(list: &Array) -> Option<Vec<&str>> {
    list.iter().map(Value::as_str).collect()
}

fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn bare(value: &Value) -> String {
    let mut value = value.clone();
    value.decor_mut().clear();
    value.to_string()
}

/// The entries and what stands after the last one.
fn split(list: &Array) -> (Vec<Entry>, String) {
    let mut entries: Vec<Entry> = Vec::new();
    // What stands between two of them, without the comma.
    let mut gap = String::new();
    for value in list {
        let (before, after) = (value.decor().prefix(), value.decor().suffix());
        let text = |space: Option<&toml_edit::RawString>| {
            let space = space.and_then(|space| space.as_str());
            space.unwrap_or_default().to_string()
        };
        gap += &text(before);
        let above = rest_goes_to(entries.last_mut(), gap);
        entries.push(Entry {
            above,
            value: bare(value),
            behind: String::new(),
        });
        gap = text(after);
    }
    gap += list.trailing().as_str().unwrap_or_default();
    let tail = rest_goes_to(entries.last_mut(), gap);
    (entries, tail)
}

/// The rest of a line belongs to the entry on it. Returns what is left.
fn rest_goes_to(entry: Option<&mut Entry>, gap: String) -> String {
    match entry {
        Some(entry) if gap.contains('\n') => {
            entry.behind = rest_of_line(&gap).to_string();
            gap[entry.behind.len()..].to_string()
        }
        _ => gap,
    }
}

fn join(entries: &[Entry], tail: &str, trailing_comma: bool, line_end: &str) -> String {
    let mut text = String::from("[");
    // A remark goes on to the end of its line, so nothing else may come behind it there.
    let mut remark = false;
    let mut put = |part: &str, is_value: bool| {
        if remark && !part.starts_with(['\r', '\n']) {
            text.push_str(line_end);
        }
        text.push_str(part);
        let last_line = part.rsplit('\n').next().unwrap_or_default();
        remark = !is_value && last_line.contains('#');
    };
    for (i, entry) in entries.iter().enumerate() {
        put(&entry.above, false);
        let comma = trailing_comma || i + 1 < entries.len();
        put(
            &format!("{}{}", entry.value, if comma { "," } else { "" }),
            true,
        );
        put(&entry.behind, false);
    }
    put(tail, false);
    put("]", true);
    text
}

/// Takes one out; its remarks stay.
fn remove(entries: &mut Vec<Entry>, tail: &mut String, place: usize) {
    let gone = entries.remove(place);
    let left = gone.above.clone() + gone.behind.trim_start();
    match entries.get_mut(place) {
        next if left.contains('#') => next
            .map_or(tail, |next| &mut next.above)
            .insert_str(0, &left),
        // The next one takes over the place, at the start of the list or of a line.
        Some(next) if !next.above.contains('#') => next.above = gone.above,
        _ => {}
    }
}

/// Puts one in, on a line of its own when the last one has one.
fn insert(entries: &mut Vec<Entry>, place: usize, value: String, line_end: &str) {
    let last = entries.last().map_or("", |last| last.above.as_str());
    let mut above = match last.rfind('\n') {
        Some(at) => format!("{line_end}{}", &last[at + 1..]),
        None => " ".into(),
    };
    if place == 0 {
        match entries.first_mut() {
            None => above.clear(),
            // What stands behind the bracket stays there.
            Some(first) => {
                let line = match first.above.contains('\n') {
                    true => rest_of_line(&first.above).len(),
                    false => first.above.len(),
                };
                let rest = first.above.split_off(line);
                let bracket = std::mem::take(&mut first.above);
                (first.above, above) = match rest.is_empty() {
                    true => (above, bracket),
                    false => (rest, bracket + &above),
                };
            }
        }
    }
    let behind = String::new();
    entries.insert(
        place,
        Entry {
            above,
            value,
            behind,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list with these texts instead; the same with the ends of lines of Windows.
    fn becomes(old: &str, new: &[&str]) -> String {
        let new = toml::Value::from(new.to_vec()).to_string();
        let done = written(old, &new).unwrap();
        let windows = |text: &str| text.replace('\n', "\r\n");
        assert_eq!(written(&windows(old), &new).unwrap(), windows(&done));
        // What a remark swallowed would be missing.
        let list: Value = done.parse().unwrap_or_else(|e| panic!("{done}: {e}"));
        let wanted: Value = new.parse().unwrap();
        assert_eq!(
            texts(list.as_array().unwrap()),
            texts(wanted.as_array().unwrap()),
            "{done}"
        );
        done
    }

    const LINES: &str = "\
[ # the networks
  \"a\", # control
  # The one of the sound.
  'b', # Dante
  \"c\" # guests
  # and no more
]";

    #[test]
    fn a_text_is_changed_and_its_remarks_stay() {
        let done = becomes(LINES, &["a", "x", "c"]);
        assert_eq!(done, LINES.replace("'b'", "\"x\""));
        let done = becomes(LINES, &["x", "b", "y"]);
        assert_eq!(
            done,
            LINES.replace("\"a\"", "\"x\"").replace("\"c\"", "\"y\"")
        );
        assert_eq!(becomes(LINES, &["a", "b", "c"]), LINES);
        assert_eq!(becomes("[ 'a', \"b\" ]", &["a", "x"]), "[ 'a', \"x\" ]");
    }

    #[test]
    fn a_new_one_comes_where_it_belongs() {
        let done = becomes(LINES, &["a", "b", "c", "d", "e"]);
        let end = "  \"c\", # guests\n  \"d\",\n  \"e\"\n  # and no more";
        assert_eq!(
            done,
            LINES.replace("  \"c\" # guests\n  # and no more", end)
        );
        let done = becomes(LINES, &["a", "x", "b", "c"]);
        let between = "# control\n  \"x\",\n  # The one";
        assert_eq!(done, LINES.replace("# control\n  # The one", between));
        let done = becomes(LINES, &["x", "a", "b", "c"]);
        assert_eq!(done, LINES.replace("networks\n", "networks\n  \"x\",\n"));

        assert_eq!(becomes("['a']", &["a", "b"]), "['a', \"b\"]");
        assert_eq!(becomes("['a']", &["b", "a"]), "[\"b\", 'a']");
        assert_eq!(becomes("[ 'a', ]", &["b", "a"]), "[ \"b\", 'a', ]");
        assert_eq!(becomes("[]", &["a", "b"]), "[\"a\", \"b\"]");
        assert_eq!(becomes("[ # none\n]", &["a"]), "[\"a\" # none\n]");
        // Nothing may come behind a remark.
        let done = becomes("['a', 'b' # x\n]", &["a", "b", "c"]);
        assert_eq!(done, "['a', 'b', # x\n \"c\"\n]");
    }

    #[test]
    fn what_goes_away_leaves_its_remarks() {
        let done = becomes(LINES, &["a", "c"]);
        assert_eq!(done, LINES.replace("'b', # Dante", "# Dante"));
        let done = becomes(LINES, &["a", "b"]);
        let end = LINES.replace("\"c\" # guests", "# guests");
        assert_eq!(done, end.replace("'b',", "'b'"));
        let done = becomes("[\n  'a',\n  'b',\n  # c\n  'c',\n]", &["c"]);
        assert_eq!(done, "[\n  # c\n  'c',\n]");
        assert_eq!(becomes("['a', 'b', 'c']", &["b", "c"]), "['b', 'c']");
        assert_eq!(becomes("['a', 'b', 'c']", &["a"]), "['a']");
        assert_eq!(becomes("['a', 'b', 'c']", &["x", "c"]), "[\"x\", 'c']");
        assert_eq!(becomes("[\n  'a', # x\n]", &[]), "[\n  # x\n]");
        // One of two that are the same.
        assert_eq!(becomes("['a', 'a']", &["a"]), "['a']");
        assert_eq!(becomes("['a']", &["a", "a"]), "['a', \"a\"]");
    }

    #[test]
    fn nothing_comes_behind_a_remark() {
        // The end of the list, and the start with the others on one line.
        let old = "[ 'a', # x\n  'b' ]";
        assert_eq!(becomes(old, &["a"]), "[ 'a' # x\n ]");
        assert_eq!(becomes(old, &[]), "[ # x \n]");
        let old = "[ # x\n 'a', 'b'\n]";
        assert_eq!(
            becomes(old, &["c", "a", "b"]),
            "[ # x \n\"c\",\n 'a', 'b'\n]"
        );
        let old = "['a', # x\n 'b', 'c#d', 'e']";
        assert_eq!(becomes(old, &["a", "c#d", "e"]), "['a', # x\n 'c#d', 'e']");
    }

    #[test]
    fn a_remark_stays_with_its_text_when_others_come_and_go() {
        let old = "[\n  'a', # A\n  'b', # B\n  'c', # C\n  'd', # D\n]";
        let done = becomes(old, &["b", "c"]);
        assert_eq!(done, "[\n  # A\n  'b', # B\n  'c', # C\n  # D\n]");
        let done = becomes(old, &["b", "c", "d", "e"]);
        assert_eq!(
            done,
            "[\n  # A\n  'b', # B\n  'c', # C\n  'd', # D\n  \"e\",\n]"
        );
        // The longer part stays where it is.
        let done = becomes(old, &["d", "a", "b", "c"]);
        assert_eq!(
            done,
            old.replace("\n  'a'", "\n  \"d\",\n  'a'")
                .replace("'d', # D", "# D")
        );
        let done = becomes(old, &["b", "a", "d"]);
        assert_eq!(done, "[\n  # A\n  'b', # B\n  \"a\", # C\n  'd', # D\n]");
    }

    /// Every way to write a few texts and remarks, and every change of them.
    #[test]
    fn no_text_and_no_remark_is_ever_lost() {
        let gaps = ["", " ", " # x\n", "\n  ", " # x\n  # y\n  ", "\n# x\n"];
        let news: &[&[&str]] = &[
            &[],
            &["a"],
            &["b"],
            &["c"],
            &["a", "b"],
            &["b", "a"],
            &["a", "c"],
            &["c", "b"],
            &["c", "a", "b"],
            &["a", "c", "b"],
            &["a", "b", "c"],
            &["b", "c", "a", "d"],
        ];
        // Every number is one choice of three gaps.
        for choice in 0..gaps.len().pow(3) {
            let gap = |i: u32| gaps[choice / gaps.len().pow(i) % gaps.len()];
            let (first, second, last) = (gap(0), gap(1), gap(2));
            for old in [
                format!("[{first}'a',{second}'b'{last}]"),
                format!("[{first}'a',{second}'b',{last}]"),
                format!("[{first}'a'{second}]"),
            ] {
                for new in news {
                    let done = becomes(&old, new);
                    let remarks = |text: &str| text.matches('#').count();
                    assert_eq!(remarks(&done), remarks(&old), "{old}\n{new:?}\n{done}");
                }
            }
        }
    }

    #[test]
    fn only_lists_of_texts_are_changed_one_by_one() {
        for (old, new) in [
            ("[1]", "[\"a\"]"),
            ("['a']", "[1]"),
            ("'a'", "[]"),
            ("[]", "1"),
        ] {
            assert_eq!(written(old, new), None, "{old} {new}");
        }
    }
}
