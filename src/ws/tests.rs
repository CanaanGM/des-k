use super::*;

pub(super) fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

pub(super) fn with_hidden(active: usize, hidden: &[&[isize]]) -> Monitor {
    let mut monitor = Monitor::with_workspaces(hidden.len());
    monitor.active = active;
    monitor.hidden = hidden.iter().map(|l| l.to_vec()).collect();
    monitor
}

#[test]
fn back_goes_only_to_a_workspace_that_exists_and_is_not_shown_so_it_never_lands_nowhere() {
    let mut monitor = with_hidden(2, &[&[], &[], &[], &[]]);
    assert_eq!(monitor.back_target(4), None, "des-k just started: no switch yet");
    monitor.last_switch = Some((Instant::now(), 0));
    assert_eq!(monitor.back_target(4), Some(0));
    monitor.last_switch = Some((Instant::now(), 3));
    assert_eq!(monitor.back_target(3), None, "workspace 4 is gone");
    monitor.last_switch = Some((Instant::now(), 2));
    assert_eq!(monitor.back_target(4), None, "already shown");
}

pub(super) fn spot(x: i32, state: char) -> Spot {
    Spot { rect: rect(x, 0, x + 100, 100), state }
}

pub(super) fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut _)
}
