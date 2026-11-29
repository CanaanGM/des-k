use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Restoring {
    No,
    Resume,
    NewSignIn,
}

pub(super) struct Restore {
    pub(super) saved: Vec<Entry>,
    pub(super) pending: Vec<usize>,
    pub(super) resolved: HashSet<(RawWindow, Pid)>,
    pub(super) unclear_logged: HashSet<(RawWindow, Pid)>,
    pub(super) app_and_class: HashMap<(RawWindow, Pid), (String, String)>,
    pub(super) deadline: Instant,
    pub(super) hidden: usize,
    pub(super) kept: usize,
}

pub(super) fn shell_for_exit() -> Option<Shell> {
    for _ in 0..20 {
        match Shell::new() {
            Ok(shell) => return Some(shell),
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    error!("shell unavailable for 5 s: hidden windows stay hidden, state.txt keeps them");
    None
}

pub fn restore_all() {
    restore_in(&mut lock_state());
}

pub(super) fn restore_in(state: &mut State) {
    let shell = shell_for_exit();
    let mut left = 0;
    let paused = state.paused;
    for monitor in state.monitors.values_mut() {
        for (workspace, list) in monitor.hidden.iter_mut().enumerate() {
            let (shown, stuck) = show_all(std::mem::take(list), |raw| match &shell {
                Some(shell) => uncloak(shell, raw),
                None => win::is_window(Some(HWND(raw as *mut _))).as_bool().then_some(false),
            });
            left += stuck.len();
            *list = stuck;
            if paused && let Some(held) = monitor.held.get_mut(workspace) {
                held.extend(shown.into_iter().map(|raw| (raw, pid_of(HWND(raw as *mut _)))));
            }
        }
        let remembered = monitor.device.is_none();
        if !remembered && !paused {
            monitor.active = 0;
        }
    }
    if left > 0 {
        error!("{left} window(s) could not be shown: state.txt keeps them, the next start shows or adopts them");
    }
    if let Err(e) = save_lines(state, left > 0 || paused) {
        error!("state.txt not saved: {e}");
    }
}

pub fn restore_after_panic() {
    match STATE.try_lock() {
        Ok(mut state) => restore_in(&mut state),
        Err(std::sync::TryLockError::Poisoned(poisoned)) => restore_in(&mut poisoned.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => {
            warn!("panic while the layout was locked: showing every window des-k cloaked");
            let Some(shell) = shell_for_exit() else { return };
            for raw in crate::cloak::cloaked_by_us() {
                let _ = shell.uncloak(HWND(raw as *mut _));
            }
        }
    }
}

#[derive(Default)]
struct SavedLines {
    logon: Option<(u64, i64)>,
    hidden_to_adopt: Vec<(ScreenId, usize, RawWindow, Pid)>,
    hidden_entries: Vec<(Entry, bool)>,
    visible_entries: Vec<Entry>,
    pinned_entries: Vec<(Entry, bool)>,
    pinned_to_adopt: Vec<(RawWindow, Pid)>,
    away_entries: Vec<(Entry, bool)>,
    away_to_adopt: Vec<(RawWindow, Away, Fp)>,
    held_to_adopt: Vec<(ScreenId, usize, RawWindow, Pid, Fp)>,
    paused: bool,
}

pub fn load() -> Restoring {
    let mut guard = lock_state();
    let state = &mut *guard;
    read_screens_at_start_as_settled(state);
    let Ok(text) = std::fs::read_to_string(state_file()) else { return Restoring::No };
    let present = state.present_at_last_check.clone();
    let current = settings::get();
    let by_device: HashMap<String, ScreenId> = state.present.iter().map(|screen| (screen.device.clone(), screen.id.clone())).collect();
    let mut lines = parse_state(&text, |device| by_device.get(device).cloned());
    clamp_lines(&mut lines, |id| current.count_for(id));
    let saved = sort_saved_lines(state, lines, &present);
    let new_sign_in = saved.logon.is_some() && state.logon.is_some() && saved.logon != state.logon;
    let cut_short = saved.hidden_entries.iter().chain(&saved.away_entries).any(|(_, from_a_restore_cut_short)| *from_a_restore_cut_short);
    let restoring = restoring_kind(state.logon, new_sign_in, cut_short, &current);
    let SavedLines { mut hidden_to_adopt, hidden_entries, visible_entries, pinned_entries, pinned_to_adopt, away_entries, away_to_adopt, held_to_adopt, paused, .. } = saved;
    if !new_sign_in {
        adopt_what_is_still_the_same_window(state, &pinned_to_adopt, away_to_adopt, held_to_adopt);
    }
    if paused {
        set_paused(state, true);
        show_held_cloaked(state);
        let held_count: usize = state.monitors.values().map(|monitor| monitor.held.iter().map(Vec::len).sum::<usize>()).sum();
        info!("starting paused: {held_count} window(s) kept on their workspaces");
    }
    if restoring != Restoring::No {
        if new_sign_in {
            hidden_to_adopt.clear();
        }
        start_restore(state, hidden_entries, visible_entries, pinned_entries, away_entries, new_sign_in, &current);
    }
    if !hidden_to_adopt.is_empty() && !adopt_hidden(state, hidden_to_adopt, &present) {
        return restoring;
    }
    if !state.away.is_empty() {
        info!("loaded saved layout: {} wait for a screen not plugged in", words(state.away.len()));
    }
    if !state.pinned.is_empty() {
        info!("loaded saved layout: {} pinned window(s)", state.pinned.len());
    }
    save(state);
    restoring
}

fn read_screens_at_start_as_settled(state: &mut State) {
    state.logon = crate::restore::logon();
    state.present = screen_ids();
    state.present_at_last_check = state.present.iter().map(|screen| screen.id.clone()).collect();
    state.layout_at_last_check = layout_of(&state.present);
    state.checks_layout_held = SETTLE_CHECKS;
    log_screens(&state.present);
}

fn sort_saved_lines(state: &mut State, lines: Vec<Line>, present: &HashSet<ScreenId>) -> SavedLines {
    let away_raws: HashSet<RawWindow> = lines.iter().filter_map(|line| if let Line::A { raw, .. } = line { (*raw != 0).then_some(*raw) } else { None }).collect();
    let (paused, held_lines) = held_in(&lines);
    let mut saved = SavedLines { paused, ..SavedLines::default() };
    for line in lines {
        match line {
            Line::L(id, time) => saved.logon = Some((id, time)),
            Line::Z | Line::H { .. } => {}
            Line::M { id, active, area, name } => {
                let here = present.contains(&id);
                let monitor = monitor_mut(state, &id);
                monitor.active = if active < monitor.hidden.len() { active } else { 0 };
                if area != RECT::default() {
                    monitor.last_work_area = area;
                }
                if !here {
                    monitor.name = name;
                }
            }
            Line::W { id, ws, raw, pid, spot, fp } => {
                if let Some(fp) = fp.filter(|_| !away_raws.contains(&raw)) {
                    saved.hidden_entries.push((Entry { screen_id: id.clone(), ws: Some(ws), pin: false, away: false, spot, fp }, raw == 0));
                }
                if raw != 0 {
                    if let Some(spot) = spot {
                        state.spots.insert(raw, (id.clone(), spot));
                    }
                    saved.hidden_to_adopt.push((id, ws, raw, pid));
                }
            }
            Line::V { id, spot, fp } => saved.visible_entries.extend(fp.map(|fp| Entry { screen_id: id, ws: None, pin: false, away: false, spot, fp })),
            Line::P { id, raw, pid, spot, fp } => {
                if let Some(fp) = fp.filter(|_| !away_raws.contains(&raw)) {
                    saved.pinned_entries.push((Entry { screen_id: id, ws: None, pin: true, away: false, spot, fp }, raw == 0));
                }
                if raw != 0 {
                    saved.pinned_to_adopt.push((raw, pid));
                }
            }
            Line::A { raw, away, fp: Some(fp) } => {
                saved.away_entries.push((Entry { screen_id: away.home.clone(), ws: Some(away.ws), pin: away.pinned, away: true, spot: Some(away.spot), fp: fp.clone() }, raw == 0));
                if raw != 0 {
                    saved.away_to_adopt.push((raw, away, fp));
                }
            }
            Line::A { .. } => {}
        }
    }
    for (id, workspace, raw, pid, spot, fp) in held_lines {
        if !away_raws.contains(&raw) {
            saved.hidden_entries.push((Entry { screen_id: id.clone(), ws: Some(workspace), pin: false, away: false, spot, fp: fp.clone() }, raw == 0));
        }
        if raw != 0 {
            if let Some(spot) = spot {
                state.spots.insert(raw, (id.clone(), spot));
            }
            saved.held_to_adopt.push((id, workspace, raw, pid, fp));
        }
    }
    saved
}

fn restoring_kind(logon: Option<(u64, i64)>, new_sign_in: bool, cut_short: bool, current: &settings::Settings) -> Restoring {
    let since_sign_in = logon.map_or(0, |(_, time)| SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64) - time);
    let late = since_sign_in > (current.restore_minutes as i64 + 2) * 60;
    if current.restore_enabled && new_sign_in && late {
        info!("restore: signed in {} min ago, skipped", since_sign_in / 60);
    }
    match current.restore_enabled && if new_sign_in { !late } else { cut_short } {
        false => Restoring::No,
        true if new_sign_in => Restoring::NewSignIn,
        true => Restoring::Resume,
    }
}

fn adopt_what_is_still_the_same_window(state: &mut State, pinned_to_adopt: &[(RawWindow, Pid)], away_to_adopt: Vec<(RawWindow, Away, Fp)>, held_to_adopt: Vec<(ScreenId, usize, RawWindow, Pid, Fp)>) {
    state.pinned.extend(pinned_to_adopt.iter().filter(|&&(raw, pid)| still_open_as(raw, pid)).map(|&(raw, _)| raw));
    let same_window = |raw: RawWindow, pid: Pid, fp: &Fp| {
        let window = HWND(raw as *mut _);
        still_open_as(raw, pid) && crate::restore::app(window, pid) == fp.app && crate::restore::clean(&class_name(window)) == fp.class
    };
    for (raw, away, fp) in away_to_adopt {
        if same_window(raw, away.pid, &fp) && state.monitors.contains_key(&away.home) {
            if away.pinned {
                state.pinned.insert(raw);
            }
            state.away.insert(raw, away);
        }
    }
    for (id, workspace, raw, pid, fp) in held_to_adopt {
        if same_window(raw, pid, &fp) {
            let monitor = monitor_mut(state, &id);
            let workspace = home_ws(workspace, monitor.held.len());
            monitor.held[workspace].push((raw, pid));
        }
    }
}

fn start_restore(state: &mut State, hidden: Vec<(Entry, bool)>, visible: Vec<Entry>, pinned: Vec<(Entry, bool)>, away: Vec<(Entry, bool)>, new_sign_in: bool, current: &settings::Settings) {
    let still_to_match = |(entry, from_a_restore_cut_short): (Entry, bool)| (new_sign_in || from_a_restore_cut_short).then_some(entry);
    let all = hidden.into_iter().filter_map(still_to_match).chain(visible).chain(pinned.into_iter().filter_map(still_to_match)).chain(away.into_iter().filter_map(still_to_match));
    let (by_rule_or_left_alone, saved): (Vec<Entry>, Vec<Entry>) =
        all.partition(|entry| crate::apps::key_from(&entry.fp.app).is_some_and(|key| current.alone.contains(&key) || current.apps.iter().any(|(rule_key, _)| *rule_key == key)));
    let by_rule = if by_rule_or_left_alone.is_empty() { String::new() } else { format!(" ({} more left to their app's rule or left alone)", by_rule_or_left_alone.len()) };
    info!("restore: {} {} saved window(s){by_rule}, matching for {} min", if new_sign_in { "new sign in," } else { "resuming," }, saved.len(), current.restore_minutes);
    state.running_restore = Some(Restore {
        pending: (0..saved.len()).collect(),
        saved,
        resolved: HashSet::new(),
        unclear_logged: HashSet::new(),
        app_and_class: HashMap::new(),
        deadline: Instant::now() + Duration::from_secs(current.restore_minutes as u64 * 60),
        hidden: 0,
        kept: 0,
    });
}

fn adopt_hidden(state: &mut State, hidden_to_adopt: Vec<(ScreenId, usize, RawWindow, Pid)>, present: &HashSet<ScreenId>) -> bool {
    let (Ok(shell), Ok(desktop_manager)) = (Shell::new(), win::co_create_instance::<IVirtualDesktopManager>(&VirtualDesktopManager, CLSCTX_ALL)) else {
        warn!("shell unavailable, saved layout not loaded");
        return false;
    };
    let (mut kept, mut shown, mut stuck) = (0, 0, 0);
    let mut fold_now = HashSet::new();
    for (id, workspace, raw, pid) in hidden_to_adopt {
        let window = HWND(raw as *mut _);
        let on_this_windows_desktop = win::is_window_on_current_virtual_desktop(&desktop_manager, window).is_ok_and(|on| on.as_bool());
        let still_hidden_by_des_k = still_open_as(raw, pid) && cloaked(window) == CLOAKED_BY_THE_SHELL && on_this_windows_desktop;
        if !still_hidden_by_des_k {
            continue;
        }
        match state.monitors.get_mut(&id) {
            Some(monitor) if present.contains(&id) && workspace < monitor.hidden.len() && monitor.active != workspace => {
                monitor.hidden[workspace].push(raw);
                crate::cloak::adopt_cloaked(window);
                kept += 1;
            }
            Some(monitor) if !present.contains(&id) && workspace < monitor.hidden.len() => {
                monitor.hidden[workspace].push(raw);
                crate::cloak::adopt_cloaked(window);
                kept += 1;
                fold_now.insert(id);
            }
            _ => match shell.uncloak(window) {
                Ok(()) => shown += 1,
                Err(e) => {
                    if crate::cloak::layout_unknown() {
                        stuck += 1;
                    } else {
                        error!("could not show saved window {raw:#x}: {e}, kept to try again");
                    }
                    let monitor = monitor_mut(state, &id);
                    let workspace = workspace.min(monitor.hidden.len() - 1);
                    monitor.hidden[workspace].push(raw);
                    crate::cloak::adopt_cloaked(window);
                }
            },
        }
    }
    if crate::cloak::layout_unknown() && kept + stuck > 0 {
        error!("loaded saved layout: {} an earlier des-k hid stay hidden, this Windows' layout is unknown: signing out and in shows them", words(kept + stuck));
    } else {
        info!("loaded saved layout: {kept} hidden window(s) adopted, {shown} shown again");
    }
    for id in fold_now {
        fold(state, &id, &mut Vec::new());
    }
    true
}

struct Unresolved {
    window: HWND,
    key: (RawWindow, Pid),
    fp: Fp,
}

pub fn restore_tick() -> bool {
    let mut guard = lock_state();
    let state = &mut *guard;
    let allowed = hiding_allowed(state);
    let Some(restore) = state.running_restore.as_ref() else { return false };
    if Instant::now() >= restore.deadline || restore.pending.is_empty() || crate::cloak::layout_unknown() {
        finish_restore(state);
        return false;
    }
    let Ok(shell) = Shell::new() else { return true };
    let mut restore = state.running_restore.take().expect("this tick's restore");
    let unresolved = unresolved_windows_bottom_first(&mut restore);
    let (mut plan, mut changed) = match_windows_to_saved(state, &mut restore, unresolved, allowed.is_none());
    state.running_restore = Some(restore);
    let list: Vec<(String, usize, isize)> = plan.iter().map(|planned| (planned.onto.0.clone(), planned.onto.1, planned.window.0 as isize)).collect();
    if list_then_save(state, &list).is_err() {
        for planned in &plan {
            unplan(state, planned);
        }
        plan.clear();
    }
    if let Some(allowed) = allowed {
        changed |= !plan.is_empty();
        for planned in plan {
            hide_planned(state, &shell, allowed, planned);
        }
    }
    let restore = state.running_restore.as_ref().expect("this tick's restore");
    if restore.pending.is_empty() {
        finish_restore(state);
        return false;
    }
    if changed {
        save(state);
    }
    true
}

fn unresolved_windows_bottom_first(restore: &mut Restore) -> Vec<Unresolved> {
    let mut unresolved = Vec::new();
    for window in app_windows().into_iter().rev() {
        let key = (window.0 as isize, pid_of(window));
        if restore.resolved.contains(&key) {
            continue;
        }
        let (app, class) = match restore.app_and_class.get(&key) {
            Some(known) => known.clone(),
            None => {
                let read = (crate::restore::app(window, key.1), crate::restore::clean(&class_name(window)));
                let store_app_id_not_read_yet = read.0 == "applicationframehost.exe";
                if !store_app_id_not_read_yet {
                    restore.app_and_class.insert(key, read.clone());
                }
                read
            }
        };
        unresolved.push(Unresolved { window, key, fp: Fp { app, class, title: crate::restore::clean(&title(window)) } });
    }
    unresolved
}

fn match_windows_to_saved(state: &mut State, restore: &mut Restore, unresolved: Vec<Unresolved>, hold: bool) -> (Vec<PlannedHide>, bool) {
    let (mut plan, mut changed) = (Vec::new(), false);
    let mut left = unresolved;
    for pass in [1, 2] {
        let mut rest = Vec::new();
        for window in left {
            match crate::restore::pick(&restore.saved, &restore.pending, &window.fp, pass) {
                Pick::Take(index) => changed |= place_matched(state, restore, window, index, hold, &mut plan),
                Pick::Unclear if pass == 2 => {
                    if restore.unclear_logged.insert(window.key) {
                        info!("restore: unclear match for {}, left visible", window.fp.app);
                    }
                }
                _ => rest.push(window),
            }
        }
        left = rest;
    }
    (plan, changed)
}

fn place_matched(state: &mut State, restore: &mut Restore, unresolved: Unresolved, index: usize, hold: bool, plan: &mut Vec<PlannedHide>) -> bool {
    let Unresolved { window, key, fp } = unresolved;
    let use_up = |restore: &mut Restore, why: &str| {
        restore.pending.retain(|&pending| pending != index);
        restore.resolved.insert(key);
        restore.kept += 1;
        info!("restore: {} stays visible, {why}", fp.app);
    };
    let entry = restore.saved[index].clone();
    let raw = window.0 as isize;
    let here = state.present.iter().find(|screen| screen.id == entry.screen_id).cloned();
    if let Some(spot) = entry.spot
        && (entry.away || here.is_none())
        && let Some(home) = state.monitors.get(&entry.screen_id)
    {
        let (home_active, name, home_area) = (home.active, home.name.clone(), home.last_work_area);
        let count = settings::get().count_for(&entry.screen_id);
        let workspace = home_ws(entry.ws.unwrap_or(home_active), count);
        let main_display = state.present.iter().find(|screen| screen.primary).cloned();
        if entry.pin {
            state.pinned.insert(raw);
        }
        state.away.insert(raw, Away { home: entry.screen_id.clone(), ws: workspace, spot, pinned: entry.pin, pid: key.1 });
        restore.pending.retain(|&pending| pending != index);
        if !hold
            && here.is_none()
            && !(entry.pin || entry.ws.is_none() || workspace == home_active)
            && let Some(main_display) = main_display
        {
            let onto_main = Spot { rect: remap(home_area, main_display.area, spot.rect), state: spot.state };
            let main_workspace = fold_ws(workspace, settings::get().count_for(&main_display.id));
            if state.monitors.entry(main_display.id.clone()).or_insert_with(|| Monitor::of_present(&main_display)).active != main_workspace {
                plan.push(PlannedHide { window, key, entry_index: index, app: fp.app.clone(), onto: (main_display.id.clone(), main_workspace), then: After::Away { put: onto_main, name, ws: workspace, count } });
                return false;
            }
            if !hung(window)
                && let Err(err) = put(window, onto_main)
            {
                warn!("restore: could not place {}: {err}", fp.app);
            }
        }
        restore.resolved.insert(key);
        restore.kept += 1;
        info!("restore: {} waits for {name}, workspace {}/{count}", fp.app, workspace + 1);
        return true;
    }
    if entry.pin {
        state.pinned.insert(raw);
        use_up(restore, "pinned to every workspace, as before the restart");
        return false;
    }
    let (screen_id, Some(workspace)) = (entry.screen_id, entry.ws) else {
        use_up(restore, "as before the restart");
        return false;
    };
    let Some(screen) = here else {
        use_up(restore, &format!("{screen_id} is not connected"));
        return false;
    };
    let monitor = state.monitors.entry(screen_id.clone()).or_insert_with(|| Monitor::of_present(&screen));
    let count = settings::get().count_for(&screen_id);
    let still_on_another_screen = device_name(win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST)) != screen.device;
    match () {
        _ if workspace >= count => use_up(restore, &format!("workspace {} no longer exists", workspace + 1)),
        _ if monitor.active == workspace => use_up(restore, &format!("{screen_id} already shows workspace {}", workspace + 1)),
        _ if still_on_another_screen => {}
        _ if hold => {
            restore.pending.retain(|&pending| pending != index);
            restore.resolved.insert(key);
            restore.hidden += 1;
            monitor.held[workspace].push((raw, key.1));
            info!("restore: {} held for {screen_id} workspace {}/{count} while paused", fp.app, workspace + 1);
            return true;
        }
        _ => {
            restore.pending.retain(|&pending| pending != index);
            plan.push(PlannedHide { window, key, entry_index: index, app: fp.app.clone(), onto: (screen_id.clone(), workspace), then: After::Home { was_focused: win::get_foreground_window() == window } });
        }
    }
    false
}

fn hide_planned(state: &mut State, shell: &Shell, allowed: HidingAllowed, planned: PlannedHide) {
    let raw = planned.window.0 as isize;
    if allowed.hide(shell, planned.window).is_err() && shown_after_failed_hide(shell, planned.window) {
        unlist(state, raw);
        unplan(state, &planned);
        return;
    }
    #[cfg(feature = "drill")]
    crate::drill::at(crate::drill::Stop::KillMidRestore);
    state.hidden_by_restore_at.retain(|_, at| at.elapsed() < IGNORE_FOCUS_OF_RESTORED_WINDOW_FOR);
    state.hidden_by_restore_at.insert(raw, Instant::now());
    let restore = state.running_restore.as_mut().expect("this tick's restore");
    restore.resolved.insert(planned.key);
    let (screen_id, workspace) = planned.onto;
    match planned.then {
        After::Home { was_focused } => {
            restore.hidden += 1;
            info!("restore: {} -> {screen_id} workspace {}/{}", planned.app, workspace + 1, settings::get().count_for(&screen_id));
            if was_focused {
                let hmonitor = win::monitor_from_window(planned.window, MONITOR_DEFAULTTONEAREST);
                let next = app_windows_on(hmonitor).first().copied().unwrap_or(win::get_shell_window());
                let _ = win::set_foreground_window(next);
                if win::get_foreground_window() != next {
                    warn!("restore: could not move focus");
                }
            }
        }
        After::Away { put: onto_main, name, ws, count } => {
            restore.kept += 1;
            if !hung(planned.window)
                && let Err(err) = put(planned.window, onto_main)
            {
                warn!("restore: could not place {}: {err}", planned.app);
            }
            info!("restore: {} waits for {name}, workspace {}/{count}", planned.app, ws + 1);
        }
    }
}

pub(super) struct PlannedHide {
    pub(super) window: HWND,
    pub(super) key: (RawWindow, Pid),
    pub(super) entry_index: usize,
    pub(super) app: String,
    pub(super) onto: (ScreenId, usize),
    pub(super) then: After,
}

pub(super) enum After {
    Home { was_focused: bool },
    Away { put: Spot, name: String, ws: usize, count: usize },
}

pub(super) fn unplan(state: &mut State, planned: &PlannedHide) {
    if let After::Away { .. } = planned.then {
        state.away.remove(&(planned.window.0 as isize));
    }
    let restore = state.running_restore.as_mut().expect("this tick's restore");
    let in_order = restore.pending.partition_point(|&pending| pending < planned.entry_index);
    restore.pending.insert(in_order, planned.entry_index);
}

pub(super) fn finish_restore(state: &mut State) {
    let Some(restore) = state.running_restore.take() else { return };
    info!("restore: done, {} hidden, {} kept visible, {} saved window(s) not matched", restore.hidden, restore.kept, restore.pending.len());
    save(state);
}

pub(super) static RESYNC_TRIES_LEFT: AtomicU32 = AtomicU32::new(0);
pub(super) const RESYNC_TRIES: u32 = 10;

pub fn resync_soon() {
    RESYNC_TRIES_LEFT.store(RESYNC_TRIES, Ordering::Relaxed);
}

pub fn resync() {
    let tries = RESYNC_TRIES_LEFT.load(Ordering::Relaxed);
    if tries == 0 {
        return;
    }
    RESYNC_TRIES_LEFT.store(tries - 1, Ordering::Relaxed);
    let Some(allowed) = hiding_allowed(&lock_state()) else {
        RESYNC_TRIES_LEFT.store(0, Ordering::Relaxed);
        return;
    };
    if crate::cloak::layout_unknown() {
        RESYNC_TRIES_LEFT.store(0, Ordering::Relaxed);
        return info!("explorer restarted: hiding is off on this Windows, nothing hidden again");
    }
    let Ok(shell) = Shell::new() else { return };
    let mut state = lock_state();
    let (mut hidden, mut failed, mut in_view) = (0, 0, 0);
    for monitor in state.monitors.values_mut() {
        for list in &mut monitor.hidden {
            list.retain(|&raw| {
                let window = HWND(raw as *mut _);
                if !win::is_window(Some(window)).as_bool() {
                    return false;
                }
                match allowed.hide(&shell, window) {
                    Ok(()) => hidden += 1,
                    Err(e) if cloaked(window) == 0 => {
                        warn!("explorer restarted: could not hide {raw:#x} again ({e}), it stays in view");
                        in_view += 1;
                        return false;
                    }
                    Err(e) => {
                        warn!("explorer restarted: could not hide {raw:#x} again ({e}), kept to try again");
                        failed += 1;
                    }
                }
                true
            });
        }
    }
    info!("explorer restarted: {hidden} hidden window(s) hidden again, {in_view} left in view, {failed} to try again");
    if failed == 0 {
        RESYNC_TRIES_LEFT.store(0, Ordering::Relaxed);
    }
    if in_view > 0 {
        save(&mut state);
    }
}
