use super::*;

pub(super) struct RuleMoved {
    pub(super) target: String,
    pub(super) spot: Spot,
    pub(super) until: Instant,
    pub(super) puts: u8,
}

pub(super) struct RuleHidden {
    pub(super) at: Instant,
    pub(super) recloaks: u8,
    pub(super) from: String,
}

pub fn mark_every_window_shown_once() {
    let all: Vec<(isize, u32)> = top_level().into_iter().map(|window| (window.0 as isize, pid_of(window))).collect();
    lock_state().shown_once_while_rules_exist.extend(all);
}

pub fn forget_shown_once() {
    let mut state = lock_state();
    state.shown_once_while_rules_exist.clear();
    state.moved_by_rule.clear();
}

pub fn first_show(window: HWND) -> bool {
    lock_state().shown_once_while_rules_exist.insert((window.0 as isize, pid_of(window)))
}

pub fn place_new(window: HWND, rule: &settings::Rule, name: String, shown: Option<u32>) {
    let note = place_in(&mut lock_state(), window, rule, name, shown);
    if let Some((hmonitor, card)) = note {
        indicator::show(hmonitor, card);
    }
}

pub(super) fn place_in(state: &mut State, window: HWND, rule: &settings::Rule, name: String, shown: Option<u32>) -> Option<(HMONITOR, Card)> {
    let (app, workspace, raw) = (who(window), rule.workspace, window.0 as isize);
    hiding_allowed(state)?;
    if crate::cloak::layout_unknown() {
        info!("apps: {app} opened where Windows put it: hiding is off on this Windows");
        return None;
    }
    let opened_on_hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST);
    let from = screen_id_of(state, &device_name(opened_on_hmonitor));
    let target = rule.screen.clone().unwrap_or_else(|| from.clone());
    let count = settings::get().count_for(&target);
    if workspace >= count {
        info!("apps: {app} opened where Windows put it: its rule's workspace {} waits, {target} has {count}", workspace + 1);
        return None;
    }
    let (landing, away) = landing_screen(state, &target, &app)?;
    let landing_count = settings::get().count_for(&landing.id);
    let landing_workspace = if away { fold_ws(workspace, landing_count) } else { workspace };
    let spot_now = spot_of(window);
    let opened_on_area = work_area(opened_on_hmonitor);
    let spot = Spot { rect: remap(opened_on_area, landing.area, spot_now.rect), state: spot_now.state };
    let was_focused = win::get_foreground_window() == window;
    let hide = state.monitors.entry(landing.id.clone()).or_insert_with(|| Monitor::of_present(&landing)).active != landing_workspace;
    let mut how = String::from("visible");
    if hide {
        how = hide_where_it_lands(state, window, &landing.id, landing_workspace, shown, &app)?;
        state.hidden_by_rule.insert(raw, RuleHidden { at: Instant::now(), recloaks: 0, from: from.clone() });
        if was_focused {
            focus_off(&app, opened_on_hmonitor);
        }
    }
    if landing.id != from {
        if !hung(window)
            && let Err(e) = put(window, spot)
        {
            warn!("apps: could not move {app} to {}: {e}", landing.name);
        }
        state.moved_by_rule.insert(raw, RuleMoved { target: landing.id.clone(), spot, until: Instant::now() + WATCH_RULE_MOVED_WINDOW_FOR, puts: 0 });
    }
    if away && let Some(home) = state.monitors.get(&target) {
        let spot = Spot { rect: remap(opened_on_area, home.last_work_area, spot_now.rect), state: spot_now.state };
        state.away.insert(raw, Away { home: target.clone(), ws: workspace, spot, pinned: false, pid: pid_of(window) });
    }
    let waits = if away { format!(", waiting for {}", state.monitors.get(&target).map_or(target.as_str(), |monitor| monitor.name.as_str())) } else { String::new() };
    info!("apps: {app} -> {} workspace {}/{landing_count}, {how}{waits}", landing.name, landing_workspace + 1);
    save(state);
    let active = state.monitors.get(&landing.id).map_or(0, |monitor| monitor.active);
    let hmonitor = monitor_named(&landing.device)?;
    hide.then(|| (hmonitor, card(state, &landing.id, active, landing_count).with(Says::Opened { app: name, to: landing_workspace })))
}

fn landing_screen(state: &State, target: &str, app: &str) -> Option<(Screen, bool)> {
    if let Some(screen) = state.present.iter().find(|screen| screen.id == target) {
        return Some((screen.clone(), false));
    }
    if !state.monitors.contains_key(target) {
        warn!("apps: {app} opened where Windows put it: its rule's screen {target} is one des-k has never seen");
        return None;
    }
    let Some(main_display) = state.present.iter().find(|screen| screen.primary) else {
        warn!("apps: {app} opened where Windows put it: no main display to wait on");
        return None;
    };
    Some((main_display.clone(), true))
}

fn hide_where_it_lands(state: &mut State, window: HWND, landing_id: &str, landing_workspace: usize, shown: Option<u32>, app: &str) -> Option<String> {
    let raw = window.0 as isize;
    let Ok(shell) = Shell::new() else {
        warn!("apps: {app} opened where Windows put it: the shell is not available");
        return None;
    };
    if list_then_save(state, &[(landing_id.to_string(), landing_workspace, raw)]).is_err() {
        return None;
    }
    match hide_new(state, &shell, window) {
        Ok(retries) => Some(match shown {
            Some(shown_at) => format!("hidden {} ms after it showed, {retries} retries", win::get_tick_count().wrapping_sub(shown_at)),
            None => format!("hidden, open since before des-k started, {retries} retries"),
        }),
        Err(e) => {
            if cloaked(window) == 0 {
                unlist(state, raw);
            }
            save(state);
            warn!("apps: {app} opened where Windows put it: could not hide it ({e})");
            None
        }
    }
}

pub(super) fn focus_off(app: &str, hmonitor: HMONITOR) {
    let next = app_windows_on(hmonitor).first().copied().unwrap_or(win::get_shell_window());
    keys::let_des_k_move_focus();
    if !win::set_foreground_window(next).as_bool() {
        warn!("apps: could not move focus off {app}");
    }
}

pub fn hold_rule_hide(window: HWND) {
    if crate::cloak::layout_unknown() {
        return;
    }
    let mut guard = lock_state();
    let state = &mut *guard;
    if hiding_allowed(state).is_none() {
        return;
    }
    let raw = window.0 as isize;
    let Some(rule_hide) = state.hidden_by_rule.get(&raw) else { return };
    if rule_hide.at.elapsed() >= HOLD_FOR || !win::is_window(Some(window)).as_bool() || cloaked(window) != 0 {
        return;
    }
    let Some((id, workspace)) = hidden_on(state, raw) else { return };
    let (recloaks, from, app) = (rule_hide.recloaks, rule_hide.from.clone(), who(window));
    let held = recloaks < RECLOAKS
        && match Shell::new() {
            Ok(shell) => hide_new(state, &shell, window).inspect_err(|e| warn!("apps: could not hide {app} again: {e}")).is_ok(),
            Err(e) => {
                warn!("apps: could not hide {app} again: {e}");
                false
            }
        };
    if !held {
        if cloaked(window) != 0 {
            return;
        }
        if let Some(monitor) = state.monitors.get_mut(&id) {
            monitor.hidden[workspace].retain(|&w| w != raw);
        }
        state.hidden_by_rule.remove(&raw);
        state.away.remove(&raw);
        if recloaks >= RECLOAKS {
            warn!("apps: Windows showed {app} again a fourth time, left visible and off workspace {}", workspace + 1);
        } else {
            warn!("apps: {app} left visible and off workspace {}", workspace + 1);
        }
        return save(state);
    }
    if let Some(rule_hide) = state.hidden_by_rule.get_mut(&raw) {
        rule_hide.recloaks += 1;
    }
    let focused = win::get_foreground_window();
    if focused == window || win::get_ancestor(focused, GA_ROOTOWNER) == window {
        let hmonitor = hmonitor_of(state, &from).unwrap_or_else(|| win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST));
        focus_off(&app, hmonitor);
    }
    info!("apps: Windows showed {app} again, hidden again ({}/{RECLOAKS})", recloaks + 1);
}

pub(super) fn hide_new(state: &State, shell: &Shell, window: HWND) -> windows::core::Result<u32> {
    const NO_VIEW: windows::core::HRESULT = windows::core::HRESULT(0x8002802Bu32 as i32);
    let Some(allowed) = hiding_allowed(state) else {
        return Err(windows::Win32::Foundation::E_ABORT.into());
    };
    let mut retries = 0;
    loop {
        match allowed.hide(shell, window) {
            Ok(()) => return Ok(retries),
            Err(e) if cloaked(window) != 0 => {
                shown_after_failed_hide(shell, window);
                return Err(e);
            }
            Err(e) if e.code() == NO_VIEW && retries < NEW_TRIES && win::is_window(Some(window)).as_bool() => {
                std::thread::sleep(NEW_RETRY);
                retries += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

pub fn watching_rule_moved_windows() -> bool {
    !lock_state().moved_by_rule.is_empty()
}

pub fn put_back_rule_moved_windows() -> bool {
    let mut guard = lock_state();
    let state = &mut *guard;
    if hiding_allowed(state).is_none() {
        state.moved_by_rule.clear();
        return false;
    }
    let raws: Vec<isize> = state.moved_by_rule.keys().copied().collect();
    for raw in raws {
        let window = HWND(raw as *mut _);
        let Some(moved) = state.moved_by_rule.get(&raw) else { continue };
        let (target, spot, puts) = (moved.target.clone(), moved.spot, moved.puts);
        if Instant::now() >= moved.until || !win::is_window(Some(window)).as_bool() {
            state.moved_by_rule.remove(&raw);
            continue;
        }
        let now_on = win::monitor_from_window(window, MONITOR_DEFAULTTONULL);
        if now_on.is_invalid() || screen_id_of(state, &device_name(now_on)) == target {
            continue;
        }
        let app = who(window);
        if puts == MOST_PUT_BACKS_OF_RULE_MOVED_WINDOW {
            warn!("apps: {app} keeps moving itself off its rule's screen, left where it is");
            state.moved_by_rule.remove(&raw);
            continue;
        }
        if hung(window) {
            continue;
        }
        match put(window, spot) {
            Ok(()) => info!("apps: {app} moved itself off its rule's screen, put back ({}/{MOST_PUT_BACKS_OF_RULE_MOVED_WINDOW})", puts + 1),
            Err(e) => warn!("apps: could not put {app} back: {e}"),
        }
        if let Some(moved) = state.moved_by_rule.get_mut(&raw) {
            moved.puts += 1;
        }
    }
    !state.moved_by_rule.is_empty()
}
