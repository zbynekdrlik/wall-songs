//! The list of motions of one phrase as it is written in the file. Each of them can carry changes
//! and a remark, so only what is different is written anew.

use super::number;
use toml_edit::{Array, InlineTable, Value};
use ws_model::lane::At;
use ws_model::motion::Use;

/// The motions with their places in the list before; `None` for a new one, at the end.
type Now = [(Option<usize>, Use)];

/// The list of a phrase that had no motions of its own.
pub fn inherited(old: &[Use], now: &Now) -> Result<String, String> {
    let list = old.iter().map(value).collect::<Result<Array, String>>()?;
    changed(list, old, now).map(|list| list.to_string())
}

/// `text` is the value that is there: a list, or one motion alone.
pub fn written(text: &str, old: &[Use], now: &Now) -> Result<String, String> {
    let one: Value = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let (list, alone) = match one {
        Value::Array(list) => (list, false),
        one => (Array::from_iter([one]), true),
    };
    let list = changed(list, old, now)?;
    let written = match list.get(0) {
        Some(one) if alone && list.len() == 1 => {
            let mut one = one.clone();
            one.decor_mut().clear();
            one.to_string()
        }
        _ => list.to_string(),
    };
    // Lines as Windows ends them do not come back from there.
    Ok(match text.contains("\r\n") {
        true => written.replace('\n', "\r\n"),
        false => written,
    })
}

fn changed(mut list: Array, old: &[Use], now: &Now) -> Result<Array, String> {
    // From the end, so that the places before stay what they are.
    for (place, before) in old.iter().enumerate().rev() {
        let now = now.iter().find(|(was, _)| *was == Some(place));
        match (now, list.get_mut(place)) {
            (None, _) => remove(&mut list, place),
            (Some((_, now)), Some(value)) if now != before => change(value, before, now)?,
            _ => {}
        }
    }
    for (_, new) in now.iter().filter(|(was, _)| was.is_none()) {
        push(&mut list, value(new)?);
    }
    Ok(list)
}

/// A motion as a phrase names it: only what is not usual about it.
fn value(used: &Use) -> Result<Value, String> {
    let mut table = InlineTable::new();
    table.insert("use", used.name.as_str().into());
    set_all(&mut table, &Use::of(&used.name), used);
    if used.seed != 0 {
        table.insert("seed", i64::from(used.seed).into());
    }
    if !used.without.is_empty() {
        let names = serde_json::to_value(&used.without).map_err(|e| e.to_string())?;
        let names = names.as_array().into_iter().flatten();
        let names = names.filter_map(|name| name.as_str());
        table.insert("without", Value::Array(names.collect()));
    }
    match table.len() {
        1 => Ok(used.name.as_str().into()),
        _ => Ok(table.into()),
    }
}

fn change(value: &mut Value, before: &Use, now: &Use) -> Result<(), String> {
    let Some(table) = value.as_inline_table_mut() else {
        exchange(value, self::value(now)?);
        return Ok(());
    };
    if before.name != now.name {
        put(table, "use", now.name.as_str().into(), false);
        put(table, "seed", 0.into(), true);
        put(table, "without", Array::new().into(), true);
    }
    set_all(table, before, now);
    Ok(())
}

/// What the page can change about the use of a motion.
fn set_all(table: &mut InlineTable, before: &Use, now: &Use) {
    let usual = Use::of("");
    let strength = now.strength;
    if strength != before.strength {
        put(
            table,
            "strength",
            short(strength),
            strength == usual.strength,
        );
    }
    if now.speed != before.speed {
        put(table, "speed", number(now.speed), now.speed == usual.speed);
    }
    if now.delay != before.delay {
        let (unit, delay) = match now.delay {
            At::Beat(beats) => ("beat", beats),
            At::Second(seconds) => ("second", seconds),
        };
        let there = table.get_mut("delay").and_then(Value::as_inline_table_mut);
        match there.and_then(|there| there.get_mut(unit)) {
            Some(old) if delay != 0.0 => exchange(old, number(delay)),
            _ => {
                let when = InlineTable::from_iter([(unit, number(delay))]);
                put(table, "delay", when.into(), delay == 0.0);
            }
        }
    }
}

/// Another value with the space and the remarks of the one before.
fn exchange(old: &mut Value, mut new: Value) {
    *new.decor_mut() = old.decor().clone();
    *old = new;
}

/// Writes one value. A usual one is taken out, except when a remark stands with it.
fn put(table: &mut InlineTable, key: &str, value: Value, usual: bool) {
    let name = table.key(key).and_then(|key| key.leaf_decor().prefix());
    let name = name.and_then(|space| space.as_str()).unwrap_or_default();
    let behind = table.trailing().as_str().unwrap_or_default().to_string();
    let remark = name.contains('#') || behind.contains('#');
    match table.get_mut(key) {
        Some(old) => {
            let (before, after) = around(old);
            if !usual || remark || before.contains('#') || after.contains('#') {
                return exchange(old, value);
            }
        }
        None if usual => return,
        None => {}
    }
    // The space before the end of the table stays there, and a remark with what it is about.
    let last = table.iter_mut().last();
    let space = last.and_then(|(_, last)| {
        let space = last.decor().suffix().cloned()?;
        if space.as_str().is_some_and(|space| space.contains('#')) {
            return None;
        }
        last.decor_mut().set_suffix("");
        Some(space)
    });
    if usual {
        table.remove(key);
    } else {
        table.insert(key, value);
        // So does one behind the last comma.
        if let (true, Some(mut key)) = (behind.contains('#'), table.key_mut(key)) {
            key.leaf_decor_mut().set_prefix(&behind);
            table.set_trailing(&behind[behind.trim_end().len()..]);
        }
    }
    if let (Some((_, last)), Some(space)) = (table.iter_mut().last(), space) {
        last.decor_mut().set_suffix(space);
    }
}

/// The same number with fewer digits than it would have as a longer one: 0.3 and not
/// 0.30000001192092896.
fn short(value: f32) -> Value {
    let short = value.to_string().parse();
    number(short.unwrap_or(f64::from(value)))
}

/// Takes a motion out; the remarks around it stay.
fn remove(list: &mut Array, place: usize) {
    let removed = list.remove(place);
    let (before, after) = around(&removed);
    let left = format!("{before}{after}");
    match list.get_mut(place) {
        Some(next) => {
            let (own, _) = around(next);
            // The next one takes over the place, at the start of the list or of a line.
            let space = match left.contains('#') || own.contains('#') {
                true => left + &own,
                false => before,
            };
            next.decor_mut().set_prefix(space);
        }
        None => {
            let trailing = list.trailing().as_str().unwrap_or_default();
            let space = if left.contains('#') { left } else { after };
            let space = space + trailing;
            list.set_trailing(space);
        }
    }
}

/// Puts a motion at the end, on a line of its own when the others have one.
fn push(list: &mut Array, mut value: Value) {
    let first = list.get(0).map(around);
    let mut space = match first {
        None => String::new(),
        Some((first, _)) => first.rfind('\n').map_or(" ", |at| &first[at..]).into(),
    };
    let trailing = list.trailing().as_str().unwrap_or_default().to_string();
    if trailing.contains('#') {
        // The remark behind the last one stays there.
        let line = if space.contains('\n') { &space } else { "\n" };
        space = trailing.trim_end().to_string() + line;
        list.set_trailing("\n");
    }
    value.decor_mut().set_prefix(space);
    if let Some(last) = list.iter_mut().last() {
        let (_, after) = around(last);
        if !after.contains('#') {
            last.decor_mut().set_suffix("");
            value.decor_mut().set_suffix(after);
        }
    }
    list.push_formatted(value);
}

/// The space and the remarks before and after a value.
fn around(value: &Value) -> (String, String) {
    let decor = value.decor();
    let text = |space: Option<&toml_edit::RawString>| {
        let space = space.and_then(|space| space.as_str());
        space.unwrap_or_default().to_string()
    };
    (text(decor.prefix()), text(decor.suffix()))
}
