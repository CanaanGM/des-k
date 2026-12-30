use super::*;
use crate::taskbar::{self, Order, Reading};

pub(super) fn ask_for_the_taskbar(state: &State, hmonitor: HMONITOR, name: &str, windows: &[HWND]) -> Option<Reading> {
    let last_switch = state.monitors.get(name).and_then(|monitor| monitor.last_switch).map(|(at, _)| at);
    worth_reading(windows.len(), last_switch, Instant::now()).then(|| taskbar::ask(hmonitor)).flatten()
}

pub(super) fn worth_reading(windows: usize, last_switch: Option<Instant>, now: Instant) -> bool {
    let still_as_des_k_left_it = last_switch.is_some_and(|at| now.saturating_duration_since(at) < TASKBAR_AS_DES_K_LEFT_IT_FOR);
    windows > 1 && !still_as_des_k_left_it
}

pub(super) fn remember_taskbar_order(state: &mut State, shell: &Shell, windows: &[HWND], reading: Option<Reading>) {
    let Some(reading) = reading else { return };
    let started = Instant::now();
    let raws: Vec<RawWindow> = windows.iter().map(|window| window.0 as isize).collect();
    let known: Vec<taskbar::Window> = in_taskbar_order(&state.taskbar_order, &raws)
        .into_iter()
        .map(|raw| {
            let window = HWND(raw as *mut _);
            taskbar::Window { raw, app_id: shell.app_id(window).unwrap_or_default(), title: title(window) }
        })
        .collect();
    let Some(buttons) = reading.wait() else { return };
    let order = taskbar::order_of(&known, &buttons);
    let missed: Vec<String> = order.not_found.iter().map(|&raw| who(HWND(raw as *mut _))).collect();
    let but = if missed.is_empty() { String::new() } else { format!(", no button found for {}", missed.join(", ")) };
    info!("taskbar: read the order of {} of {} windows, the switch waited {} ms for it{but}", order.on_the_taskbar.len(), known.len(), started.elapsed().as_millis());
    keep_order(&mut state.taskbar_order, order);
}

pub(super) fn keep_order(kept: &mut Vec<RawWindow>, read: Order) {
    let now: Vec<RawWindow> = read.on_the_taskbar.into_iter().chain(read.not_found).collect();
    kept.retain(|raw| !now.contains(raw) && win::is_window(Some(HWND(*raw as *mut _))).as_bool());
    kept.extend(now);
}

pub(super) fn comes_last_on_the_taskbar(state: &mut State, raw: RawWindow) {
    state.taskbar_order.retain(|&known| known != raw);
}

pub(super) fn in_taskbar_order(kept: &[RawWindow], windows: &[RawWindow]) -> Vec<RawWindow> {
    let mut ordered = windows.to_vec();
    ordered.sort_by_key(|raw| kept.iter().position(|known| known == raw).unwrap_or(usize::MAX));
    ordered
}

pub(super) fn add_buttons_in_taskbar_order(shell: &Shell, kept: &[RawWindow], shown: &[RawWindow]) -> Vec<RawWindow> {
    in_taskbar_order(kept, shown)
        .into_iter()
        .filter(|&raw| shell.add_taskbar_button(HWND(raw as *mut _)).inspect_err(|e| error!("the taskbar button of {raw:#x} did not come back: {e}, kept to try again")).is_err())
        .collect()
}

#[cfg(test)]
mod tests;
