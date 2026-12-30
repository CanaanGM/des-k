use super::*;

fn selected_screen() -> Option<(String, usize)> {
    SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        let screen = session.screens.get(session.selected.screen)?;
        Some((screen.device.clone(), screen.shown))
    })
}

pub fn show_workspace(i: usize) -> bool {
    let Some((device, shown)) = selected_screen() else { return false };
    if i < ws::views::count(&device) {
        show_and_stay_open(&device, shown, i);
    }
    true
}

pub fn step_workspace(direction: isize) -> bool {
    let Some((device, shown)) = selected_screen() else { return false };
    show_and_stay_open(&device, shown, ws::switch::step_target(shown, direction, ws::views::count(&device)));
    true
}

pub(super) fn focus_back_after_a_switch(places: &[ws::views::Place], came_from: HWND, device: &str) -> HWND {
    if places.iter().any(|place| place.hwnd == came_from && place.on_screen) {
        return came_from;
    }
    places.iter().find(|place| place.device == device && place.on_screen).map_or(HWND::default(), |place| place.hwnd)
}

pub(super) fn show_and_stay_open(device: &str, shown: usize, i: usize) {
    if i == shown {
        return;
    }
    ws::switch::show_workspace(device, i);
    let places = ws::views::windows();
    SESSION.with_borrow_mut(|session| {
        if let Some(session) = session.as_mut() {
            session.came_from = focus_back_after_a_switch(&places, session.came_from, device);
        }
    });
    rebuild_from(places);
}

pub(super) fn show_and_close(device: &str, shown: usize, i: usize) {
    show_and_stay_open(device, shown, i);
    close(true);
}

pub(super) fn rebuild_after_rearranging() {
    let places = ws::views::windows();
    SESSION.with_borrow_mut(|session| {
        if let Some(session) = session.as_mut()
            && let Some(was_on) = session.laid_out_from.iter().find(|lives| lives.0 == session.came_from).map(|lives| lives.1.clone())
        {
            session.came_from = focus_back_after_a_switch(&places, session.came_from, &was_on);
        }
    });
    rebuild_from(places);
    read_pictures_for_the_new_tiles();
}

fn read_pictures_for_the_new_tiles() {
    let asked = SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        Some((session.screens.first()?.popup, wallpaper_asks(&session.screens)))
    });
    let Some((popup, asks)) = asked else { return };
    wallpaper::check(asks, settings::get().wallpaper_fit);
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(popup), WALL_TIMER, WALL_POLL_MS, None) };
}
