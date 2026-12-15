use super::*;
use super::draw::paint_close_button;
use super::layout::{Hit, LivePreview, Screen, inside, live_preview};

const DRAGGED_OPACITY: u8 = 102;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Aim {
    Tile(usize),
    Spread,
}

pub(super) struct Ghost {
    popup: HWND,
    size: (i32, i32),
    window_size: (i32, i32),
    tile_sized: bool,
    preview: Option<LivePreview>,
}

impl Drop for Ghost {
    fn drop(&mut self) {
        self.preview = None;
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = DestroyWindow(self.popup); }
    }
}

fn ghost_size(window_size: (i32, i32), w: i32) -> (i32, i32) {
    (w, (w as i64 * window_size.1.max(1) as i64 / window_size.0.max(1) as i64) as i32)
}

pub(super) enum Stage {
    StillAClick,
    Moving(Ghost),
    Cancelled,
}

#[derive(Clone)]
pub(super) struct WindowHome {
    pub(super) device: String,
    pub(super) workspace: usize,
}

pub(super) struct Drag {
    pub(super) window: HWND,
    pub(super) home: WindowHome,
    pub(super) pressed_at_on_screen: POINT,
    pub(super) pressed_screen_scale: f32,
    pub(super) stage: Stage,
    pub(super) would_drop_on: Option<(usize, Aim)>,
}

pub(super) fn aim_rects(screen: &Screen, aim: Aim) -> Vec<RECT> {
    match aim {
        Aim::Tile(i) => screen.tile_ring(i).into_iter().collect(),
        Aim::Spread => screen.spread_aim_ring_sides().to_vec(),
    }
}

fn drag_ghost(source: HWND, scale: f32) -> Option<Ghost> {
    let real = ws::screens::real_rect(source);
    let window_size = ((real.right - real.left).max(1), (real.bottom - real.top).max(1));
    let (w, h) = ghost_size(window_size, (GHOST_W * scale).round() as i32);
    let popup = ui::popup(GHOST_CLASS, Some(ghost_wndproc), WS_EX_TOPMOST | WS_EX_NOACTIVATE, false)?;
    ui::border(popup, ui::theme().b.tx);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(popup, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
    let full = RECT { left: 0, top: 0, right: w, bottom: h };
    Some(Ghost { popup, size: (w, h), window_size, tile_sized: false, preview: live_preview(popup, source, full, full) })
}

fn hit_on_screen(popup: HWND, point: POINT) -> Option<(String, usize, Hit)> {
    SESSION.with_borrow(|session| {
        let screen = session.as_ref()?.screens.iter().find(|screen| screen.popup == popup)?;
        Some((screen.device.clone(), screen.shown, screen.hit(point)))
    })
}

fn on_click(popup: HWND, point: POINT) {
    match hit_on_screen(popup, point) {
        Some((_, _, Hit::SpreadWindow(window))) => go_to_window(window),
        Some((device, shown, Hit::Tile(i) | Hit::Mini { tile: i, .. })) => show_and_stay_open(&device, shown, i),
        Some((.., Hit::Background)) => close(true),
        None => {}
    }
}

pub(super) fn on_double_click(popup: HWND, point: POINT) {
    match hit_on_screen(popup, point) {
        Some((device, shown, Hit::Tile(i) | Hit::Mini { tile: i, .. })) => show_and_close(&device, shown, i),
        _ => on_press(popup, point),
    }
}

pub(super) fn on_middle_click(popup: HWND, point: POINT) {
    let hit = SESSION.with_borrow(|session| session.as_ref().filter(|session| session.drag.is_none())?.screens.iter().find(|screen| screen.popup == popup).map(|screen| screen.hit(point)));
    if let Some(Hit::SpreadWindow(window)) = hit {
        ask_window_to_close(popup, window);
    }
}

pub(super) fn on_press(popup: HWND, point: POINT) {
    let pressed_at_on_screen = cursor();
    let started = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let screen = session.screens.iter().find(|screen| screen.popup == popup)?;
        let (window, workspace) = match screen.hit(point) {
            Hit::SpreadWindow(window) => (window, screen.shown),
            Hit::Mini { tile, window } => (window, tile),
            _ => return None,
        };
        let home = WindowHome { device: screen.device.clone(), workspace };
        session.drag = Some(Drag { window, home, pressed_at_on_screen, pressed_screen_scale: screen.scale, stage: Stage::StillAClick, would_drop_on: None });
        Some(())
    });
    if started.is_some() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { SetCapture(popup) };
    }
}

pub(super) fn dim_dragged_preview(window: HWND, dim: bool) {
    let opacity = if dim && !ui::theme().hc { DRAGGED_OPACITY } else { 255 };
    SESSION.with_borrow(|session| {
        for screen in session.iter().flat_map(|session| &session.screens) {
            for preview in screen.all_previews().filter(|slot| slot.hwnd == window).filter_map(|slot| slot.preview.as_ref()) {
                preview.set_opacity(opacity);
            }
        }
    });
}

struct Pointed {
    screen: usize,
    aim: Option<Aim>,
    over_band: bool,
}

fn pointed_at(session: &Session, point: POINT, home: &WindowHome) -> Option<Pointed> {
    let i = session.screens.iter().position(|screen| inside(&screen.monitor_rect, point))?;
    let screen = &session.screens[i];
    let local = POINT { x: point.x - screen.monitor_rect.left, y: point.y - screen.monitor_rect.top };
    let is_home = |workspace: usize| (screen.device.as_str(), workspace) == (home.device.as_str(), home.workspace);
    let aim = match screen.tiles.iter().position(|tile| inside(&tile.rect, local)) {
        Some(tile) => (!is_home(tile)).then_some(Aim::Tile(tile)),
        None => (inside(&screen.spread_area(), local) && !is_home(screen.shown)).then_some(Aim::Spread),
    };
    Some(Pointed { screen: i, aim, over_band: local.y < screen.band_h() })
}

enum Press {
    Cancelled,
    Held { window: HWND, pressed_at_on_screen: POINT, scale: f32, moving: bool },
}

fn press_now() -> Option<Press> {
    SESSION.with_borrow(|session| {
        let drag = session.as_ref()?.drag.as_ref()?;
        let moving = match &drag.stage {
            Stage::StillAClick => false,
            Stage::Moving(_) => true,
            Stage::Cancelled => return Some(Press::Cancelled),
        };
        Some(Press::Held { window: drag.window, pressed_at_on_screen: drag.pressed_at_on_screen, scale: drag.pressed_screen_scale, moving })
    })
}

pub(super) fn drag_move() -> bool {
    let point = cursor();
    let Some(press) = press_now() else { return false };
    let Press::Held { window, pressed_at_on_screen, scale, moving } = press else { return true };
    if !moving && !start_moving(window, pressed_at_on_screen, scale, point) {
        return true;
    }
    let on = SESSION.with_borrow(|session| session.as_ref().and_then(|session| session.screens.iter().find(|screen| inside(&screen.monitor_rect, point)).map(|screen| screen.popup)));
    if let Some(popup) = on {
        select_screen_under_mouse(popup);
    }
    let Some((ghost, (w, h), resized, rects)) = aim_and_size_ghost(point) else { return true };
    invalidate_rects(rects);
    let flags = if resized.is_some() { SWP_NOACTIVATE | SWP_SHOWWINDOW } else { SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(ghost, Some(HWND_TOPMOST), point.x - w / 2, point.y - h / 2, w, h, flags); }
    true
}

fn start_moving(window: HWND, pressed_at_on_screen: POINT, scale: f32, point: POINT) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let (drag_x, drag_y) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
    if (point.x - pressed_at_on_screen.x).abs() <= drag_x && (point.y - pressed_at_on_screen.y).abs() <= drag_y {
        return false;
    }
    let Some(ghost) = drag_ghost(window, scale) else {
        warn!("overview: drag preview for {} not created", ws::views::who(window));
        return false;
    };
    let old = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        session.drag.as_mut()?.stage = Stage::Moving(ghost);
        session.hovered.take()
    });
    hover_changed(old);
    dim_dragged_preview(window, true);
    invalidate_rects(SESSION.with_borrow(|session| session.as_ref().map(Session::rects_a_drag_repaints)).unwrap_or_default());
    true
}

type GhostMove = (HWND, (i32, i32), Option<(i32, i32)>, Vec<(HWND, RECT)>);

fn aim_and_size_ghost(point: POINT) -> Option<GhostMove> {
    SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let home = session.drag.as_ref()?.home.clone();
        let Pointed { screen, aim, over_band } = pointed_at(session, point, &home).unwrap_or(Pointed { screen: usize::MAX, aim: None, over_band: false });
        let before = session.drag.as_ref()?.would_drop_on;
        let now = aim.map(|aim| (screen, aim));
        let rects = aim_rects_to_repaint(session, before, now);
        let tile = session.screens.get(screen).map(|screen| (screen.tile_size().0, screen.size().0, screen.scale));
        let drag = session.drag.as_mut()?;
        drag.would_drop_on = now;
        let Stage::Moving(ghost) = &mut drag.stage else { return None };
        let resized = tile.and_then(|tile| resize_ghost_on_crossing_the_band(ghost, over_band, tile, drag.pressed_screen_scale));
        Some((ghost.popup, ghost.size, resized, rects))
    })
}

fn aim_rects_to_repaint(session: &Session, before: Option<(usize, Aim)>, now: Option<(usize, Aim)>) -> Vec<(HWND, RECT)> {
    [before, now]
        .into_iter()
        .flatten()
        .filter(|_| before != now)
        .flat_map(|(k, aim)| aim_rects(&session.screens[k], aim).into_iter().map(move |rect| (k, rect)))
        .map(|(k, rect)| (session.screens[k].popup, rect))
        .collect()
}

fn resize_ghost_on_crossing_the_band(ghost: &mut Ghost, over_band: bool, (tile_w, screen_w, screen_scale): (i32, i32, f32), pressed_screen_scale: f32) -> Option<(i32, i32)> {
    if over_band == ghost.tile_sized {
        return None;
    }
    ghost.tile_sized = over_band;
    let w = if over_band {
        ((ghost.window_size.0 as i64 * tile_w as i64 / screen_w.max(1) as i64) as i32).max((GHOST_LEAST_OVER_BAND * screen_scale).round() as i32)
    } else {
        (GHOST_W * pressed_screen_scale).round() as i32
    };
    ghost.size = ghost_size(ghost.window_size, w);
    if let Some(preview) = &ghost.preview {
        preview.draw_whole_into(RECT { left: 0, top: 0, right: ghost.size.0, bottom: ghost.size.1 });
    }
    Some(ghost.size)
}

pub(super) fn on_release(popup: HWND, point: POINT) {
    let marks = SESSION.with_borrow(|session| session.as_ref().map(Session::rects_a_drag_repaints)).unwrap_or_default();
    let drag = SESSION.with_borrow_mut(|session| session.as_mut()?.drag.take());
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { let _ = ReleaseCapture(); }
    if let Some(drag) = &drag
        && !matches!(drag.stage, Stage::StillAClick)
    {
        dim_dragged_preview(drag.window, false);
        invalidate_rects(marks);
    }
    match drag {
        Some(Drag { stage: Stage::Cancelled, .. }) => {}
        Some(drag @ Drag { stage: Stage::Moving(_), .. }) => drop_where_released(drag),
        _ => on_click(popup, point),
    }
}

pub(super) fn capture_lost() {
    let marks = SESSION.with_borrow(|session| session.as_ref().map(Session::rects_a_drag_repaints)).unwrap_or_default();
    if let Some(drag) = SESSION.with_borrow_mut(|session| session.as_mut()?.drag.take()) {
        dim_dragged_preview(drag.window, false);
        invalidate_rects(marks);
    }
}

pub(super) fn cancel_drag() -> bool {
    let marks = SESSION.with_borrow(|session| session.as_ref().map(Session::rects_a_drag_repaints)).unwrap_or_default();
    let old = SESSION.with_borrow_mut(|session| {
        let drag = session.as_mut()?.drag.as_mut()?;
        drag.would_drop_on = None;
        matches!(drag.stage, Stage::Moving(_)).then(|| (drag.window, std::mem::replace(&mut drag.stage, Stage::Cancelled)))
    });
    let Some((window, _)) = old else { return false };
    dim_dragged_preview(window, false);
    invalidate_rects(marks);
    true
}

fn drop_where_released(drag: Drag) {
    let point = cursor();
    let target = SESSION.with_borrow(|session| {
        session.as_ref()?.screens.iter().find_map(|screen| {
            let monitor = screen.monitor_rect;
            inside(&monitor, point).then(|| (screen.popup, screen.device.clone(), screen.drop_target(POINT { x: point.x - monitor.left, y: point.y - monitor.top })))
        })
    });
    let (window, home) = (drag.window, drag.home.clone());
    drop(drag);
    let Some((popup, device, Some(to))) = target else { return };
    if (device.as_str(), to) == (home.device.as_str(), home.workspace) {
        return;
    }
    match ws::moves::place(window, &device, to) {
        Ok(()) => {
            if to != ws::views::active(&device) {
                stop_giving_focus_back_to(window);
            }
            rebuild();
        }
        Err(Miss::Gone) => {
            info!("overview: a window is gone");
            rebuild();
        }
        Err(Miss::CantMove | Miss::Unplugged) => show_note(popup, Note::CantMove),
    }
}

fn stop_giving_focus_back_to(window: HWND) {
    SESSION.with_borrow_mut(|session| {
        if let Some(session) = session.as_mut().filter(|session| session.came_from == window) {
            session.came_from = HWND::default();
        }
    });
}

fn select_screen_under_mouse(popup: HWND) {
    let rects = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let i = session.screens.iter().position(|screen| screen.popup == popup)?;
        if i == session.selected.screen {
            return None;
        }
        let marks = |session: &Session| {
            let screen = session.screens.get(session.selected.screen)?;
            Some([Some(screen.bar_strip()), session.selected.window.and_then(|window| screen.ring_and_label_rect(window))].into_iter().flatten().map(|rect| (screen.popup, rect)).collect::<Vec<_>>())
        };
        let mut out = marks(session).unwrap_or_default();
        session.selected = Selected { screen: i, window: session.screens[i].top_left_window() };
        out.extend(marks(session).unwrap_or_default());
        Some(out)
    });
    invalidate_rects(rects.unwrap_or_default());
}

pub(super) fn track_hover(popup: HWND, point: POINT) {
    select_screen_under_mouse(popup);
    let changed = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let screen = session.screens.iter().find(|screen| screen.popup == popup)?;
        let hit = screen.hit(point);
        let new = match hit {
            Hit::SpreadWindow(window) => Some((popup, window)),
            _ => None,
        };
        let tile = match hit {
            Hit::Tile(tile) | Hit::Mini { tile, .. } => Some((popup, tile)),
            _ => None,
        };
        let old_tile = std::mem::replace(&mut session.hovered_tile, tile);
        let tiles: Vec<(HWND, RECT)> = if old_tile != tile {
            [old_tile, tile].into_iter().flatten().filter_map(|(popup, i)| session.screens.iter().find(|screen| screen.popup == popup)?.tile_ring(i).map(|rect| (popup, rect))).collect()
        } else {
            Vec::new()
        };
        let old = std::mem::replace(&mut session.hovered, new);
        Some(((old != new).then_some(old), tiles))
    });
    let Some((hover, tiles)) = changed else { return };
    invalidate_rects(tiles);
    if let Some(old) = hover {
        hover_changed(old);
    }
}

pub(super) fn hover_changed(old: Option<PopupAndWindow>) {
    let Some((buttons, marks)) = SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        let spot = |screen: &Screen| session.hovered.filter(|(popup, _)| *popup == screen.popup).and_then(|(_, window)| screen.close_button_spot(window));
        let ring_and_label_or_whole_popup = |(popup, window): PopupAndWindow| {
            let screen = session.screens.iter().find(|screen| screen.popup == popup);
            (popup, screen.and_then(|screen| screen.ring_and_label_rect(window)))
        };
        let buttons = session.screens.iter().map(|screen| (screen.hover_close_button, spot(screen))).collect::<Vec<_>>();
        Some((buttons, [old, session.hovered].into_iter().flatten().map(ring_and_label_or_whole_popup).collect::<Vec<_>>()))
    }) else {
        return;
    };
    for (button, spot) in buttons {
        match spot {
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            Some(point) => unsafe { let _ = SetWindowPos(button, Some(HWND_TOPMOST), point.x, point.y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); },
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            None => unsafe { let _ = ShowWindow(button, SW_HIDE); },
        }
    }
    for (popup, rect) in marks {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { let _ = InvalidateRect(Some(popup), rect.as_ref().map(|rect| rect as *const RECT), false); }
    }
}

pub(super) fn on_close_button_click() {
    if let Some((popup, window)) = SESSION.with_borrow(|session| session.as_ref().and_then(|session| session.hovered)) {
        ask_window_to_close(popup, window);
    }
}

fn start_hot_close_button(button: HWND) {
    CLOSE_BUTTON_HOT.set(true);
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: button, dwHoverTime: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { TrackMouseEvent(&mut track) };
    paint_close_button(button, true);
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
pub(super) unsafe extern "system" fn close_button_wndproc(button: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE if !CLOSE_BUTTON_HOT.get() => {
            start_hot_close_button(button);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            CLOSE_BUTTON_HOT.set(false);
            paint_close_button(button, false);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            paint_close_button(button, CLOSE_BUTTON_HOT.get());
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            on_close_button_click();
            LRESULT(0)
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(button, message, wparam, lparam) },
    }
}

fn paint_plain_card(popup: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let dc = BeginPaint(popup, &mut paint);
        let card = CreateSolidBrush(ui::color::cref(ui::theme().b.card));
        FillRect(dc, &paint.rcPaint, card);
        let _ = DeleteObject(card.into());
        let _ = EndPaint(popup, &paint);
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn ghost_wndproc(popup: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            paint_plain_card(popup);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            ui::border(popup, ui::theme().b.tx);
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            let _ = unsafe { InvalidateRect(Some(popup), None, false) };
            LRESULT(0)
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(popup, message, wparam, lparam) },
    }
}
