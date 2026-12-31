use super::*;
use super::edit::Edit;
use super::parse::NAMES_KEYS;
use crate::ws::rearrange::Rearrange;

struct Holder<'a> {
    section: &'static str,
    screen: Option<&'a str>,
}

impl Holder<'_> {
    fn path(&self, workspace: usize) -> Vec<String> {
        let key = NAMES_KEYS[workspace].to_string();
        match self.screen {
            Some(id) => vec![self.section.into(), "screens".into(), id.into(), key],
            None => vec![self.section.into(), key],
        }
    }
}

struct Carried<'a, T> {
    section: &'static str,
    every_screen: &'a [T; 9],
    on_a_screen: &'a dyn Fn(&str, usize) -> Option<T>,
    as_the_file_holds_it: &'a dyn Fn(&T) -> toml_edit::Value,
}

impl<T: Clone + PartialEq + Default> Carried<'_, T> {
    fn now(&self, id: &str, workspace: usize) -> T {
        (self.on_a_screen)(id, workspace).unwrap_or_else(|| self.every_screen[workspace].clone())
    }

    fn edits(&self, settings: &Settings, rearrange: &Rearrange, only_screen_known: bool) -> Vec<Edit> {
        let back = rearrange.undone();
        let mut edits = Vec::new();
        for (id, count) in new_counts(settings, rearrange) {
            for workspace in 0..count {
                let (was_on, was) = back.new_place(&id, workspace);
                let (wanted, own) = (self.now(&was_on, was), (self.on_a_screen)(&id, workspace));
                if wanted == self.now(&id, workspace) {
                    continue;
                }
                let own_table = Holder { section: self.section, screen: Some(&id) };
                let every_screens_table = Holder { section: self.section, screen: None };
                edits.push(match () {
                    _ if only_screen_known && own.is_none() && wanted == T::default() => Edit::Remove(every_screens_table.path(workspace)),
                    _ if only_screen_known && own.is_none() => Edit::At(every_screens_table.path(workspace), (self.as_the_file_holds_it)(&wanted)),
                    _ if wanted == self.every_screen[workspace] => Edit::Remove(own_table.path(workspace)),
                    _ => Edit::At(own_table.path(workspace), (self.as_the_file_holds_it)(&wanted)),
                });
            }
            if count < settings.count_for(&id) && (self.on_a_screen)(&id, count).is_some() {
                edits.push(Edit::Remove(Holder { section: self.section, screen: Some(&id) }.path(count)));
            }
        }
        edits
    }
}

fn new_counts(settings: &Settings, rearrange: &Rearrange) -> Vec<(String, usize)> {
    let (from, to) = (&rearrange.from.0, &rearrange.to.0);
    if !rearrange.changes_screen() {
        return vec![(from.clone(), settings.count_for(from))];
    }
    vec![(from.clone(), settings.count_for(from) - 1), (to.clone(), settings.count_for(to) + 1)]
}

fn count_edit(settings: &Settings, id: &str, count: usize) -> Edit {
    let path = vec!["workspaces_per_screen".to_string(), id.to_string()];
    if count == settings.shared_count { Edit::Remove(path) } else { Edit::At(path, (count as i64).into()) }
}

fn rule_edits(settings: &Settings, rearrange: &Rearrange, only_screen_known: bool, key_in_file: impl Fn(&str) -> String) -> Vec<Edit> {
    let mut edits = Vec::new();
    for (app, rule) in &settings.apps {
        let Some(id) = rule.screen.as_ref().or(only_screen_known.then_some(&rearrange.from.0)) else { continue };
        if rule.workspace >= settings.count_for(id) {
            continue;
        }
        let (new_id, workspace) = rearrange.new_place(id, rule.workspace);
        let path = |key: &str| vec!["apps".to_string(), key_in_file(app), key.to_string()];
        if workspace != rule.workspace {
            edits.push(Edit::At(path("workspace"), (workspace as i64 + 1).into()));
        }
        if new_id != *id {
            edits.push(Edit::At(path("screen"), new_id.into()));
        }
    }
    edits
}

pub(crate) fn edit(settings: &Settings, rearrange: &Rearrange, only_screen_known: bool, key_in_file: impl Fn(&str) -> String) -> Option<Edit> {
    let names = Carried {
        section: "names",
        every_screen: &settings.names,
        on_a_screen: &|id, workspace| settings.names_screens.get(id)?.ws[workspace].clone(),
        as_the_file_holds_it: &|name| name.as_str().into(),
    };
    let pictures = Carried {
        section: "wallpaper",
        every_screen: &settings.wallpaper,
        on_a_screen: &|id, workspace| settings.wallpaper_screens.get(id)?[workspace].clone(),
        as_the_file_holds_it: &Pick::as_the_file_holds_it,
    };
    let counts = new_counts(settings, rearrange).into_iter().filter(|(id, count)| settings.count_for(id) != *count).map(|(id, count)| count_edit(settings, &id, count));
    counts
        .chain(names.edits(settings, rearrange, only_screen_known))
        .chain(pictures.edits(settings, rearrange, only_screen_known))
        .chain(rule_edits(settings, rearrange, only_screen_known, key_in_file))
        .reduce(|a, b| Edit::Pair(Box::new(a), Box::new(b)))
}

#[cfg(test)]
mod tests;
