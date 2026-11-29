use super::*;

#[derive(Clone, PartialEq, Debug)]
pub(super) struct KeyRow {
    pub(super) title: String,
    pub(super) keys: Vec<Vec<String>>,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Does {
    Name(String),
    Nothing,
    Types(Vec<String>),
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct GestureRow {
    pub(super) motion: Motion,
    pub(super) once: Does,
    pub(super) twice: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Pad {
    On,
    StillOn([bool; 4]),
    CantRead(usize),
    GaveBack,
    ReadingAndWindowsOff,
    ReadingOffWindowsRunsItsOwn,
    NoPrecisionTouchpad,
}

pub(super) const CARD_MOTIONS: [Motion; 5] = [Motion::Left, Motion::Right, Motion::Up, Motion::Down, Motion::Tap];

#[derive(Clone, PartialEq, Debug)]
pub(super) struct View {
    pub(super) around: Vec<KeyRow>,
    pub(super) windows: Vec<KeyRow>,
    pub(super) copilot: bool,
    pub(super) act_on_line: &'static str,
    pub(super) cards: Vec<(u8, Vec<GestureRow>)>,
    pub(super) pad: Pad,
    pub(super) opens_with: Vec<Combo>,
}

pub(crate) fn caps(combo: &Combo) -> Vec<String> {
    combo.to_string().split('+').map(String::from).collect()
}

pub(crate) fn mods_caps(mods: u8) -> Vec<String> {
    settings::mods_text(Some(mods)).split('+').map(String::from).collect()
}

pub(super) fn list(combos: &[Combo]) -> Vec<Vec<String>> {
    combos.iter().map(caps).collect()
}

pub(super) fn digits(set: Option<u8>) -> Vec<Vec<String>> {
    set.map(|mods| mods_caps(mods).into_iter().chain(["1–9".to_string()]).collect()).into_iter().collect()
}

pub(super) fn one_row_when_left_and_right_share_modifiers(previous: &[Combo], next: &[Combo], (both, prev_title, next_title): (&str, &str, &str)) -> Vec<KeyRow> {
    let joined = !previous.is_empty()
        && previous.len() == next.len()
        && previous.iter().zip(next).all(|(p, n)| p.mods == n.mods && p.vk == VK_LEFT.0 && n.vk == VK_RIGHT.0);
    if joined {
        let keys = previous.iter().map(|p| mods_caps(p.mods).into_iter().chain(["Left".to_string(), "Right".to_string()]).collect()).collect();
        return vec![KeyRow { title: both.into(), keys }];
    }
    vec![KeyRow { title: next_title.into(), keys: list(next) }, KeyRow { title: prev_title.into(), keys: list(previous) }]
}

pub(crate) fn action_name(action: Action) -> String {
    match action {
        Action::Switch(d) => if d < 0 { "Previous workspace" } else { "Next workspace" }.into(),
        Action::Back => "Back to the last workspace".into(),
        Action::Send(d, follow) => format!("Send window to {} workspace{}", if d < 0 { "previous" } else { "next" }, if follow { "" } else { " and stay" }),
        Action::Jump(i) => format!("Go to workspace {}", i + 1),
        Action::SendTo(i, follow) => format!("Send window to {}{}", i + 1, if follow { "" } else { " and stay" }),
        Action::Finder => "Find a window".into(),
        Action::Pin => "Pin window to all workspaces".into(),
        Action::Nothing => "Nothing".into(),
        Action::Combo(combo) => format!("Types {}", caps(&combo).join(" ")),
        other => {
            let label = other.label();
            let mut chars = label.chars();
            chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
        }
    }
}

pub(super) fn does(action: Option<Action>) -> Does {
    match action {
        None | Some(Action::Nothing) => Does::Nothing,
        Some(Action::Combo(combo)) => Does::Types(caps(&combo)),
        Some(action) => Does::Name(action_name(action)),
    }
}

pub(super) fn pad_state(touchpad: &State, gave_back: Option<GaveBack>) -> Pad {
    match () {
        _ if !touchpad.reading_enabled && touchpad.windows_gestures_off => Pad::ReadingAndWindowsOff,
        _ if !touchpad.reading_enabled => Pad::ReadingOffWindowsRunsItsOwn,
        _ if gave_back.is_some_and(|back| !back.some_write_failed()) && !touchpad.windows_gestures_off => Pad::GaveBack,
        _ if !touchpad.touchpad_present => Pad::NoPrecisionTouchpad,
        _ => match touchpad.rows.iter().position(|row| *row == PadRow::CantRead) {
            Some(i) => Pad::CantRead(i),
            None if touchpad.rows.contains(&PadRow::StillOn) => Pad::StillOn(touchpad.rows.map(|row| row == PadRow::StillOn)),
            None => Pad::On,
        },
    }
}

fn gesture_cards(settings: &Settings) -> Vec<(u8, Vec<GestureRow>)> {
    [3u8, 4]
        .into_iter()
        .map(|fingers| {
            let acts = CARD_MOTIONS
                .into_iter()
                .map(|motion| GestureRow {
                    motion,
                    once: does(settings.rule(fingers, motion, 1)),
                    twice: settings.rule(fingers, motion, 2).map(|a| format!("Twice: {}", if let Action::Combo(_) = a { action_name(a).replacen("Types", "types", 1) } else { action_name(a) })),
                })
                .collect();
            (fingers, acts)
        })
        .collect()
}

pub(super) fn read(settings: &Settings, touchpad: &State, gave_back: Option<GaveBack>) -> View {
    let row = |title: &str, keys| KeyRow { title: title.into(), keys };
    let mut around = one_row_when_left_and_right_share_modifiers(&settings.previous, &settings.next, ("Switch workspace", "Previous workspace", "Next workspace"));
    around.extend([row("Go to workspace 1–9", digits(settings.jump)), row("Back to the last workspace", list(&settings.back)), row("Open overview", list(&settings.overview)), row("Find a window", list(&settings.finder)), row("Pause des-k", list(&settings.pause))]);
    let mut windows = one_row_when_left_and_right_share_modifiers(&settings.send_previous, &settings.send_next, ("Send window to next or previous", "Send window to previous workspace", "Send window to next workspace"));
    windows.extend(one_row_when_left_and_right_share_modifiers(&settings.send_previous_stay, &settings.send_next_stay, ("Send window to next or previous and stay", "Send window to previous workspace and stay", "Send window to next workspace and stay")));
    windows.extend([row("Send window to 1–9", digits(settings.send_to)), row("Send window to 1–9 and stay", digits(settings.send_to_stay)), row("Pin window to all workspaces", list(&settings.pin))]);
    View {
        around,
        windows,
        copilot: settings.copilot_as_right_ctrl,
        act_on_line: act_on_line(settings.act_on),
        cards: gesture_cards(settings),
        pad: pad_state(touchpad, gave_back),
        opens_with: settings.hints.clone(),
    }
}

pub(super) fn act_on_line(act_on: settings::ActOn) -> &'static str {
    match act_on {
        settings::ActOn::Mouse => "Keys act on the screen under the mouse.",
        settings::ActOn::Focus => "Keys act on the focused window's screen; swipes on the screen under the pointer.",
    }
}

pub(super) fn read_now() -> View {
    read(&settings::get(), &setup::state(), crate::welcome::gave_back())
}

pub(super) fn finger_count_spelled_out(row: &str) -> String {
    row.replacen("3-", "three-", 1).replacen("4-", "four-", 1)
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct PadNote {
    pub(super) icon: &'static str,
    pub(super) title: String,
    pub(super) line: String,
    pub(super) warns: bool,
}

fn pad_note(icon: &'static str, title: String, line: String, warns: bool) -> Option<PadNote> {
    Some(PadNote { icon, title, line, warns })
}

pub(super) fn touchpad_column_words(pad: Pad) -> (&'static str, Option<PadNote>, Option<&'static str>) {
    const SETUP: Option<&str> = Some("Touchpad setup");
    const READ: Option<&str> = Some("Turn reading on");
    match pad {
        Pad::On => ("des-k runs these", None, None),
        Pad::StillOn(on) => {
            let still_on = on.iter().filter(|row_on| **row_on).count();
            let names: Vec<String> = setup::ROWS.iter().zip(on).filter(|(_, row_on)| *row_on).map(|((row, _), _)| finger_count_spelled_out(row)).collect();
            let title = format!("{still_on} of 4 {} still on in Windows", if still_on == 1 { "is" } else { "are" });
            let rest = match 4 - still_on {
                0 => ".".to_string(),
                off => format!("; until then, the {off} you turned off don't work."),
            };
            let line = format!("Still on: {}. des-k runs these once all four are off{rest}", names.join(", "));
            ("Not running", pad_note("\u{E7BA}", title, line, true), SETUP)
        }
        Pad::CantRead(i) => {
            let row = setup::ROWS[i].0.trim_end_matches('s');
            let line = format!("It is the {row} setting. Until des-k can read it, it runs none of these, and the gestures you turned off don't work. Details: tray icon › Open log.");
            ("Not running", pad_note("\u{E7BA}", "Can't read a Windows setting".into(), line, true), SETUP)
        }
        Pad::GaveBack => {
            let line = "des-k stopped reading gestures, and Windows keeps its own off until you sign in again, so none work now. To use them now, set them in Windows Settings.";
            ("Not running", pad_note("\u{E946}", "Given back to Windows at your next sign-in".into(), line.into(), false), SETUP)
        }
        Pad::ReadingAndWindowsOff => ("Not running", pad_note("\u{E7BA}", "Touchpad reading is off".into(), "Windows' own gestures are off too, so no 3- or 4-finger gesture works now.".into(), true), READ),
        Pad::ReadingOffWindowsRunsItsOwn => ("Windows runs its own", pad_note("\u{E946}", "Touchpad reading is off".into(), "Windows runs its own 3- and 4-finger gestures. des-k runs none of these.".into(), false), READ),
        Pad::NoPrecisionTouchpad => ("No touchpad", pad_note("\u{E946}", "No precision touchpad found".into(), "Your gestures are kept. They run once one is plugged in and set up.".into(), false), None),
    }
}

pub(super) fn row_title_and_settings_key(list: &str) -> (&'static str, &'static str) {
    match list {
        "previous" => ("Previous workspace", "shortcuts.previous"),
        "next" => ("Next workspace", "shortcuts.next"),
        "send_previous" => ("Send window to previous workspace", "shortcuts.send_previous"),
        "send_next" => ("Send window to next workspace", "shortcuts.send_next"),
        "send_previous_stay" => ("Send window to previous workspace and stay", "shortcuts.send_previous_stay"),
        "send_next_stay" => ("Send window to next workspace and stay", "shortcuts.send_next_stay"),
        "finder" => ("Find a window", "shortcuts.finder"),
        "overview" => ("Open overview", "shortcuts.overview"),
        "pin" => ("Pin window to all workspaces", "shortcuts.pin"),
        "pause" => ("Pause des-k", "shortcuts.pause"),
        "jump" => ("Go to workspace 1–9", "shortcuts.jump"),
        "back" => ("Back to the last workspace", "shortcuts.back"),
        "send_to" => ("Send window to 1–9", "shortcuts.send_to"),
        "send_to_stay" => ("Send window to 1–9 and stay", "shortcuts.send_to_stay"),
        _ => ("", ""),
    }
}

pub(super) fn after_recording(settings: &Settings, combo: Combo) -> Option<Rec> {
    if settings.hints == [combo] {
        return None;
    }
    let keys_said = caps(&combo).join(" ");
    Some(match settings.combo_owner("hints", combo) {
        None => Rec::Idle,
        Some(Owner::List(other)) => {
            let (title, key) = row_title_and_settings_key(other);
            let rest = settings.list(other).iter().filter(|kept| **kept != combo).copied().collect();
            Rec::Clash {
                combo,
                title: format!("{keys_said} is already in use"),
                sub: format!("“{title}” uses it. Move it here and “{title}” loses this key. Cancel changes nothing."),
                other: Some((key, rest)),
            }
        }
        Some(Owner::Set(set)) => {
            let title = row_title_and_settings_key(set).0;
            let digit = combo.vk as u8 as char;
            Rec::Clash { combo, title: format!("{keys_said} is part of “{title}”"), sub: format!("Move it here and “{title}” skips {digit}. Cancel changes nothing."), other: None }
        }
    })
}

#[cfg(test)]
mod tests;
