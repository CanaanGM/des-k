use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Step {
    Try,
    Keys,
    Behavior,
    Pad,
    Done,
}

impl Step {
    pub(super) fn title(self) -> &'static str {
        match self {
            Step::Try => "Every screen gets its own workspaces",
            Step::Keys => "Shortcuts",
            Step::Behavior => "Behavior",
            Step::Pad => "Touchpad",
            Step::Done => "des-k is ready",
        }
    }

    pub(super) fn height(self) -> f32 {
        if matches!(self, Step::Try | Step::Behavior) { SHORT_CLIENT_H } else { TALL_CLIENT_H }
    }

    pub(super) fn index(self) -> usize {
        self as usize
    }
}

pub(super) struct TryRow {
    pub(super) title: &'static str,
    pub(super) shortcut: &'static str,
    pub(super) how: &'static str,
}

pub(super) const SWITCH_TRY: usize = 0;

pub(super) const TRIES: [TryRow; 3] = [
    TryRow { title: "Switch workspace", shortcut: "shortcuts.next", how: "Move your mouse to a screen, then press the keys." },
    TryRow { title: "Open overview", shortcut: "shortcuts.overview", how: "Every workspace of every screen at once. Esc closes it." },
    TryRow { title: "Find a window", shortcut: "shortcuts.finder", how: "Type part of a window's name, then Enter goes to it." },
];

pub(super) fn how_to_try<'a>(row: usize, how: &'a str, settings: &Settings) -> &'a str {
    match (row, settings.act_on) {
        (SWITCH_TRY, settings::ActOn::Focus) => "Click a window on a screen, then press the keys.",
        _ => how,
    }
}

pub(super) struct Take {
    pub(super) keys: &'static [&'static str],
    pub(super) title: &'static str,
    windows_key: &'static str,
    windows_does: &'static str,
}

pub(super) const COPILOT_ROW: usize = 6;

pub(super) const TAKES: [Take; 7] = [
    Take { keys: &["shortcuts.previous", "shortcuts.next"], title: "Switch workspace", windows_key: "Win Ctrl ← →", windows_does: "switches desktops" },
    Take { keys: &["shortcuts.overview"], title: "Open overview", windows_key: "Win Tab", windows_does: "opens Task View" },
    Take { keys: &["shortcuts.finder"], title: "Find a window", windows_key: "Win F", windows_does: "opens Feedback Hub" },
    Take { keys: &["shortcuts.jump"], title: "Go to workspace 1–9", windows_key: "Win 1–9", windows_does: "opens taskbar app 1–9" },
    Take { keys: &["shortcuts.send_to"], title: "Send window to 1–9", windows_key: "Win Shift 1–9", windows_does: "new window of taskbar app 1–9" },
    Take { keys: &["shortcuts.send_to_stay"], title: "Send window to 1–9 and stay", windows_key: "Win Ctrl 1–9", windows_does: "last window of taskbar app 1–9" },
    Take { keys: &[], title: "Copilot key as Right Ctrl", windows_key: "Copilot", windows_does: "Copilot, or what you set" },
];

pub(super) const MORE_KEYS_ONLY_DES_K_HAS: [(&str, &[&str]); 3] = [
    ("Send window to next or previous", &["shortcuts.send_previous", "shortcuts.send_next"]),
    ("Send window to next or previous and stay", &["shortcuts.send_previous_stay", "shortcuts.send_next_stay"]),
    ("Pin window to all workspaces", &["shortcuts.pin"]),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Rec {
    List { key: &'static str, replaces: Option<usize> },
    Digits(&'static str),
    Pair { previous: &'static str, next: &'static str },
    Gesture { row: usize, times: u8 },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Field {
    Take(usize),
    More(usize),
    Hints,
}

pub(super) fn steps_shown(win: &Win) -> Vec<Step> {
    let has_touchpad = win.pics.pad.is_none_or(|pad| pad.touchpad_present);
    [Step::Try, Step::Keys, Step::Behavior, Step::Pad, Step::Done].into_iter().filter(|step| has_touchpad || *step != Step::Pad).collect()
}

pub(super) fn keys_in_words(caps: &[String]) -> String {
    sp::rows::spelled(caps)
}

fn first_drawn_caps(settings: &Settings, key: &str) -> Option<Vec<String>> {
    let shortcut = sp::rows::shortcut(key)?;
    let first = *sp::rows::file_indexes_in_drawn_order(settings, shortcut).first()?;
    sp::rows::keys_of(settings, key).get(first).cloned()
}

fn one_key_when_both_arrows_match(previous: Option<Vec<String>>, next: Option<Vec<String>>) -> Option<Vec<String>> {
    match (previous, next) {
        (Some(a), Some(z)) if a.last().map(String::as_str) == Some("Left") && z.last().map(String::as_str) == Some("Right") && a[..a.len() - 1] == z[..z.len() - 1] => {
            let mut caps = a[..a.len() - 1].to_vec();
            caps.extend(["Left".to_string(), "Right".to_string()]);
            Some(caps)
        }
        (a, z) => a.or(z),
    }
}

pub(super) fn shown_key_caps(settings: &Settings, keys: &[&'static str]) -> Option<Vec<String>> {
    match keys {
        [key] => first_drawn_caps(settings, key),
        [previous, next] => one_key_when_both_arrows_match(first_drawn_caps(settings, previous), first_drawn_caps(settings, next)),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Held {
    DesKHasIt,
    GivenBackYourKey { taken_from: Option<&'static str> },
    GivenBackNoKey,
    AnotherActionHasIt(&'static str),
}

fn action_whose_windows_key_is_yours(settings: &Settings, keys: &[&'static str]) -> Option<&'static str> {
    let mine = sp::rows::shortcut(keys.first()?)?;
    sp::rows::MOVE.iter().chain(sp::rows::SEND).filter(|other| other.key != mine.key).find_map(|other| match other.win?.0 {
        WinKey::Digits(mods) if settings.set(sp::rows::name_of(mine.key)) == Some(mods) => Some(other.title),
        WinKey::Combo(combo) if settings.list(sp::rows::name_of(mine.key)).first() == Some(&combo) => Some(other.title),
        _ => None,
    })
}

pub(super) fn held(settings: &Settings, keys: &[&'static str]) -> Held {
    let shortcuts: Vec<&sp::rows::Short> = keys.iter().filter_map(|key| sp::rows::shortcut(key)).collect();
    if !shortcuts.is_empty() && shortcuts.iter().all(|shortcut| sp::rows::holds_its_windows_key(settings, shortcut)) {
        return Held::DesKHasIt;
    }
    if let Some(other) = shortcuts.iter().find_map(|shortcut| sp::rows::holder_of_its_windows_key(settings, shortcut)) {
        return Held::AnotherActionHasIt(other);
    }
    if shown_key_caps(settings, keys).is_none() {
        return Held::GivenBackNoKey;
    }
    Held::GivenBackYourKey { taken_from: action_whose_windows_key_is_yours(settings, keys) }
}

pub(super) fn take_caption(settings: &Settings, row: usize) -> String {
    let take = &TAKES[row];
    if take.keys.is_empty() {
        return if settings.copilot_as_right_ctrl { format!("Windows: {}", take.windows_does) } else { "Windows keeps it (Copilot, or what you set). Win Ctrl keys need the left Ctrl.".into() };
    }
    match held(settings, take.keys) {
        Held::DesKHasIt => format!("Windows: {}", take.windows_does),
        Held::GivenBackNoKey => format!("No key. Windows keeps {}: {}.", take.windows_key, take.windows_does),
        Held::GivenBackYourKey { taken_from: None } => format!("Your key. Windows keeps {}: {}.", take.windows_key, take.windows_does),
        Held::GivenBackYourKey { taken_from: Some(other) } => format!("Your key, taken from {other}. Windows keeps {}: {}.", take.windows_key, take.windows_does),
        Held::AnotherActionHasIt(other) => {
            let does = other.strip_prefix("Go to ").map_or_else(|| format!("does “{other}”"), |rest| format!("goes to {rest}"));
            let mine = if shown_key_caps(settings, take.keys).is_some() { "Your key" } else { "No key" };
            format!("{mine}. {} now {does}.", take.windows_key)
        }
    }
}

fn without_repeats(combos: &mut Vec<Combo>) {
    let mut seen = vec![];
    combos.retain(|combo| !seen.contains(combo) && {
        seen.push(*combo);
        true
    });
}

pub(super) fn plan_pair(previous: &'static str, next: &'static str, mods: u8, replace_shown_key: bool, title: &'static str) -> Plan {
    let settings = settings::get();
    let mut edits = vec![];
    let mut clash: Option<&'static str> = None;
    let mut unchanged = true;
    for (key, vk) in [(previous, VK_LEFT.0), (next, VK_RIGHT.0)] {
        let name = sp::rows::name_of(key);
        let combo = Combo { mods, vk };
        let mut mine = settings.list(name).to_vec();
        let shown = if replace_shown_key { sp::rows::shortcut(key).and_then(|shortcut| sp::rows::file_indexes_in_drawn_order(&settings, shortcut).first().copied()) } else { None };
        match shown {
            Some(at) if at < mine.len() => mine[at] = combo,
            _ => mine.push(combo),
        }
        without_repeats(&mut mine);
        unchanged &= mine == settings.list(name);
        edits.push(Edit::Combos(key, mine));
        if let Some(Owner::List(other)) = settings.combo_owner(name, combo)
            && other != sp::rows::name_of(previous)
            && other != sp::rows::name_of(next)
        {
            let (other_key, other_title) = sp::rows::key_and_title_of(other);
            let rest: Vec<Combo> = settings.list(other).iter().filter(|c| **c != combo).copied().collect();
            edits.push(Edit::Combos(other_key, rest));
            clash.get_or_insert(other_title);
        }
    }
    if unchanged {
        return Plan::Nothing;
    }
    let edit = edits.into_iter().reduce(|a, b| Edit::Pair(Box::new(a), Box::new(b))).expect("two edits");
    match clash {
        None => Plan::Commit { edit, failed_save_title: title },
        Some(other) => {
            let mut held = crate::hints::rows::mods_caps(mods);
            held.extend(["Left".to_string(), "Right".to_string()]);
            Plan::Ask(Prompt {
                under_row: previous,
                title: format!("{} is already in use", keys_in_words(&held)),
                clashing_caps: held,
                sub: format!("“{other}” uses it. Move it here and “{other}” loses this key. Cancel changes nothing."),
                edit,
            })
        }
    }
}

pub(super) fn plan_side(row: usize, to_des_k: bool) -> Plan {
    let take = &TAKES[row];
    match take.keys {
        [key] => sp::recording::plan_give(key, to_des_k),
        [previous, next] if to_des_k => {
            let settings = settings::get();
            if held(&settings, take.keys) == Held::DesKHasIt || matches!(held(&settings, take.keys), Held::AnotherActionHasIt(_)) {
                return Plan::Nothing;
            }
            plan_pair(previous, next, WIN | CTRL, false, take.title)
        }
        [previous, next] => match (sp::recording::plan_give(previous, false), sp::recording::plan_give(next, false)) {
            (Plan::Commit { edit: a, failed_save_title }, Plan::Commit { edit: b, .. }) => Plan::Commit { edit: Edit::Pair(Box::new(a), Box::new(b)), failed_save_title },
            (Plan::Commit { edit, failed_save_title }, _) | (_, Plan::Commit { edit, failed_save_title }) => Plan::Commit { edit, failed_save_title },
            _ => Plan::Nothing,
        },
        _ => Plan::Nothing,
    }
}

pub(super) fn recording_for(field: Field) -> Option<Rec> {
    let settings = settings::get();
    let keys: &[&'static str] = match field {
        Field::Take(row) => TAKES[row].keys,
        Field::More(row) => MORE_KEYS_ONLY_DES_K_HAS[row].1,
        Field::Hints => &["shortcuts.hints"],
    };
    Some(match keys {
        [previous, next] => Rec::Pair { previous, next },
        [key] if sp::rows::is_digits(key) => Rec::Digits(key),
        [key] => Rec::List { key, replaces: sp::rows::shortcut(key).and_then(|shortcut| sp::rows::file_indexes_in_drawn_order(&settings, shortcut).first().copied()) },
        _ => return None,
    })
}

pub(super) fn field_of_recording(rec: Rec) -> Option<Field> {
    let key = match rec {
        Rec::List { key, .. } | Rec::Digits(key) | Rec::Pair { previous: key, .. } => key,
        Rec::Gesture { .. } => return None,
    };
    field_of_key(key)
}

pub(super) fn field_of_key(key: &str) -> Option<Field> {
    if key == "shortcuts.hints" {
        return Some(Field::Hints);
    }
    if let Some(row) = TAKES.iter().position(|take| take.keys.contains(&key)) {
        return Some(Field::Take(row));
    }
    MORE_KEYS_ONLY_DES_K_HAS.iter().position(|(_, keys)| keys.contains(&key)).map(Field::More)
}

pub(super) fn field_title(field: Field) -> &'static str {
    match field {
        Field::Take(row) => TAKES[row].title,
        Field::More(row) => MORE_KEYS_ONLY_DES_K_HAS[row].0,
        Field::Hints => "Shortcut hints key",
    }
}

pub(super) fn what_to_press(rec: Rec) -> (String, String) {
    match rec {
        Rec::Digits(key) => {
            let does = match key {
                "shortcuts.jump" => "go to workspace 1",
                "shortcuts.send_to" => "send the window to workspace 1",
                _ => "send the window to workspace 1 and stay",
            };
            ("Hold the keys you want, then press any digit".into(), format!("Win Alt 1 will {does}, Win Alt 2 to 2, and so on. Esc alone cancels."))
        }
        Rec::Pair { .. } => ("Hold the keys you want, then press ← or →".into(), "Both arrows get them: ← for previous, → for next. Esc alone cancels.".into()),
        Rec::List { .. } => ("Press the new key".into(), "Hold Win, Ctrl, Alt or Shift with a key. Esc alone cancels.".into()),
        Rec::Gesture { .. } => ("Press the keys this tap should send".into(), "Any combo works, even one of des-k's own. Esc alone or a click elsewhere cancels.".into()),
    }
}

pub(super) fn save(key: &'static str, value: i64) {
    let Some(row) = sp::rows::find_row(key) else { return };
    commit(Edit::Value(key, sp::rows::file_value(row, value)), row.title);
}

pub(super) fn commit(edit: Edit, title: &str) {
    match settings::edit::write(edit) {
        Ok(()) => {
            let _ = set(|win| win.failed_save = None);
        }
        Err(why) => {
            let windows_words = why.rsplit_once(" (").map_or(why.clone(), |(_, words)| words.trim_end_matches(')').to_string());
            let _ = set(|win| win.failed_save = Some((title.to_string(), windows_words)));
        }
    }
    refresh();
}

pub(super) fn run(plan: Plan) {
    match plan {
        Plan::Nothing => {}
        Plan::Commit { edit, failed_save_title } => commit(edit, failed_save_title),
        Plan::Ask(prompt) => {
            let _ = set(|win| {
                win.prompt = Some(prompt);
                win.focus = Some(Ctl::Cancel);
            });
            layout();
            reveal_focus();
        }
    }
}

fn start_fresh_on(step: Step) {
    let _ = set(|win| {
        win.step = step;
        win.scroll = 0.0;
        win.prompt = None;
        win.menu = None;
        win.refused = None;
        win.focus = Some(Ctl::Next);
    });
}

fn grow_from_the_top_edge_to(window: HWND, step: Step) {
    let (from, to, tallest) = get(|win| (win.client_h, step.height(), win.tallest_client_h)).unwrap_or((SHORT_CLIENT_H, SHORT_CLIENT_H, TALL_CLIENT_H));
    let to = to.min(tallest);
    let ms = ui::motion_ms(GROW_MS);
    if (to - from).abs() < 0.5 || ms == 0 {
        set_client_height_keeping_the_top(window, to);
        return;
    }
    let _ = set(|win| win.grow = Some(Grow { started: Instant::now(), from, to, ms }));
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(window), GROW_TIMER, 10, None) };
}

pub(super) fn go(step: Step) {
    let Some(window) = hwnd() else { return };
    if is_recording() {
        stop_recording();
    }
    start_fresh_on(step);
    grow_from_the_top_edge_to(window, step);
    layout();
    reveal_focus();
}

pub(super) fn set_client_height_keeping_the_top(window: HWND, client_h: f32) {
    let (outer_w, outer_h) = outer_size_for_client(window, CLIENT_W, client_h);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(window, None, 0, 0, outer_w, outer_h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
}

pub(super) fn stop_growing(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(window), GROW_TIMER); }
}

pub(super) fn grow_tick(window: HWND) {
    let Some(Grow { started, from, to, ms }) = get(|win| win.grow).flatten() else {
        stop_growing(window);
        return;
    };
    let progress = (started.elapsed().as_secs_f32() * 1000.0 / ms as f32).min(1.0);
    let eased = 1.0 - (1.0 - progress).powi(3);
    set_client_height_keeping_the_top(window, from + (to - from) * eased);
    if progress >= 1.0 {
        let _ = set(|win| win.grow = None);
        stop_growing(window);
    }
}

pub(super) fn next_step(back: bool) -> Option<Step> {
    get(|win| {
        let list = steps_shown(win);
        let at = list.iter().position(|step| *step == win.step)?;
        if back { at.checked_sub(1).map(|before| list[before]) } else { list.get(at + 1).copied() }
    })
    .flatten()
}

#[cfg(test)]
mod tests;
