use super::*;

pub(super) fn card(state: &State, id: &str, active: usize, count: usize) -> Card {
    let current = settings::get();
    let wants = state.monitors.get(id).filter(|_| current.attention_enabled).map_or_else(Vec::new, |monitor| {
        (0..monitor.hidden.len()).filter(|&workspace| monitor.hidden[workspace].iter().any(|window| state.flashed_while_hidden.contains(window))).collect()
    });
    let screen = (state.present.len() > 1 && current.indicator_screen_name).then(|| label(state, id));
    Card { screen_id: id.to_string(), wants, names: names_of(id, count), ..Card::new(active, count, screen) }
}

pub fn show_indicator(hmonitor: HMONITOR) {
    let shown_card = {
        let mut state = lock_state();
        let id = screen_id_of(&mut state, &device_name(hmonitor));
        let active = monitor_mut(&mut state, &id).active;
        card(&state, &id, active, settings::get().count_for(&id))
    };
    indicator::show(hmonitor, shown_card);
}

pub(crate) fn under_mouse() -> (HMONITOR, String) {
    let mut cursor = POINT::default();
    let _ = win::get_cursor_pos(&mut cursor);
    let hmonitor = win::monitor_from_point(cursor, MONITOR_DEFAULTTONEAREST);
    (hmonitor, device_name(hmonitor))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Keys,
    Pointer,
}

pub(super) fn pick<T>(from: Source, act_on: settings::ActOn, focus: impl FnOnce() -> Option<T>, last: impl FnOnce() -> Option<T>, mouse: impl FnOnce() -> T) -> T {
    if from == Source::Pointer || act_on == settings::ActOn::Mouse {
        return mouse();
    }
    focus().or_else(last).unwrap_or_else(mouse)
}

pub(super) fn focused_screen() -> Option<HMONITOR> {
    let focused = win::get_foreground_window();
    let class = class_name(focused);
    if is_desktop(focused, win::get_shell_window(), &class) || matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return None;
    }
    let hmonitor = win::monitor_from_window(focused, MONITOR_DEFAULTTONULL);
    (!hmonitor.is_invalid()).then_some(hmonitor)
}

pub(crate) fn target(from: Source) -> (HMONITOR, String) {
    let on = |hmonitor: HMONITOR| (hmonitor, device_name(hmonitor));
    let last = || {
        let state = lock_state();
        state.last_acted_on.as_deref().and_then(|id| hmonitor_of(&state, id))
    };
    pick(from, settings::get().act_on, || focused_screen().map(on), || last().map(on), under_mouse)
}

pub fn step_target(active: usize, direction: isize, count: usize) -> usize {
    (active as isize + direction).rem_euclid(count as isize) as usize
}

pub fn switch(direction: isize, from: Source) {
    let (hmonitor, device) = target(from);
    let mut state = lock_state();
    let name = screen_id_of(&mut state, &device);
    let count = settings::get().count_for(&name);
    let active = monitor_mut(&mut state, &name).active;
    let target = step_target(active, direction, count);
    if target == active {
        indicator::show(hmonitor, card(&state, &name, active, count));
        return;
    }
    switch_to(&mut state, hmonitor, &name, target, None, None, IndicatorShows::Card);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Jump {
    Missing,
    Stay,
    Back(usize),
    Go(usize),
}

pub(super) fn jump_target(monitor: &Monitor, index: usize, count: usize, jump_back: bool) -> Jump {
    if index >= count {
        return Jump::Missing;
    }
    if index != monitor.active {
        return Jump::Go(index);
    }
    match jump_back.then(|| monitor.back_target(count)).flatten() {
        Some(workspace) => Jump::Back(workspace),
        None => Jump::Stay,
    }
}

pub fn jump(index: usize, from: Source) {
    let (hmonitor, device) = target(from);
    let mut state = lock_state();
    let name = screen_id_of(&mut state, &device);
    let count = settings::get().count_for(&name);
    let monitor = monitor_mut(&mut state, &name);
    let active = monitor.active;
    match jump_target(monitor, index, count, settings::get().jump_back) {
        Jump::Missing => {
            info!("jump: no workspace {} ({count} workspaces)", index + 1);
            indicator::show(hmonitor, card(&state, &name, active, count).with(Says::NoWorkspace { n: index + 1 }));
        }
        Jump::Stay => indicator::show(hmonitor, card(&state, &name, active, count)),
        Jump::Back(target) => {
            if switch_to(&mut state, hmonitor, &name, target, None, None, IndicatorShows::Card) == Switch::Switched {
                info!("jump: {name} already on workspace {}, back to {}/{count}", index + 1, target + 1);
            }
        }
        Jump::Go(target) => {
            switch_to(&mut state, hmonitor, &name, target, None, None, IndicatorShows::Card);
        }
    }
}

pub fn back(from: Source) {
    let (hmonitor, device) = target(from);
    let mut state = lock_state();
    let name = screen_id_of(&mut state, &device);
    let count = settings::get().count_for(&name);
    let monitor = monitor_mut(&mut state, &name);
    let active = monitor.active;
    let Some(target) = monitor.back_target(count) else {
        info!("back: {name} has no last workspace");
        return indicator::show(hmonitor, card(&state, &name, active, count));
    };
    if switch_to(&mut state, hmonitor, &name, target, None, None, IndicatorShows::Card) == Switch::Switched {
        info!("back: {name} -> workspace {}/{count}", target + 1);
    }
}

static LATEST_FOREGROUND_EVENT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn heard_foreground(hwnd: HWND) {
    LATEST_FOREGROUND_EVENT.store(hwnd.0 as isize, Ordering::Relaxed);
}

pub(super) fn still_current(event: RawWindow, latest_event: RawWindow, foreground: RawWindow) -> bool {
    event == foreground || event == latest_event
}

pub fn follow(hwnd: HWND) {
    if !still_current(hwnd.0 as isize, LATEST_FOREGROUND_EVENT.load(Ordering::Relaxed), win::get_foreground_window().0 as isize) {
        return;
    }
    let mut state = lock_state();
    let owner = win::get_ancestor(hwnd, GA_ROOTOWNER);
    let found = [hwnd, owner].into_iter().find_map(|window| {
        state.monitors.iter().find_map(|(id, monitor)| Some((window, id.clone(), monitor.hidden.iter().position(|l| l.contains(&(window.0 as isize)))?)))
    });
    let Some((window, name, workspace)) = found else { return };
    let hmonitor = hmonitor_of(&state, &name);
    let window_and_owner = [hwnd.0 as isize, owner.0 as isize];
    match follow_verdict(&state, window_and_owner, &name, workspace, cloaked(window), hmonitor.is_some(), Instant::now()) {
        Follow::RuleHid { from } => {
            let app = who(hwnd);
            info!("follow: a rule hid {app} and it has not been shown yet, ignored");
            let hmonitor = hmonitor_of(&state, &from).unwrap_or_else(|| win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST));
            focus_off(&app, hmonitor);
        }
        Follow::NotOurs => {}
        Follow::JustRestored => info!("follow: restore just hid {}, ignored", who(hwnd)),
        Follow::JustSent => info!("follow: just sent {}, ignored", who(hwnd)),
        Follow::NoScreen => warn!("follow: {name} not found, ignored {}", who(hwnd)),
        Follow::JustLeft => info!("follow: {name} just left workspace {}, ignored {}", workspace + 1, who(hwnd)),
        Follow::Cooling => info!("follow: {name} cooling down, ignored {}", who(hwnd)),
        Follow::Go => {
            let Some(hmonitor) = hmonitor else { return };
            let app = who(hwnd);
            let note = Says::Followed { app: crate::finder::names::app_name(hwnd).unwrap_or_default() };
            if switch_to(&mut state, hmonitor, &name, workspace, Some(hwnd), None, IndicatorShows::CardWith(note)) == Switch::Switched {
                state.monitors.get_mut(&name).expect("switch_to keeps the monitor").last_follow = Some(Instant::now());
                info!("follow: {name} -> workspace {}/{} for {app}", workspace + 1, settings::get().count_for(&name));
            }
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Follow {
    RuleHid { from: String },
    NotOurs,
    JustRestored,
    JustSent,
    NoScreen,
    JustLeft,
    Cooling,
    Go,
}

pub(super) fn follow_verdict(state: &State, window_and_owner: [isize; 2], name: &str, workspace: usize, cloak: u32, found: bool, now: Instant) -> Follow {
    let cloaked_at_all = cloak != 0;
    if cloaked_at_all
        && let Some(rule_hide) = window_and_owner.iter().find_map(|w| state.hidden_by_rule.get(w))
    {
        return Follow::RuleHid { from: rule_hide.from.clone() };
    }
    if cloak != CLOAKED_BY_THE_SHELL {
        return Follow::NotOurs;
    }
    let within = |t: Instant, limit: Duration| now.saturating_duration_since(t) < limit;
    let cooldown = Duration::from_millis(FOLLOW_COOLDOWN_MS);
    if window_and_owner.iter().any(|w| state.hidden_by_restore_at.get(w).is_some_and(|&t| within(t, IGNORE_FOCUS_OF_RESTORED_WINDOW_FOR))) {
        return Follow::JustRestored;
    }
    if state.last_stay_send.is_some_and(|(sent, t)| within(t, cooldown) && window_and_owner.contains(&sent)) {
        return Follow::JustSent;
    }
    if !found {
        return Follow::NoScreen;
    }
    let monitor = &state.monitors[name];
    if monitor.last_switch.is_some_and(|(t, left)| within(t, cooldown) && left == workspace) {
        return Follow::JustLeft;
    }
    if monitor.last_follow.is_some_and(|t| within(t, cooldown)) {
        return Follow::Cooling;
    }
    Follow::Go
}

pub(super) fn to_hide(unknown: bool, windows: impl FnOnce() -> Vec<HWND>, keep: Option<HWND>, pinned: &HashSet<isize>) -> Vec<HWND> {
    if unknown {
        return Vec::new();
    }
    windows().into_iter().filter(|&window| Some(window) != keep && !pinned.contains(&(window.0 as isize))).collect()
}

pub(super) fn is_desktop(focused: HWND, shell: HWND, class: &str) -> bool {
    focused.is_invalid() || focused == shell || matches!(class, "Progman" | "WorkerW")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum FocusAfter {
    Leave,
    Bring(HWND),
    Next(HWND),
    Desktop,
}

pub(super) fn focus_after(focus: Option<HWND>, fg_now: HWND, fg_hidden: bool, fg_desktop: bool, first: Option<HWND>) -> FocusAfter {
    match focus {
        Some(window) if fg_now != window => FocusAfter::Bring(window),
        Some(_) => FocusAfter::Leave,
        None if fg_hidden || fg_desktop => first.map_or(FocusAfter::Desktop, FocusAfter::Next),
        None => FocusAfter::Leave,
    }
}

pub(super) fn shown_after_failed_hide_with(mut cloak_state: impl FnMut() -> u32, uncloak: impl FnOnce()) -> bool {
    if cloak_state() != 0 {
        uncloak();
    }
    cloak_state() == 0
}

pub(super) fn shown_after_failed_hide(shell: &Shell, window: HWND) -> bool {
    shown_after_failed_hide_with(|| cloaked(window), || {
        let _ = shell.uncloak(window);
    })
}

pub(super) enum IndicatorShows {
    Card,
    CardWith(Says),
    Nothing,
}

pub(super) fn switch_to(state: &mut State, hmonitor: HMONITOR, name: &str, target: usize, focus: Option<HWND>, keep: Option<HWND>, indicator_shows: IndicatorShows) -> Switch {
    if hiding_allowed(state).is_none() {
        return Switch::Refused;
    }
    state.last_acted_on = Some(name.to_string());
    let count = settings::get().count_for(name);
    let active = monitor_mut(state, name).active;
    if target == active {
        return Switch::Already;
    }
    let shell = match Shell::new() {
        Ok(new_shell) => new_shell,
        Err(e) => {
            warn!("shell unavailable: {e}");
            return Switch::Refused;
        }
    };

    let focused = win::get_foreground_window();
    let desktop_focused = is_desktop(focused, win::get_shell_window(), &class_name(focused));
    let Some(focused_hidden) = hide_shown_workspace(state, &shell, hmonitor, name, active, keep, focused) else {
        return Switch::Refused;
    };
    let shown = show_target_workspace(state, &shell, name, target);
    let first = shown.first().map(|&raw| HWND(raw as *mut _));
    move_focus(focus_after(focus, win::get_foreground_window(), focused_hidden, desktop_focused, first));
    if crate::cloak::layout_unknown() {
        info!("{name}: workspace {}/{count} (hiding is off on this Windows)", target + 1);
    } else {
        info!("{name}: workspace {}/{count} ({} shown)", target + 1, shown.len());
    }
    let card = card(state, name, target, count);
    match indicator_shows {
        IndicatorShows::Card => indicator::show(hmonitor, card),
        IndicatorShows::CardWith(line) => indicator::show(hmonitor, card.with(line)),
        IndicatorShows::Nothing => {}
    }
    state.last_stay_send = None;
    save(state);
    Switch::Switched
}

fn hide_shown_workspace(state: &mut State, shell: &Shell, hmonitor: HMONITOR, name: &str, active: usize, keep: Option<HWND>, focused: HWND) -> Option<bool> {
    let hides_top_first = to_hide(crate::cloak::layout_unknown(), || app_windows_on(hmonitor), keep, &state.pinned);
    let list: Vec<(String, usize, isize)> = hides_top_first.iter().map(|window| (name.to_string(), active, window.0 as isize)).collect();
    let reading = ask_for_the_taskbar(state, hmonitor, name, &hides_top_first);
    if list_then_save(state, &list).is_err() {
        indicator::show(hmonitor, card(state, name, active, settings::get().count_for(name)).with(Says::NotSaved));
        return None;
    }
    remember_taskbar_order(state, shell, &hides_top_first, reading);
    Some(cloak_listed(state, shell, &hides_top_first, focused))
}

fn show_target_workspace(state: &mut State, shell: &Shell, name: &str, target: usize) -> Vec<RawWindow> {
    let shown = show_in_taskbar_order(state, shell, name, target);
    let monitor = state.monitors.get_mut(name).expect("made above");
    monitor.last_switch = Some((Instant::now(), monitor.active));
    monitor.active = target;
    shown_changed();
    monitor.minimized_by_show_desktop.clear();
    shown
}

pub(super) fn show_in_taskbar_order(state: &mut State, shell: &Shell, name: &str, workspace: usize) -> Vec<RawWindow> {
    let list = std::mem::take(&mut monitor_mut(state, name).hidden[workspace]);
    let (mut shown, mut still_hidden) = show_all(list, |raw| uncloak_with(raw, |window| shell.uncloak_before_its_taskbar_button(window)));
    let without_a_button = add_buttons_in_taskbar_order(shell, &state.taskbar_order, &shown);
    shown.retain(|raw| !without_a_button.contains(raw));
    still_hidden.extend(without_a_button);
    monitor_mut(state, name).hidden[workspace] = still_hidden;
    shown
}

pub(super) fn move_focus(after: FocusAfter) {
    match after {
        FocusAfter::Leave => {}
        FocusAfter::Bring(window) => {
            let _ = win::set_foreground_window(window);
            if win::get_foreground_window() != window {
                warn!("follow: could not focus {}", who(window));
            }
        }
        FocusAfter::Next(window) => {
            let _ = win::set_foreground_window(window);
        }
        FocusAfter::Desktop => {
            let _ = win::set_foreground_window(win::get_shell_window());
        }
    }
}

pub(super) fn cloak_listed(state: &mut State, shell: &Shell, hides: &[HWND], focused: HWND) -> bool {
    let Some(allowed) = hiding_allowed(state) else {
        return false;
    };
    let mut focused_hidden = false;
    #[cfg(feature = "drill")]
    let (mut done, half) = (0, hides.len().div_ceil(2));
    let bottom_first = hides.iter().enumerate().rev();
    for (place, &window) in bottom_first {
        match allowed.hide(shell, window) {
            Ok(()) => {
                focused_hidden |= window == focused;
                #[cfg(feature = "drill")]
                {
                    done += 1;
                    if done == 1 {
                        crate::drill::at(crate::drill::Stop::KillAfterHide);
                    }
                    if done == half {
                        crate::drill::at(crate::drill::Stop::PauseMidSwitch);
                    }
                }
            }
            Err(_) if crate::cloak::layout_unknown() => {
                for window in &hides[..=place] {
                    unlist(state, window.0 as isize);
                }
                break;
            }
            Err(e) => {
                if shown_after_failed_hide(shell, window) {
                    unlist(state, window.0 as isize);
                }
                warn!("cloak {:?} failed: {e}", window.0);
            }
        }
    }
    focused_hidden
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Switch {
    Switched,
    Already,
    Refused,
}

pub(super) fn show_all(list: Vec<isize>, mut show: impl FnMut(isize) -> Option<bool>) -> (Vec<isize>, Vec<isize>) {
    let (mut shown, mut stuck) = (Vec::new(), Vec::new());
    for raw in list {
        match show(raw) {
            Some(true) => shown.push(raw),
            Some(false) => stuck.push(raw),
            None => {}
        }
    }
    (shown, stuck)
}

pub(super) fn uncloak(shell: &Shell, raw: isize) -> Option<bool> {
    uncloak_with(raw, |window| shell.uncloak(window))
}

fn uncloak_with(raw: isize, show: impl FnOnce(HWND) -> windows::core::Result<()>) -> Option<bool> {
    let window = HWND(raw as *mut _);
    if !win::is_window(Some(window)).as_bool() {
        return None;
    }
    if crate::cloak::layout_unknown() {
        return Some(false);
    }
    Some(show(window).inspect_err(|e| if !crate::cloak::layout_unknown() { error!("uncloak {raw:#x} failed: {e}, kept to try again") }).is_ok())
}

pub fn show_workspace(device: &str, workspace: usize) {
    let Some(hmonitor) = monitor_named(device) else { return warn!("overview: {device} not found") };
    let mut state = lock_state();
    let id = screen_id_of(&mut state, device);
    if workspace >= settings::get().count_for(&id) {
        return;
    }
    switch_to(&mut state, hmonitor, &id, workspace, None, None, IndicatorShows::Nothing);
}

#[cfg(test)]
mod tests;
