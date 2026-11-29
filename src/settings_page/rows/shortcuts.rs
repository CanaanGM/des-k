use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum WinKey {
    Combo(Combo),
    Digits(u8),
}

pub(crate) type WhatItDoesInWindows = &'static str;

pub(crate) struct Short {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) win: Option<(WinKey, WhatItDoesInWindows)>,
}

const fn combo(mods: u8, vk: u16) -> WinKey {
    WinKey::Combo(Combo { mods, vk })
}

const fn short(key: &'static str, title: &'static str, win: Option<(WinKey, WhatItDoesInWindows)>) -> Short {
    Short { key, title, win }
}

pub(crate) const MOVE: &[Short] = &[
    short("shortcuts.previous", "Previous workspace", Some((combo(WIN | CTRL, 0x25), "switches desktops"))),
    short("shortcuts.next", "Next workspace", Some((combo(WIN | CTRL, 0x27), "switches desktops"))),
    short("shortcuts.jump", "Go to workspace 1–9", Some((WinKey::Digits(WIN), "opens taskbar app 1–9"))),
    short("shortcuts.back", "Back to the last workspace", None),
    short("shortcuts.overview", "Open overview", Some((combo(WIN, 0x09), "opens Task View"))),
    short("shortcuts.finder", "Find a window", Some((combo(WIN, 0x46), "opens Feedback Hub"))),
    short("shortcuts.hints", "Open shortcut hints", None),
    short("shortcuts.pause", "Pause des-k", None),
];

pub(crate) const SEND: &[Short] = &[
    short("shortcuts.send_previous", "Send window to previous workspace", None),
    short("shortcuts.send_next", "Send window to next workspace", None),
    short("shortcuts.send_previous_stay", "Send window to previous workspace and stay", None),
    short("shortcuts.send_next_stay", "Send window to next workspace and stay", None),
    short("shortcuts.send_to", "Send window to 1–9", Some((WinKey::Digits(WIN | SHIFT), "opens a new window of taskbar app 1–9"))),
    short("shortcuts.send_to_stay", "Send window to 1–9 and stay", Some((WinKey::Digits(WIN | CTRL), "goes to the last window of taskbar app 1–9"))),
    short("shortcuts.pin", "Pin window to all workspaces", None),
];

pub(crate) fn name_of(key: &str) -> &str {
    key.strip_prefix("shortcuts.").unwrap_or(key)
}

pub(crate) fn is_digits(key: &str) -> bool {
    settings::DIGIT_SETS.contains(&name_of(key))
}

pub(crate) fn shortcut(key: &str) -> Option<&'static Short> {
    MOVE.iter().chain(SEND).find(|s| s.key == key || name_of(s.key) == key)
}

pub(crate) fn key_and_title_of(name: &str) -> (&'static str, &'static str) {
    shortcut(name).map_or(("", ""), |s| (s.key, s.title))
}

pub(crate) fn spelled(caps: &[String]) -> String {
    caps.iter()
        .map(|k| match k.as_str() {
            "Left" => "←".to_string(),
            "Right" => "→".to_string(),
            "Up" => "↑".to_string(),
            "Down" => "↓".to_string(),
            k => k.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(in crate::settings_page) fn win_caps(k: WinKey) -> Vec<String> {
    match k {
        WinKey::Combo(c) => crate::hints::rows::caps(&c),
        WinKey::Digits(m) => digit_caps(m),
    }
}

pub(crate) fn digit_caps(mods: u8) -> Vec<String> {
    crate::hints::rows::mods_caps(mods).into_iter().chain(["1–9".to_string()]).collect()
}

pub(crate) fn keys_of(s: &Settings, key: &str) -> Vec<Vec<String>> {
    let name = name_of(key);
    if is_digits(key) {
        return s.set(name).map(digit_caps).into_iter().collect();
    }
    s.list(name).iter().map(crate::hints::rows::caps).collect()
}

pub(crate) fn file_indexes_in_drawn_order(s: &Settings, sh: &Short) -> Vec<usize> {
    let n = keys_of(s, sh.key).len();
    let mut order: Vec<usize> = (0..n).collect();
    if let Some((WinKey::Combo(c), _)) = sh.win
        && let Some(i) = s.list(name_of(sh.key)).iter().position(|x| *x == c)
    {
        order.retain(|&x| x != i);
        order.insert(0, i);
    }
    order
}

pub(crate) fn holds_its_windows_key(s: &Settings, sh: &Short) -> bool {
    match sh.win {
        Some((WinKey::Combo(c), _)) => s.list(name_of(sh.key)).contains(&c),
        Some((WinKey::Digits(m), _)) => s.set(name_of(sh.key)) == Some(m),
        None => false,
    }
}

pub(crate) fn holder_of_its_windows_key(s: &Settings, sh: &Short) -> Option<&'static str> {
    let me = name_of(sh.key);
    match sh.win?.0 {
        WinKey::Combo(c) => match s.combo_owner(me, c)? {
            Owner::List(other) | Owner::Set(other) => Some(key_and_title_of(other).1),
        },
        WinKey::Digits(m) => s.set_owner(me, m).map(|o| key_and_title_of(o).1),
    }
}

pub(in crate::settings_page) fn keys_in_words(s: &Settings, key: &str) -> String {
    let all: Vec<String> = keys_of(s, key).iter().map(|k| spelled(k)).collect();
    if all.is_empty() { "no key".into() } else { all.join(" or ") }
}

pub(in crate::settings_page) fn same_keys(a: &Settings, b: &Settings, key: &str) -> bool {
    let name = name_of(key);
    if is_digits(key) {
        return a.set(name) == b.set(name);
    }
    let (mut x, mut y) = (a.list(name).to_vec(), b.list(name).to_vec());
    x.sort_by_key(|c| (c.mods, c.vk));
    y.sort_by_key(|c| (c.mods, c.vk));
    x == y
}
