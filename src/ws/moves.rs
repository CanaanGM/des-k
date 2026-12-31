use super::*;

fn focused_or_its_owner() -> HWND {
    win::get_ancestor(win::get_foreground_window(), GA_ROOTOWNER)
}

pub fn pin() {
    let window = focused_or_its_owner();
    match app_window(window) {
        Ok(()) => {}
        Err("left alone") => return alone::say_left_alone(&mut lock_state(), window, "pin"),
        Err(_) => return info!("pin: nothing to pin ({}, {})", who(window), class_name(window)),
    }
    let hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST);
    let mut state = lock_state();
    let name = screen_id_of(&mut state, &device_name(hmonitor));
    let count = settings::get().count_for(&name);
    state.last_acted_on = Some(name.clone());
    let raw = window.0 as isize;
    let pinned = !state.pinned.remove(&raw);
    if pinned {
        state.pinned.insert(raw);
    }
    claim(&mut state, raw, if pinned { "you pinned it" } else { "you unpinned it" });
    let active = monitor_mut(&mut state, &name).active;
    let how = if pinned { "pinned to every workspace".to_string() } else { format!("unpinned, stays on workspace {}", active + 1) };
    info!("pin: {} on {name} {how}", who(window));
    indicator::show(hmonitor, card(&state, &name, active, count).with(if pinned { Says::Pinned } else { Says::Unpinned }));
    save(&mut state);
}

pub enum To {
    Step(isize),
    Index(usize),
}

struct Send {
    window: HWND,
    raw: RawWindow,
    hmonitor: HMONITOR,
    screen: ScreenId,
    from: usize,
    target: usize,
    count: usize,
    app: String,
}

impl Send {
    fn line(&self, how: &str) -> String {
        format!("send: {} {} workspace {}/{} -> {}/{}, {how}", self.app, self.screen, self.from + 1, self.count, self.target + 1, self.count)
    }
}

pub fn send(to: To, follow: bool) {
    if crate::cloak::layout_unknown() {
        return info!("send: hiding is off on this Windows, nothing sent");
    }
    let mut state = lock_state();
    let Some(allowed) = hiding_allowed(&state) else {
        return;
    };
    let repeat = repeat_of_last_stay_send(&state, follow);
    let is_repeat = repeat.is_some();
    let (window, hmonitor, screen, from) = match repeat {
        Some((raw, screen, from)) => {
            let Some(hmonitor) = hmonitor_of(&state, &screen) else {
                return warn!("send: {screen} not found");
            };
            (HWND(raw as *mut _), hmonitor, screen, from)
        }
        None => {
            let window = focused_or_its_owner();
            match app_window(window) {
                Ok(()) => {}
                Err("left alone") => return alone::say_left_alone(&mut state, window, "send"),
                Err(_) => return info!("send: nothing to send ({}, {})", who(window), class_name(window)),
            }
            let hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST);
            let screen = screen_id_of(&mut state, &device_name(hmonitor));
            let from = monitor_mut(&mut state, &screen).active;
            (window, hmonitor, screen, from)
        }
    };
    state.last_acted_on = Some(screen.clone());
    let count = settings::get().count_for(&screen);
    let target = match to {
        To::Step(direction) => step_target(from, direction, count),
        To::Index(index) if index < count => index,
        To::Index(index) => {
            info!("send: no workspace {} ({count} workspaces)", index + 1);
            return indicator::show(hmonitor, card(&state, &screen, state.monitors[&screen].active, count).with(Says::NoWorkspace { n: index + 1 }));
        }
    };
    let plan = Send { window, raw: window.0 as isize, hmonitor, screen, from, target, count, app: who(window) };
    if !is_repeat && target == from {
        return say_already_there(&mut state, &plan);
    }
    if follow {
        return send_and_follow(&mut state, &plan);
    }
    send_and_stay(&mut state, allowed, &plan, is_repeat);
}

fn repeat_of_last_stay_send(state: &State, follow: bool) -> Option<(RawWindow, ScreenId, usize)> {
    let recent = |at: Instant| at.elapsed() < Duration::from_millis(FOLLOW_COOLDOWN_MS);
    state
        .last_stay_send
        .filter(|&(raw, at)| !follow && recent(at) && win::is_window(Some(HWND(raw as *mut _))).as_bool())
        .and_then(|(raw, _)| state.monitors.iter().find_map(|(id, monitor)| Some((raw, id.clone(), monitor.hidden.iter().position(|list| list.contains(&raw))?))))
}

fn say_already_there(state: &mut State, plan: &Send) {
    let (app, screen) = (&plan.app, &plan.screen);
    if state.pinned.remove(&plan.raw) {
        info!("send: {app} unpinned, it goes to one workspace");
    }
    info!("send: {app} already on {screen} workspace {}/{}", plan.from + 1, plan.count);
    indicator::show(plan.hmonitor, card(state, screen, plan.from, plan.count).with(Says::Already));
}

fn unpin_and_claim_sent(state: &mut State, plan: &Send) -> bool {
    let unpinned = state.pinned.remove(&plan.raw);
    if unpinned {
        info!("send: {} unpinned, it goes to one workspace", plan.app);
    }
    claim(state, plan.raw, "you sent it");
    comes_last_on_the_taskbar(state, plan.raw);
    unpinned
}

fn send_and_follow(state: &mut State, plan: &Send) {
    let marked = state.pinned.contains(&plan.raw) || state.away.contains_key(&plan.raw);
    if switch_to(state, plan.hmonitor, &plan.screen, plan.target, Some(plan.window), Some(plan.window), IndicatorShows::Card) == Switch::Switched {
        unpin_and_claim_sent(state, plan);
        info!("{}", plan.line("follow"));
        if marked {
            save(state);
        }
    }
}

fn send_and_stay(state: &mut State, allowed: HidingAllowed, plan: &Send, is_repeat: bool) {
    let shell = || Shell::new().inspect_err(|e| warn!("shell unavailable: {e}")).ok();
    let (window, raw, screen, app) = (plan.window, plan.raw, &plan.screen, &plan.app);
    let active = state.monitors[screen].active;
    let unpinned;
    if !is_repeat {
        let Some(shell) = shell() else { return };
        if list_then_save(state, &[(screen.clone(), plan.target, raw)]).is_err() {
            return indicator::show(plan.hmonitor, card(state, screen, active, plan.count).with(Says::NotSaved));
        }
        if let Err(e) = allowed.hide(&shell, window) {
            if shown_after_failed_hide(&shell, window) {
                unlist(state, raw);
            }
            save(state);
            return warn!("send: could not hide {app}: {e}");
        }
        #[cfg(feature = "drill")]
        crate::drill::at(crate::drill::Stop::KillAfterSend);
        unpinned = unpin_and_claim_sent(state, plan);
        let next = app_windows_on(plan.hmonitor).first().copied().unwrap_or(win::get_shell_window());
        let _ = win::set_foreground_window(next);
    } else if plan.target == active {
        let Some(shell) = shell() else { return };
        if let Err(e) = shell.uncloak(window) {
            return error!("send: could not show {app}: {e}");
        }
        unpinned = unpin_and_claim_sent(state, plan);
        state.monitors.get_mut(screen).expect("found above").hidden[plan.from].retain(|&listed| listed != raw);
        let _ = win::set_foreground_window(window);
    } else {
        unpinned = unpin_and_claim_sent(state, plan);
        let monitor = state.monitors.get_mut(screen).expect("found above");
        monitor.hidden[plan.from].retain(|&listed| listed != raw);
        monitor.hidden[plan.target].insert(0, raw);
    }
    state.monitors.get_mut(screen).expect("found above").minimized_by_show_desktop.clear();
    state.last_stay_send = Some((raw, Instant::now()));
    let said = if plan.target == active { Says::SentBack } else { Says::Sent { to: plan.target, unpinned } };
    indicator::show(plan.hmonitor, card(state, screen, active, plan.count).with(said));
    info!("{}", plan.line("stay"));
    save(state);
}

#[derive(Debug, PartialEq)]
pub enum Miss {
    Gone,
    CantMove,
    Unplugged,
}

pub(super) fn work_area(hmonitor: HMONITOR) -> RECT {
    let mut monitor_info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = win::get_monitor_info(hmonitor, &mut monitor_info);
    monitor_info.rcWork
}

pub fn go_to(hwnd: HWND) -> Result<(), Miss> {
    if !win::is_window(Some(hwnd)).as_bool() {
        return Err(Miss::Gone);
    }
    let mut state = lock_state();
    let app = who(hwnd);
    let (name, workspace) = match hidden_on(&state, hwnd.0 as isize) {
        Some((name, workspace)) => {
            let Some(hmonitor) = hmonitor_of(&state, &name) else { return Err(Miss::Unplugged) };
            if switch_to(&mut state, hmonitor, &name, workspace, Some(hwnd), None, IndicatorShows::Card) == Switch::Refused {
                return Err(Miss::CantMove);
            }
            (name, workspace)
        }
        None => {
            let name = screen_id_of(&mut state, &device_name(win::monitor_from_window(hwnd, MONITOR_DEFAULTTONEAREST)));
            let workspace = state.monitors.get(&name).map_or(0, |monitor| monitor.active);
            (name, workspace)
        }
    };
    focus(hwnd);
    info!("finder: -> {app} ({name} workspace {})", workspace + 1);
    Ok(())
}

pub fn bring(hwnd: HWND, device: &str) -> Result<(), Miss> {
    show_on(hwnd, device, true, "finder")
}

pub(super) fn show_on(hwnd: HWND, device: &str, activate: bool, asked_by: &str) -> Result<(), Miss> {
    if !win::is_window(Some(hwnd)).as_bool() {
        return Err(Miss::Gone);
    }
    let mut state = lock_state();
    let raw = hwnd.0 as isize;
    let app = who(hwnd);
    let hidden = hidden_on(&state, raw);
    if let Some((id, _)) = &hidden
        && !state.present.iter().any(|screen| &screen.id == id)
    {
        return Err(Miss::Unplugged);
    }
    let from = match &hidden {
        Some((id, _)) => state.monitors[id].device.clone().unwrap_or_else(|| id.clone()),
        None => device_name(win::monitor_from_window(hwnd, MONITOR_DEFAULTTONEAREST)),
    };
    let land = |window: HWND| if activate { focus(window) } else { raise(window) };
    if hidden.is_none() && from == device {
        land(hwnd);
        return Ok(());
    }
    let shell = Shell::new().map_err(|e| {
        warn!("{asked_by}: shell unavailable: {e}");
        Miss::CantMove
    })?;
    if from != device {
        let (Some(old), Some(new)) = (monitor_named(&from), monitor_named(device)) else {
            warn!("{asked_by}: {from} or {device} not found");
            return Err(Miss::CantMove);
        };
        if let Err(e) = move_to(hwnd, old, new) {
            warn!("{asked_by}: could not move {app}: {e}");
            return Err(Miss::CantMove);
        }
    }
    if let Some((id, workspace)) = &hidden {
        if let Err(e) = shell.uncloak(hwnd) {
            error!("{asked_by}: could not show {app}: {e}");
            return Err(Miss::CantMove);
        }
        state.monitors.get_mut(id).expect("found above").hidden[*workspace].retain(|&listed| listed != raw);
    }
    claim(&mut state, raw, &format!("you brought it to {device}"));
    comes_last_on_the_taskbar(&mut state, raw);
    land(hwnd);
    info!("{asked_by}: brought {app} to {device}");
    save(&mut state);
    Ok(())
}

pub(super) fn raise(window: HWND) {
    if hung(window) {
        return;
    }
    if win::is_iconic(window).as_bool() {
        let _ = win::show_window(window, SW_SHOWNOACTIVATE);
    }
    let _ = win::set_window_pos(window, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

pub fn place(hwnd: HWND, device: &str, workspace: usize) -> Result<(), Miss> {
    let count = views::count(device);
    if workspace >= count {
        return Err(Miss::CantMove);
    }
    if workspace == active(device) {
        return show_on(hwnd, device, false, "overview");
    }
    if !win::is_window(Some(hwnd)).as_bool() {
        return Err(Miss::Gone);
    }
    let mut state = lock_state();
    let Some(allowed) = hiding_allowed(&state) else {
        return Err(Miss::CantMove);
    };
    let raw = hwnd.0 as isize;
    let app = who(hwnd);
    let hidden = hidden_on(&state, raw);
    if hidden.as_ref().is_some_and(|(id, hidden_workspace)| id == device && *hidden_workspace == workspace) {
        return Ok(());
    }
    let from = match &hidden {
        Some((id, _)) => state.monitors[id].device.clone().unwrap_or_else(|| id.clone()),
        None => device_name(win::monitor_from_window(hwnd, MONITOR_DEFAULTTONEAREST)),
    };
    let shell = Shell::new().map_err(|e| {
        warn!("overview: shell unavailable: {e}");
        Miss::CantMove
    })?;
    let id = screen_id_of(&mut state, device);
    if hidden.is_none() {
        if list_then_save(&mut state, &[(id.clone(), workspace, raw)]).is_err() {
            let active = monitor_mut(&mut state, &id).active;
            if let Some(hmonitor) = monitor_named(device) {
                indicator::show(hmonitor, card(&state, &id, active, count).with(Says::NotSaved));
            }
            return Err(Miss::CantMove);
        }
        if let Err(e) = allowed.hide(&shell, hwnd) {
            if shown_after_failed_hide(&shell, hwnd) {
                unlist(&mut state, raw);
            }
            save(&mut state);
            warn!("overview: could not hide {app}: {e}");
            return Err(Miss::CantMove);
        }
    }
    if from != device {
        let moved = match (monitor_named(&from), monitor_named(device)) {
            (Some(old), Some(new)) => move_to(hwnd, old, new).map_err(|e| format!("could not move {app}: {e}")),
            _ => Err(format!("{from} or {device} not found")),
        };
        if let Err(e) = moved {
            if hidden.is_none() {
                if shell.uncloak(hwnd).is_ok() {
                    unlist(&mut state, raw);
                }
                save(&mut state);
            }
            warn!("overview: {e}");
            return Err(Miss::CantMove);
        }
    }
    if let Some((hidden_on_id, hidden_workspace)) = &hidden {
        state.monitors.get_mut(hidden_on_id).expect("found above").hidden[*hidden_workspace].retain(|&listed| listed != raw);
        monitor_mut(&mut state, &id).hidden[workspace].insert(0, raw);
    }
    if state.pinned.remove(&raw) {
        info!("overview: {app} unpinned, it goes to one workspace");
    }
    claim(&mut state, raw, "you dropped it on a workspace");
    comes_last_on_the_taskbar(&mut state, raw);
    info!("overview: {app} -> {device} workspace {}/{count}, hidden", workspace + 1);
    save(&mut state);
    Ok(())
}

pub(super) fn move_to(hwnd: HWND, old: HMONITOR, new: HMONITOR) -> windows::core::Result<()> {
    let rect = map_rect(work_area(old), work_area(new), normal_rect(hwnd));
    put(hwnd, Spot { rect, state: if win::is_zoomed(hwnd).as_bool() { 'x' } else { 'n' } })
}

pub(super) fn put(hwnd: HWND, to: Spot) -> windows::core::Result<()> {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    win::get_window_placement(hwnd, &mut placement)?;
    let focused = win::get_foreground_window();
    placement.rcNormalPosition = shift(to.rect, -1);
    placement.flags = WINDOWPLACEMENT_FLAGS(0);
    placement.showCmd = match to.state {
        'x' => SW_SHOWMAXIMIZED.0 as u32,
        'm' => SW_SHOWMINNOACTIVE.0 as u32,
        _ => SW_SHOWNOACTIVATE.0 as u32,
    };
    win::set_window_placement(hwnd, &placement)?;
    if to.state == 'x' {
        maximize_again_if_it_stayed_on_its_old_screen(hwnd, &mut placement, to.rect)?;
        set_restore_rect_again_after_windows_rescaled_it(hwnd, &mut placement, to.rect)?;
        give_focus_back_after_maximize(focused);
    }
    if to.state == 'n' {
        set_size_again_if_the_app_rescaled_itself(hwnd, to.rect);
    }
    Ok(())
}

fn maximize_again_if_it_stayed_on_its_old_screen(hwnd: HWND, placement: &mut WINDOWPLACEMENT, rect: RECT) -> windows::core::Result<()> {
    let new = win::monitor_from_rect(&rect, MONITOR_DEFAULTTONEAREST);
    if win::monitor_from_window(hwnd, MONITOR_DEFAULTTONEAREST) != new {
        placement.showCmd = SW_SHOWNOACTIVATE.0 as u32;
        win::set_window_placement(hwnd, placement)?;
        let _ = win::show_window(hwnd, SW_SHOWMAXIMIZED);
    }
    Ok(())
}

fn set_restore_rect_again_after_windows_rescaled_it(hwnd: HWND, placement: &mut WINDOWPLACEMENT, rect: RECT) -> windows::core::Result<()> {
    if normal_rect(hwnd) != rect {
        placement.showCmd = SW_SHOWMAXIMIZED.0 as u32;
        win::set_window_placement(hwnd, placement)?;
    }
    Ok(())
}

fn give_focus_back_after_maximize(focused: HWND) {
    if win::get_foreground_window() != focused && !focused.is_invalid() {
        let _ = win::set_foreground_window(focused);
    }
}

fn set_size_again_if_the_app_rescaled_itself(hwnd: HWND, rect: RECT) {
    let mut now = RECT::default();
    let _ = win::get_window_rect(hwnd, &mut now);
    if now != rect {
        let _ = win::set_window_pos(hwnd, None, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub(super) fn map_rect(from: RECT, to: RECT, rect: RECT) -> RECT {
    let (from_width, from_height) = ((from.right - from.left).max(1) as i64, (from.bottom - from.top).max(1) as i64);
    let (to_width, to_height) = (to.right - to.left, to.bottom - to.top);
    let map_x = |x: i32| to.left + ((x - from.left) as i64 * to_width as i64 / from_width) as i32;
    let map_y = |y: i32| to.top + ((y - from.top) as i64 * to_height as i64 / from_height) as i32;
    let (width, height) = ((map_x(rect.right) - map_x(rect.left)).min(to_width), (map_y(rect.bottom) - map_y(rect.top)).min(to_height));
    let (left, top) = (map_x(rect.left).clamp(to.left, to.right - width), map_y(rect.top).clamp(to.top, to.bottom - height));
    RECT { left, top, right: left + width, bottom: top + height }
}

#[cfg(test)]
mod tests;
