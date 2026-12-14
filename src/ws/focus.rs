use super::*;

pub(super) fn focus(window: HWND) {
    if hung(window) {
        return;
    }
    let _ = win::set_foreground_window(window);
    if win::is_iconic(window).as_bool() {
        let _ = win::show_window(window, SW_RESTORE);
    }
}

pub fn show_desktop() {
    let (hmonitor, name) = under_mouse();
    let mut state = lock_state();
    let id = screen_id_of(&mut state, &name);
    let monitor = monitor_mut(&mut state, &id);
    if monitor.minimized_by_show_desktop.is_empty() {
        minimize_shown_windows(monitor, hmonitor, &name);
    } else {
        bring_back_still_minimized(monitor, &name);
    }
}

fn bring_back_still_minimized(monitor: &mut Monitor, name: &str) {
    let still_minimized: Vec<HWND> = std::mem::take(&mut monitor.minimized_by_show_desktop)
        .into_iter()
        .map(|raw| HWND(raw as *mut _))
        .filter(|&window| win::is_window(Some(window)).as_bool() && win::is_iconic(window).as_bool())
        .collect();
    let bottom_first = still_minimized.iter().rev();
    for &window in bottom_first {
        focus(window);
    }
    info!("show desktop: {name}, {} window(s) back", still_minimized.len());
}

fn minimize_shown_windows(monitor: &mut Monitor, hmonitor: HMONITOR, name: &str) {
    let to_minimize: Vec<HWND> = app_windows_on(hmonitor).into_iter().filter(|&window| !win::is_iconic(window).as_bool() && !hung(window)).collect();
    let focused = win::get_foreground_window();
    for &window in &to_minimize {
        let _ = win::show_window(window, SW_SHOWMINNOACTIVE);
    }
    if to_minimize.contains(&focused) {
        let _ = win::set_foreground_window(win::get_shell_window());
    }
    monitor.minimized_by_show_desktop = to_minimize.iter().map(|window| window.0 as isize).collect();
    info!("show desktop: {name}, {} window(s) minimized", to_minimize.len());
}

pub(super) fn unminimized_top_first_under_mouse() -> (String, Vec<HWND>) {
    let (hmonitor, name) = under_mouse();
    (name, app_windows_on(hmonitor).into_iter().filter(|&window| !win::is_iconic(window).as_bool()).collect())
}

pub fn app_next() {
    let (name, stack) = unminimized_top_first_under_mouse();
    let Some(&window) = stack.last() else {
        return info!("app_next: no window on {name}");
    };
    focus(window);
    info!("app_next: {} on {name}", who(window));
}

pub fn app_previous() {
    let (name, stack) = unminimized_top_first_under_mouse();
    let Some(&top) = stack.first() else {
        return info!("app_previous: no window on {name}");
    };
    let next = stack.get(1).copied().unwrap_or(top);
    if next != top && !hung(top) {
        let _ = win::set_window_pos(top, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    focus(next);
    info!("app_previous: {} on {name}", who(next));
}

pub struct Popup {
    pub mon: HMONITOR,
    pub card: Card,
    pub hwnd: HWND,
    pub ws: usize,
}

pub fn attention(window: HWND) -> Option<Popup> {
    if !settings::get().attention_enabled {
        return None;
    }
    let mut state = lock_state();
    let root_owner = win::get_ancestor(window, GA_ROOTOWNER);
    let (raw, (id, workspace)) = [window, root_owner].into_iter().filter(|w| !w.is_invalid()).find_map(|w| Some((w.0 as isize, hidden_on(&state, w.0 as isize)?)))?;
    if !state.flashed_while_hidden.insert(raw) {
        return None;
    }
    let hwnd = HWND(raw as *mut _);
    info!("attention: {} wants you on {id}, workspace {}", who(hwnd), workspace + 1);
    let hmonitor = hmonitor_of(&state, &id)?;
    let active = state.monitors.get(&id).map_or(0, |monitor| monitor.active);
    Some(Popup { mon: hmonitor, card: card(&state, &id, active, settings::get().count_for(&id)), hwnd, ws: workspace })
}

pub fn wanted() -> Vec<(String, usize, HWND)> {
    if !settings::get().attention_enabled {
        return vec![];
    }
    let state = lock_state();
    state.flashed_while_hidden
        .iter()
        .filter_map(|&window| {
            let (id, workspace) = hidden_on(&state, window)?;
            let screen = state.present.iter().find(|screen| screen.id == id)?;
            Some((screen.device.clone(), workspace, HWND(window as *mut _)))
        })
        .collect()
}

pub fn forget_wants() {
    lock_state().flashed_while_hidden.clear();
}

pub(super) fn hidden_on(state: &State, raw: isize) -> Option<(String, usize)> {
    state.monitors.iter().find_map(|(screen_id, monitor)| Some((screen_id.clone(), monitor.hidden.iter().position(|l| l.contains(&raw))?)))
}
