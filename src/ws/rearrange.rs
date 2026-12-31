use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rearrange {
    pub(crate) from: (ScreenId, usize),
    pub(crate) to: (ScreenId, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Refused {
    LeavesTooFew,
    TargetIsFull,
    NotSaved,
    CantMove,
}

impl Rearrange {
    pub(crate) fn into_gap((from, workspace): (&str, usize), (to, gap): (&str, usize)) -> Option<Rearrange> {
        let gap_beside_itself = from == to && (gap == workspace || gap == workspace + 1);
        let landing = if from == to && gap > workspace { gap - 1 } else { gap };
        (!gap_beside_itself).then(|| Rearrange { from: (from.to_string(), workspace), to: (to.to_string(), landing) })
    }

    pub(crate) fn changes_screen(&self) -> bool {
        self.from.0 != self.to.0
    }

    pub(crate) fn refused(&self, count_of: impl Fn(&str) -> usize) -> Option<Refused> {
        match () {
            _ if !self.changes_screen() => None,
            _ if count_of(&self.from.0) <= *settings::WORKSPACE_COUNTS.start() => Some(Refused::LeavesTooFew),
            _ if count_of(&self.to.0) >= *settings::WORKSPACE_COUNTS.end() => Some(Refused::TargetIsFull),
            _ => None,
        }
    }

    pub(crate) fn new_place(&self, id: &str, workspace: usize) -> (ScreenId, usize) {
        if id == self.from.0 && workspace == self.from.1 {
            return self.to.clone();
        }
        let closed_up = if id == self.from.0 && workspace > self.from.1 { workspace - 1 } else { workspace };
        let made_room = if id == self.to.0 && closed_up >= self.to.1 { closed_up + 1 } else { closed_up };
        (id.to_string(), made_room)
    }

    pub(crate) fn undone(&self) -> Rearrange {
        Rearrange { from: self.to.clone(), to: self.from.clone() }
    }

    fn screens(&self) -> Vec<ScreenId> {
        let mut ids = vec![self.from.0.clone(), self.to.0.clone()];
        ids.dedup();
        ids
    }
}

type ShownAndLeft = Vec<(ScreenId, usize, Option<(Instant, usize)>)>;

fn shown_and_left(state: &mut State, rearrange: &Rearrange) -> ShownAndLeft {
    let read = |id: ScreenId| {
        let monitor = monitor_mut(state, &id);
        let (active, last_switch) = (monitor.active, monitor.last_switch);
        (id, active, last_switch)
    };
    rearrange.screens().into_iter().map(read).collect()
}

pub(super) fn renumber(state: &mut State, rearrange: &Rearrange) {
    let counts: HashMap<ScreenId, usize> = rearrange.screens().into_iter().map(|id| (id.clone(), monitor_mut(state, &id).hidden.len())).collect();
    let renumbered = |id: &str, workspace: usize| counts.get(id).filter(|&&count| workspace < count).map(|_| rearrange.new_place(id, workspace));
    for id in rearrange.screens() {
        let monitor = monitor_mut(state, &id);
        let stays_here = |workspace: usize| Some(rearrange.new_place(&id, workspace)).filter(|(new_id, _)| *new_id == id).map(|(_, new)| new);
        monitor.active = stays_here(monitor.active).unwrap_or_else(|| monitor.active.min(monitor.hidden.len().saturating_sub(2)));
        monitor.last_switch = monitor.last_switch.and_then(|(at, left)| Some((at, stays_here(left)?)));
    }
    let lifted_from = monitor_mut(state, &rearrange.from.0);
    let (hidden, held) = (lifted_from.hidden.remove(rearrange.from.1), lifted_from.held.remove(rearrange.from.1));
    let put_into = monitor_mut(state, &rearrange.to.0);
    put_into.hidden.insert(rearrange.to.1, hidden);
    put_into.held.insert(rearrange.to.1, held);
    for away in state.away.values_mut() {
        if let Some(new) = renumbered(&away.home, away.ws) {
            (away.home, away.ws) = new;
        }
    }
    for entry in state.running_restore.iter_mut().flat_map(|restore| &mut restore.saved) {
        if let Some((new_id, new)) = entry.ws.and_then(|workspace| renumbered(&entry.screen_id, workspace)) {
            (entry.screen_id, entry.ws) = (new_id, Some(new));
        }
    }
    shown_changed();
}

fn put_back(state: &mut State, rearrange: &Rearrange, before: ShownAndLeft, listed: &[HWND]) {
    listed.iter().for_each(|window| unlist(state, window.0 as isize));
    renumber(state, &rearrange.undone());
    for (id, active, last_switch) in before {
        let monitor = monitor_mut(state, &id);
        (monitor.active, monitor.last_switch) = (active, last_switch);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Landed {
    Moved,
    StayedInView,
    StayedHidden,
}

pub(super) fn cross(hidden: bool, hide: impl FnOnce() -> bool, carry: impl FnOnce() -> bool, show: impl FnOnce() -> bool) -> Landed {
    match () {
        _ if !hidden && !hide() => Landed::StayedInView,
        _ if carry() => Landed::Moved,
        _ if show() => Landed::StayedInView,
        _ => Landed::StayedHidden,
    }
}

fn hide_listed(allowed: HidingAllowed, shell: &Shell, window: HWND) -> bool {
    if hung(window) {
        return false;
    }
    match allowed.hide(shell, window) {
        Ok(()) => true,
        Err(e) => {
            warn!("overview: could not hide {}: {e}", who(window));
            !shown_after_failed_hide(shell, window)
        }
    }
}

fn carry_across(window: HWND, old: HMONITOR, new: HMONITOR) -> bool {
    if hung(window) {
        return false;
    }
    let before = spot_of(window);
    let rect = map_rect(work_area(old), work_area(new), before.rect);
    match put(window, Spot { rect, ..before }) {
        Ok(()) => true,
        Err(e) => {
            warn!("overview: could not move {}: {e}", who(window));
            let _ = put(window, before);
            false
        }
    }
}

struct Ready {
    rearrange: Rearrange,
    only_screen_known: bool,
    top_first: WindowsTopFirst,
    leaving_view: Vec<HWND>,
    before: ShownAndLeft,
    shell: Option<Shell>,
    monitors: (HMONITOR, HMONITOR),
}

fn renumber_and_save(state: &mut State, (from, workspace): (&str, usize), (to, gap): (&str, usize)) -> Result<Option<Ready>, Refused> {
    let (Some(old), Some(new)) = (monitor_named(from), monitor_named(to)) else { return Err(Refused::CantMove) };
    let (from_id, to_id) = (screen_id_of(state, from), screen_id_of(state, to));
    let Some(rearrange) = Rearrange::into_gap((&from_id, workspace), (&to_id, gap)) else { return Ok(None) };
    let count_of = |id: &str| settings::get().count_for(id);
    if let Some(why) = rearrange.refused(count_of) {
        return Err(why);
    }
    let lists_match_the_settings = rearrange.screens().iter().all(|id| monitor_mut(state, id).hidden.len() == count_of(id));
    let hiding_is_off = rearrange.changes_screen() && crate::cloak::layout_unknown();
    if hiding_allowed(state).is_none() || hiding_is_off || !lists_match_the_settings || workspace >= count_of(&from_id) || gap > count_of(&to_id) {
        return Err(Refused::CantMove);
    }
    let shell = rearrange.changes_screen().then(Shell::new).transpose().map_err(|e| {
        warn!("overview: shell unavailable: {e}");
        Refused::CantMove
    })?;
    let leaves_view = rearrange.changes_screen() && monitor_mut(state, &from_id).active == workspace;
    let leaving_view = if leaves_view { to_hide(false, || app_windows_on(old), None, &state.pinned) } else { Vec::new() };
    let before = shown_and_left(state, &rearrange);
    renumber(state, &rearrange);
    let list: Vec<(ScreenId, usize, RawWindow)> = leaving_view.iter().map(|window| (rearrange.to.0.clone(), rearrange.to.1, window.0 as isize)).collect();
    list_only_there(state, &list);
    if let Err(e) = try_save(state) {
        error!("state.txt not saved, no workspace moved: {e}");
        CANT_SAVE.fetch_max(1, Ordering::Relaxed);
        put_back(state, &rearrange, before, &leaving_view);
        return Err(Refused::NotSaved);
    }
    let only_screen_known = state.present.len() == 1 && state.monitors.keys().all(|id| state.present.iter().any(|screen| screen.id == *id));
    let top_first = state.monitors[&rearrange.to.0].hidden[rearrange.to.1].clone();
    Ok(Some(Ready { rearrange, only_screen_known, top_first, leaving_view, before, shell, monitors: (old, new) }))
}

pub fn rearrange(from: (&str, usize), to: (&str, usize)) -> Result<usize, Refused> {
    let ready = {
        let mut state = lock_state();
        renumber_and_save(&mut state, from, to)?
    };
    let Some(ready) = ready else { return Ok(0) };
    let edit = settings::rearrange::edit(&settings::get(), &ready.rearrange, ready.only_screen_known, settings::edit::app_key_in_file);
    let saved = edit.map_or(Ok(()), settings::edit::write);
    let mut state = lock_state();
    if saved.is_err() {
        put_back(&mut state, &ready.rearrange, ready.before, &ready.leaving_view);
        save(&mut state);
        return Err(Refused::NotSaved);
    }
    let stayed = move_windows(&mut state, &ready);
    let Rearrange { from: (from, was), to: (to, now) } = &ready.rearrange;
    info!("overview: {from} workspace {} is now {to} workspace {}, {stayed} window(s) could not go with it", was + 1, now + 1);
    save(&mut state);
    Ok(stayed)
}

fn move_windows(state: &mut State, ready: &Ready) -> usize {
    let (Some(shell), Some(allowed)) = (&ready.shell, hiding_allowed(state)) else { return 0 };
    let (from, to) = (&ready.rearrange.from.0, &ready.rearrange.to.0);
    let reading = ask_for_the_taskbar(state, ready.monitors.0, from, &ready.leaving_view);
    remember_taskbar_order(state, shell, &ready.leaving_view, reading);
    let landings: Vec<(HWND, Landed)> = ready
        .top_first
        .iter()
        .map(|&raw| HWND(raw as *mut _))
        .filter(|&window| win::is_window(Some(window)).as_bool())
        .map(|window| {
            let hidden = !ready.leaving_view.contains(&window);
            let show = || uncloak(shell, window.0 as isize) == Some(true);
            (window, cross(hidden, || hide_listed(allowed, shell, window), || carry_across(window, ready.monitors.0, ready.monitors.1), show))
        })
        .collect();
    let now_shown = state.monitors[from].active;
    for (window, landed) in landings.iter().rev() {
        let raw = window.0 as isize;
        match landed {
            Landed::Moved => {
                claim(state, raw, "you moved its workspace");
                state.spots.insert(raw, (to.clone(), spot_of(*window)));
            }
            Landed::StayedInView => unlist(state, raw),
            Landed::StayedHidden => list_only_there(state, &[(from.clone(), now_shown, raw)]),
        }
    }
    show_what_is_listed_as_shown(state, shell, from);
    for id in [from, to] {
        monitor_mut(state, id).minimized_by_show_desktop.clear();
    }
    state.last_stay_send = None;
    landings.iter().filter(|(_, landed)| *landed != Landed::Moved).count()
}

fn show_what_is_listed_as_shown(state: &mut State, shell: &Shell, id: &str) {
    let active = monitor_mut(state, id).active;
    show_in_taskbar_order(state, shell, id, active);
}

#[cfg(test)]
mod tests;
