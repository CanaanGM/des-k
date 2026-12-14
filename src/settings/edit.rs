use super::*;
use super::parse::{keys_in_file_order, not_toml};
use super::store::{Source, path, reload};

pub(crate) enum Edit {
    Value(&'static str, toml_edit::Value),
    Combos(&'static str, Vec<Combo>),
    Digits(&'static str, Option<u8>),
    Gestures(Vec<Gesture>),
    Pair(Box<Edit>, Box<Edit>),
    At(Vec<String>, toml_edit::Value),
    Remove(Vec<String>),
}

pub(crate) fn write(edit: Edit) -> Result<(), String> {
    let path = path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DEFAULT_FILE.to_string(),
        Err(e) => return Err(format!("cannot read {} ({e})", path.display())),
    };
    let new = edit_text(&text, &edit)?;
    if let Err(e) = replace_whole_by_one_rename(&path, &new) {
        let why = format!("cannot save {} ({e})", path.display());
        warn!("settings: {why}");
        return Err(why);
    }
    reload(Source::Page).map(|_| ())
}

fn replace_whole_by_one_rename(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("toml.tmp");
    crate::ws::store::write_new(&tmp, text).and_then(|()| std::fs::rename(&tmp, path))
}

pub(crate) fn app_key_in_file(lower: &str) -> String {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    keys_in_file_order(&text, "apps").into_iter().find(|k| k.to_lowercase() == lower).unwrap_or_else(|| lower.to_string())
}

pub(crate) fn raw_at(keys: &[String]) -> Option<toml_edit::Value> {
    let text = std::fs::read_to_string(path()).ok()?;
    raw_in(&text, keys)
}

fn raw_in(text: &str, keys: &[String]) -> Option<toml_edit::Value> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let (key, tables) = keys.split_last()?;
    let table = tables.iter().try_fold(doc.as_table() as &dyn toml_edit::TableLike, |t, name| t.get(name)?.as_table_like())?;
    table.get(key)?.as_value().cloned()
}

#[cfg(test)]
pub(crate) fn raw_for_test(text: &str, keys: &[String]) -> Option<toml_edit::Value> {
    raw_in(text, keys)
}

pub(super) fn edit_text(text: &str, edit: &Edit) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| not_toml(&e.to_string(), e.message()))?;
    edit_doc(&mut doc, edit)?;
    Ok(doc.to_string())
}

fn edit_doc(doc: &mut toml_edit::DocumentMut, edit: &Edit) -> Result<(), String> {
    match edit {
        Edit::Value(name, value) => set_value(doc, name, value.clone()),
        Edit::Combos(name, list) => {
            let mut items: toml_edit::Array = list.iter().map(|c| c.to_string()).collect();
            items.fmt();
            set_value(doc, name, items.into())
        }
        Edit::Digits(name, mods) => set_value(doc, name, mods.map_or(String::new(), |m| mods_text(Some(m))).into()),
        Edit::Gestures(list) => {
            set_gestures(doc, list);
            Ok(())
        }
        Edit::Pair(a, b) => edit_doc(doc, a).and_then(|()| edit_doc(doc, b)),
        Edit::At(path, value) => set_at(doc, path, value.clone()),
        Edit::Remove(path) => {
            remove_at(doc, path);
            Ok(())
        }
    }
}

fn replace_keeping_spacing_and_comment(table: &mut dyn toml_edit::TableLike, key: &str, value: toml_edit::Value) {
    let mut value = value;
    match table.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *value.decor_mut() = old.decor().clone();
            }
            *item = toml_edit::Item::Value(value);
        }
        None => {
            table.insert(key, toml_edit::Item::Value(value));
        }
    }
}

fn set_at(doc: &mut toml_edit::DocumentMut, path: &[String], value: toml_edit::Value) -> Result<(), String> {
    let Some((key, tables)) = path.split_last() else { return Ok(()) };
    let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    for (i, name) in tables.iter().enumerate() {
        let screen_id = i > 0 && tables[i - 1] == "screens";
        let key: toml_edit::Key = if screen_id { toml_edit::Value::from(name.as_str()).to_string().trim().parse().map_err(|_| format!("bad screen id {name}"))? } else { toml_edit::Key::new(name) };
        let item = table.entry_format(&key).or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            let only_holds_tables_below = i + 1 < tables.len();
            t.set_implicit(only_holds_tables_below);
            toml_edit::Item::Table(t)
        });
        table = item.as_table_like_mut().ok_or_else(|| format!("{}: expected a table", tables[..=i].join(".")))?;
    }
    replace_keeping_spacing_and_comment(table, key, value);
    Ok(())
}

fn table_at<'a>(doc: &'a mut toml_edit::DocumentMut, path: &[String]) -> Option<&'a mut dyn toml_edit::TableLike> {
    path.iter().try_fold(doc.as_table_mut() as &mut dyn toml_edit::TableLike, |t, name| t.get_mut(name)?.as_table_like_mut())
}

fn remove_at(doc: &mut toml_edit::DocumentMut, path: &[String]) {
    let Some((key, tables)) = path.split_last() else { return };
    let Some(t) = table_at(doc, tables) else { return };
    t.remove(key);
    remove_tables_left_empty_below_the_top_section(doc, path, tables.len());
}

fn remove_tables_left_empty_below_the_top_section(doc: &mut toml_edit::DocumentMut, path: &[String], depth_of_key: usize) {
    for depth in (2..=depth_of_key).rev() {
        let empty = table_at(doc, &path[..depth]).is_some_and(|t| t.is_empty());
        if !empty {
            break;
        }
        if let Some(parent) = table_at(doc, &path[..depth - 1]) {
            parent.remove(&path[depth - 1]);
        }
    }
}

fn set_gestures(doc: &mut toml_edit::DocumentMut, list: &[Gesture]) {
    let comment_above_the_first_block = doc.get("gesture").and_then(toml_edit::Item::as_array_of_tables).and_then(|a| a.get(0)).and_then(|t| t.decor().prefix().cloned());
    let mut blocks = toml_edit::ArrayOfTables::new();
    for (i, g) in list.iter().enumerate() {
        let mut t = toml_edit::Table::new();
        t.insert("fingers", toml_edit::value(g.fingers as i64));
        match g.motion {
            Motion::Tap => t.insert("tap", toml_edit::value(true)),
            m => t.insert("swipe", toml_edit::value(m.word())),
        };
        if g.times == 2 {
            t.insert("times", toml_edit::value(2));
        }
        t.insert("do", toml_edit::value(g.action.to_string()));
        match (i, &comment_above_the_first_block) {
            (0, Some(prefix)) => t.decor_mut().set_prefix(prefix.clone()),
            _ => t.decor_mut().set_prefix("\n"),
        }
        blocks.push(t);
    }
    doc.insert("gesture", toml_edit::Item::ArrayOfTables(blocks));
}

fn set_value(doc: &mut toml_edit::DocumentMut, name: &str, value: toml_edit::Value) -> Result<(), String> {
    let (section, key) = match name.split_once('.') {
        Some((section, key)) => (Some(section), key),
        None => (None, name),
    };
    let table = match section {
        None => doc.as_table_mut(),
        Some(section) => doc.entry(section).or_insert(toml_edit::table()).as_table_mut().ok_or_else(|| format!("{section}: expected a [{section}] section"))?,
    };
    replace_keeping_spacing_and_comment(table, key, value);
    Ok(())
}

#[cfg(test)]
pub(crate) fn apply_for_test(text: &str, edit: &Edit) -> String {
    edit_text(text, edit).unwrap()
}

#[cfg(test)]
pub(crate) fn edit_for_test(key: &'static str, value: toml_edit::Value) -> String {
    edit_text(DEFAULT_FILE, &Edit::Value(key, value)).unwrap()
}

#[cfg(test)]
mod tests;
