use super::*;
use std::cell::Cell;

#[derive(Clone, Copy)]
pub(super) struct HidingAllowed(());

impl HidingAllowed {
    pub(super) fn hide(self, shell: &Shell, window: HWND) -> windows::core::Result<()> {
        shell.cloak(window)
    }
}

pub(super) fn hiding_allowed(state: &State) -> Option<HidingAllowed> {
    (!state.paused).then_some(HidingAllowed(()))
}

pub fn paused() -> bool {
    keys::paused()
}

pub(super) fn set_paused(state: &mut State, on: bool) {
    state.paused = on;
    keys::set_paused(on);
    if !on {
        PAUSED_START_TICK_WAITING_FOR_INPUT.set(None);
    }
}

thread_local! {
    static PAUSED_START_TICK_WAITING_FOR_INPUT: Cell<Option<u32>> = const { Cell::new(None) };
}

pub fn remind_at_input() {
    PAUSED_START_TICK_WAITING_FOR_INPUT.set(Some(win::get_tick_count()));
}

pub(super) fn reminder_due(start: u32, input: u32, paused: bool, busy: bool) -> bool {
    let input_came_after_start = (input.wrapping_sub(start) as i32) > 0;
    input_came_after_start && paused && !busy
}

pub fn show_start_reminder_if_due() {
    let Some(start) = PAUSED_START_TICK_WAITING_FOR_INPUT.get() else { return };
    if !paused() {
        return PAUSED_START_TICK_WAITING_FOR_INPUT.set(None);
    }
    let Some(input) = win::last_input() else { return };
    let (hmonitor, device) = under_mouse();
    if !reminder_due(start, input, true, indicator::busy(hmonitor)) {
        return;
    }
    PAUSED_START_TICK_WAITING_FOR_INPUT.set(None);
    let card = {
        let mut state = lock_state();
        let id = screen_id_of(&mut state, &device);
        let active = state.monitors.get(&id).map_or(0, |monitor| monitor.active);
        card(&state, &id, active, settings::get().count_for(&id))
    };
    indicator::show(hmonitor, card.with(Says::Paused));
    info!("starting paused: reminder shown");
}

pub(super) fn held_on(state: &State, raw: RawWindow) -> Option<(ScreenId, usize)> {
    state.monitors.iter().find_map(|(id, monitor)| Some((id.clone(), monitor.held.iter().position(|list| list.iter().any(|&(held, _)| held == raw))?)))
}

pub(super) type HeldLine = (ScreenId, usize, RawWindow, Pid, Option<Spot>, Fp);

pub(super) fn held_in(lines: &[Line]) -> (bool, Vec<HeldLine>) {
    if !lines.contains(&Line::Z) {
        return (false, Vec::new());
    }
    let held = lines
        .iter()
        .filter_map(|line| match line {
            Line::H { id, ws, raw, pid, spot, fp: Some(fp) } => Some((id.clone(), *ws, *raw, *pid, *spot, fp.clone())),
            _ => None,
        })
        .collect();
    (true, held)
}

pub fn toggle() {
    if paused() { resume() } else { pause() }
}

pub(super) fn show_quietly(shell: &Shell, raw: RawWindow) -> Option<bool> {
    let window = HWND(raw as *mut _);
    if !win::is_window(Some(window)).as_bool() {
        return None;
    }
    Some(shell.uncloak(window).is_ok())
}

fn every_held(state: &State) -> Vec<(ScreenId, usize, RawWindow)> {
    state
        .monitors
        .iter()
        .flat_map(|(id, monitor)| monitor.held.iter().enumerate().flat_map(move |(workspace, list)| list.iter().map(move |&(raw, _)| (id.clone(), workspace, raw))))
        .collect()
}

fn keep_as_hidden(state: &mut State, id: &str, workspace: usize, raw: RawWindow) {
    let monitor = state.monitors.get_mut(id).expect("listed");
    monitor.held[workspace].retain(|&(held, _)| held != raw);
    monitor.hidden[workspace].push(raw);
}

pub fn pause() {
    crate::finder::close(true);
    crate::overview::close(true);
    {
        let mut guard = lock_state();
        let state = &mut *guard;
        if state.paused {
            return;
        }
        set_paused(state, true);
        forget_what_belongs_to_hiding(state);
        if !crate::cloak::layout_unknown() {
            move_hidden_to_held(state);
        }
        save(state);
        let shown = show_held_top_first(state);
        info!("paused: {shown} window(s) shown, kept on their workspaces");
    }
    crate::touchpad::drop_waiting_gesture();
    crate::tray::paused_changed();
}

fn forget_what_belongs_to_hiding(state: &mut State) {
    state.flashed_while_hidden.clear();
    state.moved_by_rule.clear();
}

fn move_hidden_to_held(state: &mut State) {
    for monitor in state.monitors.values_mut() {
        let workspace_count = monitor.hidden.len().max(monitor.held.len());
        monitor.held.resize(workspace_count, Vec::new());
        for (workspace, list) in monitor.hidden.iter_mut().enumerate() {
            monitor.held[workspace].extend(list.drain(..).map(|raw| (raw, pid_of(HWND(raw as *mut _)))));
        }
    }
}

fn show_held_top_first(state: &mut State) -> usize {
    let z_order = top_level();
    let z_position = |raw: RawWindow| z_order.iter().position(|window| window.0 as isize == raw).unwrap_or(usize::MAX);
    let mut top_first = every_held(state);
    top_first.sort_by_key(|&(_, _, raw)| z_position(raw));
    let shell = Shell::new().inspect_err(|e| warn!("pause: shell unavailable ({e}), hidden windows are tried again each second")).ok();
    let (mut shown, mut changed) = (0, false);
    for (id, workspace, raw) in top_first {
        match shell.as_ref().and_then(|shell| show_quietly(shell, raw)) {
            Some(true) => shown += 1,
            None if shell.is_some() => {
                state.monitors.get_mut(&id).expect("listed").held[workspace].retain(|&(held, _)| held != raw);
                changed = true;
            }
            _ => {
                keep_as_hidden(state, &id, workspace, raw);
                if shell.is_some() {
                    warn!("pause: could not show {}, tried again each second", who(HWND(raw as *mut _)));
                }
                changed = true;
            }
        }
    }
    if changed {
        save(state);
    }
    shown
}

pub fn retry_showing() {
    if !paused() || crate::cloak::layout_unknown() {
        return;
    }
    let mut guard = lock_state();
    let state = &mut *guard;
    if !state.paused || state.monitors.values().all(|monitor| monitor.hidden.iter().all(Vec::is_empty)) {
        return;
    }
    let Ok(shell) = Shell::new() else { return };
    let mut changed = false;
    for monitor in state.monitors.values_mut() {
        for workspace in 0..monitor.hidden.len() {
            let before = monitor.hidden[workspace].len();
            let (shown, stuck) = show_all(std::mem::take(&mut monitor.hidden[workspace]), |raw| show_quietly(&shell, raw));
            changed |= stuck.len() != before;
            monitor.hidden[workspace] = stuck;
            monitor.held[workspace].extend(shown.into_iter().map(|raw| (raw, pid_of(HWND(raw as *mut _)))));
        }
    }
    if changed {
        save(state);
    }
}

pub(super) fn show_held_cloaked(state: &mut State) {
    let cloaked_by_the_shell: Vec<(ScreenId, usize, RawWindow)> = every_held(state).into_iter().filter(|&(_, _, raw)| cloaked(HWND(raw as *mut _)) == CLOAKED_BY_THE_SHELL).collect();
    if cloaked_by_the_shell.is_empty() {
        return;
    }
    let desktop_manager = win::co_create_instance::<IVirtualDesktopManager>(&VirtualDesktopManager, CLSCTX_ALL).ok();
    let shell = Shell::new().ok();
    for (id, workspace, raw) in cloaked_by_the_shell {
        let window = HWND(raw as *mut _);
        let on_this_windows_desktop = desktop_manager.as_ref().is_some_and(|manager| win::is_window_on_current_virtual_desktop(manager, window).is_ok_and(|on| on.as_bool()));
        if !on_this_windows_desktop {
            continue;
        }
        if shell.as_ref().and_then(|shell| show_quietly(shell, raw)) == Some(true) {
            continue;
        }
        keep_as_hidden(state, &id, workspace, raw);
        crate::cloak::adopt_cloaked(window);
        warn!("start: could not show {}, which a pause held, tried again each second", who(window));
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Held {
    pub(super) id: ScreenId,
    pub(super) ws: usize,
    pub(super) raw: RawWindow,
    pub(super) open: bool,
    pub(super) pinned: bool,
    pub(super) now: Option<ScreenId>,
}

pub(super) fn resume_targets(active: &HashMap<ScreenId, usize>, held: &[Held], top: Option<RawWindow>, follow: bool) -> HashMap<ScreenId, usize> {
    let mut targets = active.clone();
    if let Some(top_held) = top.filter(|_| follow).and_then(|top| held.iter().find(|candidate| candidate.raw == top && candidate.open))
        && top_held.now.as_deref() == Some(top_held.id.as_str())
    {
        targets.insert(top_held.id.clone(), top_held.ws);
    }
    targets
}

pub(super) fn resume_top(focus_left_alone: bool, top: Option<RawWindow>) -> Option<RawWindow> {
    top.filter(|_| !focus_left_alone)
}

pub(super) fn resume_hides<'a>(held: &'a [Held], targets: &HashMap<ScreenId, usize>) -> Vec<&'a Held> {
    held.iter()
        .filter(|window| window.open && !window.pinned && window.now.as_deref() == Some(window.id.as_str()) && targets.get(&window.id).is_some_and(|&target| target != window.ws))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hide {
    pub(super) id: ScreenId,
    pub(super) ws: usize,
    pub(super) raw: RawWindow,
    pub(super) held: bool,
}

pub(super) fn follow_hides(id: &str, was: usize, unknown: bool, windows: impl FnOnce() -> Vec<HWND>, keep: HWND, pinned: &HashSet<RawWindow>, held: &HashSet<RawWindow>) -> Vec<Hide> {
    to_hide(unknown, windows, Some(keep), pinned)
        .into_iter()
        .map(|window| window.0 as isize)
        .filter(|raw| !held.contains(raw))
        .map(|raw| Hide { id: id.to_string(), ws: was, raw, held: false })
        .collect()
}

fn held_windows_as_resume_sees_them(state: &State) -> Vec<Held> {
    state
        .monitors
        .iter()
        .flat_map(|(id, monitor)| monitor.held.iter().enumerate().flat_map(move |(workspace, list)| list.iter().map(move |&(raw, pid)| (id.clone(), workspace, raw, pid))))
        .map(|(id, workspace, raw, pid)| {
            let open = still_open_as(raw, pid);
            Held { id, ws: workspace, raw, open, pinned: state.pinned.contains(&raw), now: screen_now(state, raw) }
        })
        .collect()
}

struct ResumePlan<'a> {
    targets: HashMap<ScreenId, usize>,
    followed: Option<&'a Held>,
    hides_top_first: Vec<Hide>,
}

fn plan_resume<'a>(state: &State, held: &'a [Held], active: &HashMap<ScreenId, usize>) -> ResumePlan<'a> {
    let windows = app_windows();
    let focus_left_alone = app_window(win::get_ancestor(win::get_foreground_window(), GA_ROOTOWNER)) == Err("left alone");
    let top = resume_top(focus_left_alone, windows.first().map(|&window| win::get_ancestor(window, GA_ROOTOWNER).0 as isize));
    let targets = resume_targets(active, held, top, settings::get().follow_activation);
    let followed = top.and_then(|top| held.iter().find(|window| window.raw == top && window.open)).filter(|window| targets.get(&window.id) != active.get(&window.id));
    let all_held: HashSet<RawWindow> = held.iter().map(|window| window.raw).collect();
    let follows = followed.and_then(|window| Some((window, hmonitor_of(state, &window.id)?))).map_or_else(Vec::new, |(window, hmonitor)| {
        follow_hides(&window.id, active[&window.id], crate::cloak::layout_unknown(), || app_windows_on(hmonitor), HWND(window.raw as *mut _), &state.pinned, &all_held)
    });
    let z_position = |raw: RawWindow| windows.iter().position(|window| window.0 as isize == raw);
    let mut hides_top_first: Vec<Hide> = resume_hides(held, &targets)
        .into_iter()
        .map(|window| Hide { id: window.id.clone(), ws: window.ws, raw: window.raw, held: true })
        .chain(follows)
        .filter(|hide| z_position(hide.raw).is_some())
        .collect();
    hides_top_first.sort_by_key(|hide| z_position(hide.raw));
    ResumePlan { targets, followed, hides_top_first }
}

fn set_resumed_layout(state: &mut State, plan: &ResumePlan) {
    state.paused = false;
    for (id, monitor) in state.monitors.iter_mut() {
        if let Some(&target) = plan.targets.get(id)
            && target != monitor.active
        {
            monitor.active = target;
            shown_changed();
        }
        monitor.held.iter_mut().for_each(Vec::clear);
    }
    for hide in &plan.hides_top_first {
        monitor_mut(state, &hide.id).hidden[hide.ws].push(hide.raw);
    }
}

fn stay_paused_after_failed_save(state: &mut State, plan: &ResumePlan, before: Vec<(ScreenId, usize, HeldPerWorkspace)>) {
    for hide in &plan.hides_top_first {
        unlist(state, hide.raw);
    }
    for (id, active, held) in before {
        let monitor = monitor_mut(state, &id);
        if monitor.active != active {
            shown_changed();
        }
        (monitor.active, monitor.held) = (active, held);
    }
    state.paused = true;
    CANT_SAVE.fetch_max(1, Ordering::Relaxed);
    let (hmonitor, device) = under_mouse();
    let id = screen_id_of(state, &device);
    let active = monitor_mut(state, &id).active;
    indicator::show(hmonitor, card(state, &id, active, settings::get().count_for(&id)).with(Says::NotSaved));
}

fn move_focus_off_hidden(focused: HWND, focused_hidden: bool, desktop_focused: bool) {
    let first = app_windows_on(win::monitor_from_window(focused, MONITOR_DEFAULTTONEAREST)).first().copied();
    move_focus(focus_after(None, win::get_foreground_window(), focused_hidden, desktop_focused, first));
}

pub fn resume() {
    {
        let mut guard = lock_state();
        let state = &mut *guard;
        if !state.paused {
            return;
        }
        let held = held_windows_as_resume_sees_them(state);
        let active: HashMap<ScreenId, usize> = state.monitors.iter().map(|(id, monitor)| (id.clone(), monitor.active)).collect();
        let plan = plan_resume(state, &held, &active);
        let shell = match Shell::new() {
            Ok(shell) => Some(shell),
            Err(e) if !plan.hides_top_first.is_empty() => return warn!("resume: shell unavailable ({e}), still paused"),
            Err(_) => None,
        };
        let before: Vec<(ScreenId, usize, HeldPerWorkspace)> = state.monitors.iter().map(|(id, monitor)| (id.clone(), monitor.active, monitor.held.clone())).collect();
        set_resumed_layout(state, &plan);
        if let Err(e) = try_save(state) {
            error!("state.txt not saved, nothing hidden: {e}");
            if !plan.hides_top_first.is_empty() {
                return stay_paused_after_failed_save(state, &plan, before);
            }
        }
        if let Some(followed) = plan.followed {
            monitor_mut(state, &followed.id).minimized_by_show_desktop.clear();
        }
        let focused = win::get_foreground_window();
        let desktop_focused = is_desktop(focused, win::get_shell_window(), &class_name(focused));
        let to_hide: Vec<HWND> = plan.hides_top_first.iter().map(|hide| HWND(hide.raw as *mut _)).collect();
        let focused_hidden = shell.as_ref().is_some_and(|shell| cloak_listed(state, shell, &to_hide, focused));
        move_focus_off_hidden(focused, focused_hidden, desktop_focused);
        set_paused(state, false);
        let hidden_now = |hide: &&Hide| hidden_on(state, hide.raw).is_some();
        let hidden = plan.hides_top_first.iter().filter(hidden_now).count();
        let held_that_stay = held.iter().filter(|window| window.open).count() - plan.hides_top_first.iter().filter(|hide| hide.held).filter(hidden_now).count();
        info!("resumed: {hidden} window(s) hidden again, {held_that_stay} stay in view");
        save(state);
    }
    crate::tray::paused_changed();
}

#[cfg(test)]
mod tests;
