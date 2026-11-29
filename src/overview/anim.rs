use super::*;
use super::layout::Screen;

pub(super) struct Leaving {
    pub(super) screens: Vec<Screen>,
    started: Instant,
    from_alpha: u8,
}

fn ease_out_squared_not_cubed(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(2)
}

fn progress(started: Instant) -> f32 {
    let ms = ui::motion_ms(settings::get().overview_fade_ms);
    if ms == 0 {
        return 1.0;
    }
    ease_out_squared_not_cubed((started.elapsed().as_secs_f32() * 1000.0 / ms as f32).min(1.0))
}

pub(super) fn leave(session: Session) {
    drop(LEAVING.take());
    if settings::get().overview_animation == Animation::Off {
        return drop(session);
    }
    let Session { screens, drag, popups_alpha, .. } = session;
    if drag.is_some() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        unsafe { let _ = ReleaseCapture(); }
    }
    drop(drag);
    let Some(first) = screens.first().map(|screen| screen.popup) else { return };
    for screen in &screens {
        stop_and_let_clicks_through(screen);
    }
    LEAVING.set(Some(Leaving { screens, started: Instant::now(), from_alpha: popups_alpha }));
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(first), ANIM_TIMER, FRAME_MS, None) };
}

fn stop_and_let_clicks_through(screen: &Screen) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = ShowWindow(screen.hover_close_button, SW_HIDE); }
    for id in [CLOSING_TIMER, NOTE_TIMER, REFRESH_TIMER, ANIM_TIMER, WALL_TIMER] {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = KillTimer(Some(screen.popup), id); }
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetWindowLongPtrW(screen.popup, GWL_EXSTYLE, GetWindowLongPtrW(screen.popup, GWL_EXSTYLE) | WS_EX_TRANSPARENT.0 as isize) };
}

fn set_alpha_with_previews(screen: &Screen, alpha: u8) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetLayeredWindowAttributes(screen.popup, COLORREF(0), alpha, LWA_ALPHA); }
    for preview in screen.all_previews().filter_map(|slot| slot.preview.as_ref()) {
        preview.set_opacity(alpha);
    }
}

pub(super) fn fade_in_step(session: &mut Session) -> bool {
    let Some(started) = session.fade_in_started else { return false };
    let eased = progress(started);
    session.popups_alpha = (255.0 * eased).round() as u8;
    for screen in &session.screens {
        set_alpha_with_previews(screen, session.popups_alpha);
    }
    let done = eased >= 1.0;
    if done {
        session.fade_in_started = None;
    }
    done
}

pub(super) fn animation_tick(popup: HWND) {
    if !is_overview_popup(popup) {
        return leaving_tick();
    }
    if SESSION.with_borrow_mut(|session| session.as_mut().is_some_and(fade_in_step)) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = KillTimer(Some(popup), ANIM_TIMER); }
    }
}

fn leaving_tick() {
    let done = LEAVING.with_borrow(|leaving| {
        let Some(leaving) = leaving else { return true };
        let eased = progress(leaving.started);
        let alpha = (leaving.from_alpha as f32 * (1.0 - eased)).round() as u8;
        for screen in &leaving.screens {
            set_alpha_with_previews(screen, alpha);
        }
        eased >= 1.0
    });
    if done {
        drop(LEAVING.take());
    }
}

#[cfg(test)]
mod tests;
