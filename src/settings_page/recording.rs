use super::*;
use super::menu::set_gesture;
use crate::controls::record;
use super::rows::{WinKey, digit_caps, holder_of_its_windows_key, holds_its_windows_key, is_digits, key_and_title_of, name_of, shortcut, spelled};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Rec {
    List { key: &'static str, replacing: Option<usize> },
    Digits(&'static str),
    Gesture { row: usize, times: u8 },
}

pub(crate) struct Prompt {
    pub(crate) under_row: &'static str,
    pub(crate) clashing_caps: Vec<String>,
    pub(crate) title: String,
    pub(crate) sub: String,
    pub(crate) edit: Edit,
}

fn cancel_the_other_recordings() {
    crate::hints::cancel_recording();
    crate::welcome::cancel_recording();
}

pub(super) fn start_rec(rec: Rec) {
    let _ = set(|w| {
        w.rec = Some(rec);
        w.refused_key = None;
        w.prompt = None;
        w.menu = None;
    });
    cancel_the_other_recordings();
    record::start(hwnd());
    refresh();
}

pub(super) fn stop_rec() {
    record::stop(hwnd());
    let _ = set(|w| {
        w.rec = None;
        w.refused_key = None;
    });
    refresh();
}

pub fn cancel_recording() {
    if get(|w| w.rec.is_some()) == Some(true) {
        stop_rec();
    }
}

pub fn recorded(vk: u16, mods: u8) {
    let Some(rec) = get(|w| w.rec).flatten() else { return };
    if vk == VK_ESCAPE.0 && mods == 0 {
        return stop_rec();
    }
    let kind = if let Rec::Digits(_) = rec { record::Kind::Digit } else { record::Kind::Combo };
    if let Err((title, sub)) = record::check(vk, mods, kind, &record::WORDS) {
        let _ = set(|w| w.refused_key = Some((title.into(), sub.into())));
        return refresh();
    }
    stop_rec();
    if let Rec::Digits(key) = rec {
        return digits_recorded(key, mods);
    }
    let combo = Combo { mods, vk };
    match rec {
        Rec::List { key, replacing } => combo_recorded(key, replacing, combo),
        Rec::Gesture { row, times } => set_gesture(row, times, Some(Action::Combo(combo))),
        Rec::Digits(_) => {}
    }
}

pub(crate) enum Plan {
    Nothing,
    Commit { edit: Edit, failed_save_title: &'static str },
    Ask(Prompt),
}

fn carry_out(plan: Plan) {
    match plan {
        Plan::Nothing => {}
        Plan::Commit { edit, failed_save_title } => commit(edit, failed_save_title),
        Plan::Ask(p) => ask(p.under_row, p),
    }
}

fn combo_recorded(key: &'static str, replacing: Option<usize>, combo: Combo) {
    carry_out(plan_combo(key, replacing, combo));
}

fn keep_first_of_each(list: &mut Vec<Combo>) {
    let mut seen = vec![];
    list.retain(|c| !seen.contains(c) && {
        seen.push(*c);
        true
    });
}

pub(crate) fn plan_combo(key: &'static str, replacing: Option<usize>, combo: Combo) -> Plan {
    let (s, name) = (settings::get(), name_of(key));
    let mut mine = s.list(name).to_vec();
    match replacing {
        Some(i) if i < mine.len() => mine[i] = combo,
        _ => mine.push(combo),
    }
    keep_first_of_each(&mut mine);
    if mine == s.list(name) {
        return Plan::Nothing;
    }
    let title = key_and_title_of(name).1;
    let caps = crate::hints::rows::caps(&combo);
    let words = spelled(&caps);
    let edit = Edit::Combos(key, mine);
    let prompt = match s.combo_owner(name, combo) {
        None => return Plan::Commit { edit, failed_save_title: title },
        Some(Owner::List(other)) => {
            let (other_key, other_title) = key_and_title_of(other);
            let rest: Vec<Combo> = s.list(other).iter().filter(|c| **c != combo).copied().collect();
            Prompt {
                under_row: key,
                clashing_caps: caps,
                title: format!("{words} is already in use"),
                sub: format!("“{other_title}” uses it. Move it here and “{other_title}” loses this key. Cancel changes nothing."),
                edit: Edit::Pair(Box::new(edit), Box::new(Edit::Combos(other_key, rest))),
            }
        }
        Some(Owner::Set(set)) => {
            let set_title = key_and_title_of(set).1;
            let d = combo.vk as u8 as char;
            Prompt {
                under_row: key,
                clashing_caps: caps,
                title: format!("{words} is part of “{set_title}”"),
                sub: format!("Move it here, and “{set_title}” skips {d}; its other eight digits keep working. Cancel changes nothing."),
                edit,
            }
        }
    };
    Plan::Ask(prompt)
}

fn ask(key: &'static str, prompt: Prompt) {
    let _ = set(|w| {
        w.prompt = Some(prompt);
        w.focus = Some(Ctl::Cancel(key));
    });
    layout();
    scroll_focus_into_view();
}

fn digits_recorded(key: &'static str, mods: u8) {
    carry_out(plan_digits(key, mods));
}

pub(crate) fn plan_digits(key: &'static str, mods: u8) -> Plan {
    let (s, name) = (settings::get(), name_of(key));
    if s.set(name) == Some(mods) {
        return Plan::Nothing;
    }
    let edit = Edit::Digits(key, Some(mods));
    let Some(other) = s.set_owner(name, mods) else { return Plan::Commit { edit, failed_save_title: key_and_title_of(name).1 } };
    let (other_key, other_title) = key_and_title_of(other);
    let caps = digit_caps(mods);
    let prompt = Prompt {
        under_row: key,
        title: format!("{} is already in use", spelled(&caps)),
        clashing_caps: caps,
        sub: format!("“{other_title}” uses it. Move it here and “{other_title}” turns off. Cancel changes nothing."),
        edit: Edit::Pair(Box::new(edit), Box::new(Edit::Digits(other_key, None))),
    };
    Plan::Ask(prompt)
}

pub(super) fn remove_key(key: &'static str, i: usize) {
    let (s, name) = (settings::get(), name_of(key));
    if is_digits(key) {
        return commit(Edit::Digits(key, None), key_and_title_of(name).1);
    }
    let mut mine = s.list(name).to_vec();
    if i < mine.len() {
        mine.remove(i);
        commit(Edit::Combos(key, mine), key_and_title_of(name).1);
    }
}

pub(super) fn give_key(key: &'static str, desk: bool) {
    carry_out(plan_give(key, desk));
}

pub(crate) fn plan_give(key: &'static str, desk: bool) -> Plan {
    let Some(sh) = shortcut(key) else { return Plan::Nothing };
    let Some((wk, _)) = sh.win else { return Plan::Nothing };
    let s = settings::get();
    if desk == holds_its_windows_key(&s, sh) || (desk && holder_of_its_windows_key(&s, sh).is_some()) {
        return Plan::Nothing;
    }
    match (wk, desk) {
        (WinKey::Combo(c), true) => plan_combo(key, None, c),
        (WinKey::Digits(m), true) => plan_digits(key, m),
        (WinKey::Combo(c), false) => {
            let rest: Vec<Combo> = s.list(name_of(key)).iter().filter(|x| **x != c).copied().collect();
            Plan::Commit { edit: Edit::Combos(key, rest), failed_save_title: sh.title }
        }
        (WinKey::Digits(_), false) => Plan::Commit { edit: Edit::Digits(key, None), failed_save_title: sh.title },
    }
}

pub(super) fn reset_keys(key: &'static str) {
    let s = settings::get();
    let name = name_of(key);
    let title = key_and_title_of(name).1;
    if is_digits(key) {
        return match DEFAULTS.set(name) {
            Some(m) => digits_recorded(key, m),
            None => commit(Edit::Digits(key, None), title),
        };
    }
    let def = DEFAULTS.list(name).to_vec();
    let edit = Edit::Combos(key, def.clone());
    for c in &def {
        if let Some(Owner::List(other)) = s.combo_owner(name, *c) {
            let (other_key, other_title) = key_and_title_of(other);
            let rest: Vec<Combo> = s.list(other).iter().filter(|x| *x != c).copied().collect();
            let caps = crate::hints::rows::caps(c);
            let prompt = Prompt {
                under_row: key,
                title: format!("{} is already in use", spelled(&caps)),
                clashing_caps: caps,
                sub: format!("“{other_title}” uses it. Reset moves it here and “{other_title}” loses this key. Cancel changes nothing."),
                edit: Edit::Pair(Box::new(edit), Box::new(Edit::Combos(other_key, rest))),
            };
            return ask(key, prompt);
        }
    }
    commit(edit, title);
}

#[cfg(test)]
mod tests;
