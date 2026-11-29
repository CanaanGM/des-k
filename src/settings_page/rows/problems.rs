use super::*;
use crate::settings_page::cards::colors::{ACCENT, WS_KEYS};
use crate::settings_page::cards::place::is_place;

pub(in crate::settings_page) fn title_of(key: &str) -> Option<&'static str> {
    find_row(key).map(|r| r.title).or_else(|| shortcut(key).map(|s| s.title))
}

pub(in crate::settings_page) fn log_combo_in_words(text: &str, set: bool) -> String {
    let caps: Vec<String> = text.split('+').map(String::from).collect();
    let mut w = spelled(&caps);
    if set {
        w += " 1–9";
    }
    w
}

pub(in crate::settings_page) fn plain_title(p: &Problem, s: &Settings) -> String {
    let m = p.message.as_str();
    if let Some(rest) = m.strip_prefix("unknown key ") {
        return format!("“{}” isn't a setting, so des-k skips it", rest.trim_end_matches(", ignored"));
    }
    if let Some(clash) = m.strip_prefix("shortcuts: ")
        && let Some((c, actions)) = clash.split_once(" is in both ")
        && let Some((a, b_and_outcome)) = actions.split_once(" and ")
    {
        let b = b_and_outcome.split(',').next().unwrap_or("");
        let set = settings::DIGIT_SETS.contains(&a);
        let (ta, tb) = (key_and_title_of(a).1, key_and_title_of(b).1);
        let c = log_combo_in_words(c, set);
        return if b_and_outcome.contains("defaults for both") {
            format!("{c} was set for both {ta} and {tb}, so both use their defaults")
        } else {
            format!("{c} was set for both {ta} and {tb}, so {tb} has no key now")
        };
    }
    if let Some(n) = m.strip_prefix("gesture rule ").and_then(|r| r.split(':').next()) {
        return if m.contains("already set by an earlier rule") {
            format!("Gesture rule {n} repeats an earlier one, so des-k skips it")
        } else if m.contains("Windows never lets a program type") {
            format!("Gesture rule {n} types a key Windows never lets a program type")
        } else {
            format!("Gesture rule {n} can't be used, so des-k skips it")
        };
    }
    if m.starts_with("gesture: ") {
        return "The gestures can't be read, so des-k uses the default gestures".into();
    }
    if m.contains(": expected a [") && m.ends_with("using defaults for it") {
        return format!("[{}] isn't a section, so des-k uses its defaults", p.key);
    }
    if let Some(t) = shortcut(&p.key).map(|sh| sh.title) {
        return if m.ends_with(", dropped") {
            format!("One key for “{t}” can't be read, so des-k skips it")
        } else {
            format!("des-k can't use this value, so “{t}” uses {}", keys_in_words(s, &p.key))
        };
    }
    if let Some(r) = find_row(&p.key) {
        let v = value(s, r.key);
        return match r.kind {
            Kind::Toggle => format!("des-k can't use this value, so {} is {}", r.title, shown(r, v)),
            _ => format!("des-k can't use this value, so it uses {}", shown(r, v)),
        };
    }
    "des-k skips a line in settings.toml".into()
}

pub(in crate::settings_page) fn fix_line(key: &str, s: &Settings) -> String {
    let Some(r) = find_row(key) else { return "Change it here to fix the file.".into() };
    let d = shown(r, value(&DEFAULTS, key));
    match r.kind {
        Kind::Toggle | Kind::Pair(..) => format!("Turn it on or off here, or Reset writes {} to the file.", if value(&DEFAULTS, key) != 0 { "true" } else { "false" }),
        _ if !unused(s, key).is_empty() => format!("Reset puts {d} back in the file."),
        _ => format!("Change it here, or Reset puts {d} back in the file."),
    }
}

pub(in crate::settings_page) fn its_row_shows_it(key: &str) -> bool {
    key == ACCENT || WS_KEYS.contains(&key) || is_place(key) || (key.starts_with("indicator.screens.\"") && key.matches('"').count() == 2)
}
