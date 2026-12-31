use super::*;

#[derive(Clone)]
enum Known {
    Key(String),
    Unreadable,
    FrameAskedAtTick(u64),
}

static KEY_CACHE: LazyLock<Mutex<HashMap<(isize, u32), Known>>> = LazyLock::new(Default::default);
static TICK: AtomicU64 = AtomicU64::new(0);

fn key_cache() -> MutexGuard<'static, HashMap<(isize, u32), Known>> {
    KEY_CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn listed(window: HWND) -> bool {
    let current = settings::get();
    !current.alone.is_empty() && rule_key_of(window, pid_of(window)).is_some_and(|k| current.alone.contains(&k))
}

fn rule_key_of(window: HWND, pid: u32) -> Option<String> {
    let tick = TICK.load(Ordering::Relaxed);
    let cached = key_cache().get(&(window.0 as isize, pid)).cloned();
    let fresh = match cached {
        Some(Known::Key(k)) => return Some(k),
        Some(Known::Unreadable) => return None,
        Some(Known::FrameAskedAtTick(asked_at)) if asked_at == tick => return None,
        Some(Known::FrameAskedAtTick(_)) => frame_window_key(window, tick),
        None => match crate::restore::exe_path(pid).map(|exe| crate::restore::program(&crate::restore::clean(&exe))) {
            Some(exe) if exe == "applicationframehost.exe" => frame_window_key(window, tick),
            Some(exe) => crate::apps::key_from(&exe).map_or(Known::Unreadable, Known::Key),
            None => Known::Unreadable,
        },
    };
    let key = if let Known::Key(key) = &fresh { Some(key.clone()) } else { None };
    key_cache().insert((window.0 as isize, pid), fresh);
    key
}

fn frame_window_key(window: HWND, tick: u64) -> Known {
    if win::is_hung_app_window(window).as_bool() {
        return Known::FrameAskedAtTick(tick);
    }
    crate::restore::app_id(window).and_then(|id| crate::apps::key_from(&id)).map_or(Known::FrameAskedAtTick(tick), Known::Key)
}

pub(super) fn say_left_alone(state: &mut State, window: HWND, what: &str) {
    info!("{what}: {} is left alone, nothing done", who(window));
    let hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST);
    let id = screen_id_of(state, &device_name(hmonitor));
    let (active, count) = (monitor_mut(state, &id).active, settings::get().count_for(&id));
    let app = crate::finder::names::app_name(window).unwrap_or_else(|| who(window));
    indicator::show(hmonitor, card(state, &id, active, count).with(Says::LeftAlone { app }));
}

pub fn sweep() {
    let current = settings::get();
    if current.alone.is_empty() {
        key_cache().clear();
        return;
    }
    TICK.fetch_add(1, Ordering::Relaxed);
    forget_closed();
    let mut guard = lock_state();
    let state = &mut *guard;
    let found = tracked_windows_of_apps_left_alone(state, |raw| {
        let window = HWND(raw as *mut _);
        if !win::is_window(Some(window)).as_bool() {
            return None;
        }
        let pid = pid_of(window);
        state.cached_app_names.get(&(raw, pid)).and_then(|app| crate::apps::key_from(app)).or_else(|| rule_key_of(window, pid))
    }, &current.alone);
    let entries = drop_entries(state, &current.alone);
    if found.is_empty() {
        if entries > 0 {
            info!("apps: {entries} saved window(s) of apps left alone won't be restored");
            save(state);
        }
        return;
    }
    let Some((shown_per_key, still_cloaked)) = show_those_des_k_hid(state, &found) else { return };
    let to_forget: HashSet<RawWindow> = found.iter().map(|(raw, _)| *raw).filter(|raw| !still_cloaked.contains(raw)).collect();
    forget(state, &to_forget);
    for (key, count) in shown_per_key {
        info!("apps: {key} left alone, {count} hidden window(s) shown");
    }
    save(state);
}

fn show_those_des_k_hid(state: &State, found: &[(RawWindow, String)]) -> Option<(std::collections::BTreeMap<String, usize>, HashSet<RawWindow>)> {
    let in_hidden_lists: HashSet<RawWindow> = state.monitors.values().flat_map(|monitor| monitor.hidden.iter().flatten().copied()).collect();
    let (mut shell, mut shown_per_key, mut still_cloaked) = (None, std::collections::BTreeMap::<String, usize>::new(), HashSet::new());
    for (raw, key) in found {
        let window = HWND(*raw as *mut _);
        let des_k_may_have_hidden_it = in_hidden_lists.contains(raw) || cloaked(window) == CLOAKED_BY_THE_SHELL;
        if !des_k_may_have_hidden_it {
            continue;
        }
        if shell.is_none() {
            shell = match Shell::new() {
                Ok(new_shell) => Some(new_shell),
                Err(e) => {
                    warn!("apps: shell unavailable, windows left alone are shown next time: {e}");
                    return None;
                }
            };
        }
        match uncloak(shell.as_ref().expect("made above"), *raw) {
            Some(true) => *shown_per_key.entry(key.clone()).or_default() += 1,
            Some(false) => _ = still_cloaked.insert(*raw),
            None => {}
        }
    }
    Some((shown_per_key, still_cloaked))
}

fn forget_closed() {
    let ids: Vec<(isize, u32)> = key_cache().keys().copied().collect();
    let closed: Vec<(isize, u32)> = ids
        .into_iter()
        .filter(|&(raw, pid)| {
            let window = HWND(raw as *mut _);
            !win::is_window(Some(window)).as_bool() || pid_of(window) != pid
        })
        .collect();
    if !closed.is_empty() {
        let mut cache = key_cache();
        for id in closed {
            cache.remove(&id);
        }
    }
}

pub(super) fn tracked_windows_of_apps_left_alone(state: &State, key: impl Fn(isize) -> Option<String>, alone: &HashSet<String>) -> Vec<(isize, String)> {
    tracked(state).into_iter().filter_map(|raw| Some((raw, key(raw).filter(|k| alone.contains(k))?))).collect()
}

pub(super) fn tracked(state: &State) -> Vec<isize> {
    let mut all: Vec<isize> = Vec::new();
    for monitor in state.monitors.values() {
        all.extend(monitor.hidden.iter().flatten());
    }
    for monitor in state.monitors.values() {
        all.extend(monitor.held.iter().flatten().map(|&(raw, _)| raw));
        all.extend(&monitor.minimized_by_show_desktop);
    }
    all.extend(state.hidden_by_restore_at.keys());
    all.extend(state.last_stay_send.map(|(raw, _)| raw));
    all.extend(state.away.keys());
    all.extend(state.spots.keys());
    all.extend(&state.pinned);
    all.extend(state.cached_app_names.keys().map(|&(raw, _)| raw));
    all.extend(&state.taskbar_order);
    all.extend(&state.flashed_while_hidden);
    all.extend(state.shown_once_while_rules_exist.iter().map(|&(raw, _)| raw));
    all.extend(state.moved_by_rule.keys());
    all.extend(state.hidden_by_rule.keys());
    let mut once = HashSet::new();
    all.retain(|raw| once.insert(*raw));
    all
}

pub(super) fn forget(state: &mut State, gone: &HashSet<isize>) {
    let keep = |raw: &isize| !gone.contains(raw);
    for monitor in state.monitors.values_mut() {
        for list in &mut monitor.hidden {
            list.retain(keep);
        }
        for list in &mut monitor.held {
            list.retain(|(raw, _)| keep(raw));
        }
        monitor.minimized_by_show_desktop.retain(keep);
    }
    state.hidden_by_restore_at.retain(|raw, _| keep(raw));
    state.last_stay_send = state.last_stay_send.filter(|(raw, _)| keep(raw));
    state.away.retain(|raw, _| keep(raw));
    state.spots.retain(|raw, _| keep(raw));
    state.pinned.retain(keep);
    state.cached_app_names.retain(|(raw, _), _| keep(raw));
    state.taskbar_order.retain(keep);
    state.flashed_while_hidden.retain(keep);
    state.shown_once_while_rules_exist.retain(|(raw, _)| keep(raw));
    state.moved_by_rule.retain(|raw, _| keep(raw));
    state.hidden_by_rule.retain(|raw, _| keep(raw));
}

pub(super) fn drop_entries(state: &mut State, alone: &HashSet<String>) -> usize {
    let Some(restore) = state.running_restore.as_mut() else { return 0 };
    let before = restore.pending.len();
    restore.pending.retain(|&i| !crate::apps::key_from(&restore.saved[i].fp.app).is_some_and(|k| alone.contains(&k)));
    before - restore.pending.len()
}

#[cfg(test)]
mod tests;
