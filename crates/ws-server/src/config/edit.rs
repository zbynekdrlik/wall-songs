//! A changed configuration in the text of `config.toml`. People write that file, with remarks for
//! each other, so only what changes is replaced and all the rest stays byte for byte. A value
//! that goes away leaves the remarks around it. A list is one value: when it changes, the remarks
//! inside it go.

use super::Config;
use serde_json::Value;
use std::ops::Range;
use toml_edit::{Document, Item, Table, Value as Written};

/// There are many ways to write the same thing, and not all of them are known here.
const ELSEWHERE: &str = "config.toml is written in a way that can only be changed there";

/// The text that says `after`, with as much of `text` as possible.
pub fn apply(text: &str, after: &Config) -> Result<String, String> {
    let (before, wanted) = (json(&Config::parse(text)?)?, json(after)?);
    let mut changed = text.to_string();
    for (key, new) in wanted.as_object().into_iter().flatten() {
        let old = &before[key];
        match new {
            _ if old == new => {}
            Value::Object(new) => {
                for (inner, new) in new.iter().filter(|(inner, new)| &old[*inner] != *new) {
                    changed = set(&changed, Some(key), inner, new)?;
                }
            }
            new => changed = set(&changed, None, key, new)?,
        }
    }
    // What the file says now is what counts.
    if Config::parse(&changed)? != *after {
        return Err(ELSEWHERE.into());
    }
    Ok(changed)
}

fn json(config: &Config) -> Result<Value, String> {
    serde_json::to_value(config).map_err(|e| e.to_string())
}

/// A part of the text and what takes its place.
type Edit = (Range<usize>, String);

/// Sets one key, at the top or in a table; `null` takes it away.
fn set(text: &str, table: Option<&str>, key: &str, value: &Value) -> Result<String, String> {
    let new = match value {
        Value::Null => None,
        // Whole, as it would stand behind the `=`.
        value => Some(
            toml::Value::try_from(value)
                .map_err(|e| e.to_string())?
                .to_string(),
        ),
    };
    set_written(text, table, key, new)?.ok_or(ELSEWHERE.into())
}

/// The same with a value as it stands behind the `=`. `None` when the text is written in a way
/// that is not known here.
pub fn set_written(
    text: &str,
    table: Option<&str>,
    key: &str,
    new: Option<String>,
) -> Result<Option<String>, String> {
    let document = Document::parse(text).map_err(|e| e.to_string())?;
    let top = document.as_table();
    let edits = match table {
        None => in_lines(text, top, "", key, new),
        Some(name) => match (top.get(name), new) {
            (Some(Item::Table(table)), new) => in_lines(text, table, name, key, new),
            (Some(Item::Value(table)), new) => in_braces(text, table, key, new).map(|e| vec![e]),
            (None, Some(new)) => Some(vec![at_the_end(text, name, key, &new)]),
            _ => None,
        },
    };
    Ok(edits.map(|edits| splice(text, edits)))
}

/// In a table with a line for each key, or at the top of the file.
fn in_lines(
    text: &str,
    table: &Table,
    name: &str,
    key: &str,
    new: Option<String>,
) -> Option<Vec<Edit>> {
    match (table.get(key), new) {
        (Some(item), Some(new)) => Some(vec![(item.as_value()?.span()?, new)]),
        (Some(_), None) => {
            let mut cuts = Vec::new();
            cut(text, table, key, &mut cuts)?;
            Some(cuts)
        }
        (None, Some(new)) => {
            let line_end = line_end(text);
            let ends = table.iter().filter_map(|(_, item)| item.as_value()?.span());
            let last = ends.map(|value| value.end).max();
            // `name.key = value` belongs to its table without a header.
            let prefix = match table.is_dotted() {
                true => format!("{name}."),
                false => String::new(),
            };
            let line = format!("{prefix}{key} = {new}");
            Some(vec![match last.or(table.span().map(|header| header.end)) {
                Some(last) if last > 0 => {
                    let at = last + rest_of_line(&text[last..]).len();
                    (at..at, format!("{line_end}{line}"))
                }
                // Before the first table; a mark of the encoding stays the first thing.
                _ => {
                    let at = text.len() - text.trim_start_matches('\u{feff}').len();
                    (at..at, format!("{line}{line_end}"))
                }
            }])
        }
        (None, None) => None,
    }
}

/// `table = { key = value }`.
fn in_braces(text: &str, table: &Written, key: &str, new: Option<String>) -> Option<Edit> {
    let old = table.as_inline_table()?.get(key);
    if let (Some(old), Some(new)) = (old, &new) {
        return Some((old.span()?, new.clone()));
    }
    let span = table.span()?;
    let mut table: Written = text[span.clone()].parse().ok()?;
    let keys = table.as_inline_table_mut()?;
    match new {
        Some(new) => drop(keys.insert(key, new.parse().ok()?)),
        None => {
            // The space before the end of the table stays there.
            let space = keys.iter().last()?.1.decor().suffix().cloned();
            keys.remove(key);
            if let (Some((_, last)), Some(space)) = (keys.iter_mut().last(), space) {
                last.decor_mut().set_suffix(space);
            }
        }
    }
    Some((span, table.to_string()))
}

fn at_the_end(text: &str, name: &str, key: &str, new: &str) -> Edit {
    let line_end = line_end(text);
    let before = match text {
        "" => String::new(),
        text if text.ends_with('\n') => line_end.into(),
        _ => line_end.repeat(2),
    };
    let table = format!("{before}[{name}]{line_end}{key} = {new}{line_end}");
    (text.len()..text.len(), table)
}

/// Everything that belongs to a key: its value, or its table with all that is in it.
fn cut(text: &str, table: &Table, key: &str, cuts: &mut Vec<Edit>) -> Option<()> {
    match table.get(key)? {
        Item::Value(value) => {
            cuts.push(without(
                text,
                table.key(key)?.span()?.start..value.span()?.end,
            ));
        }
        Item::Table(inner) => {
            if !inner.is_dotted() {
                cuts.push(without(text, inner.span()?));
            }
            for (key, _) in inner {
                cut(text, inner, key, cuts)?;
            }
        }
        _ => return None,
    }
    Some(())
}

/// The lines without this; a remark behind it stays, alone on its line.
fn without(text: &str, part: Range<usize>) -> Edit {
    let start = text[..part.start].rfind('\n').map_or(0, |end| end + 1);
    let rest = rest_of_line(&text[part.end..]);
    let end = part.end
        + match rest.trim_start() {
            "" => text[part.end..]
                .find('\n')
                .map_or(rest.len(), |end| end + 1),
            remark => rest.len() - remark.len(),
        };
    (start..end, String::new())
}

/// Without the end of the line itself.
fn rest_of_line(text: &str) -> &str {
    let line = text.split('\n').next().unwrap_or_default();
    line.strip_suffix('\r').unwrap_or(line)
}

/// As the file has it: Windows writes another one than Linux.
fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn splice(text: &str, mut edits: Vec<Edit>) -> String {
    let mut done = text.to_string();
    // From the end, so that the places before stay what they are.
    edits.sort_by_key(|(part, _)| std::cmp::Reverse(part.start));
    for (part, new) in edits {
        done.replace_range(part, &new);
    }
    done
}

#[cfg(test)]
mod tests;
