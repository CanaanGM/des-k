mod act;
pub(super) mod keys;

use super::*;
use act::act;
use crate::settings_page::cards::colors::{caret_at_nearest_digit_edge, enter_hex, enter_if_new, hex_insert, leave_hex};
use crate::settings_page::cards::place::{ACROSS, DOWN, SIZE, whole_percent_of_work_area, set_place};
use crate::settings_page::cards::wallpaper::wall_wheel;
use keys::{hit_at, on_key, point};
use super::edit_box::{BOX_EDIT, BOX_EMPTY_HINT, BOX_FIELD_AS_TAKEN, BOX_FONT, edit_text, place_box};
use super::menu::{close_menu, menu_open};
use super::picker::{EASE_TIMER, How, RING_PICTURE, SQUARE_PICTURE, click_opens_the_picker, ease_finish, ease_step, finish_drag, must_close_quietly, pick_close, pick_down, pick_key, pick_key_up, pick_lost_keys, pick_move, preview_for};
use super::recording::stop_rec;

pub(in crate::settings_page) fn page_is_read_only() -> bool {
    settings::store::parse_error().is_some()
}

fn picker_is_open() -> bool {
    get(|w| w.pick.is_some()) == Some(true)
}

fn stop_recording_if_on() -> bool {
    let recording = get(|w| w.rec.is_some()) == Some(true);
    if recording {
        stop_rec();
    }
    recording
}

fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(h, &mut ps) };
    let mut r = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetClientRect(h, &mut r); }
    let _ = get(|w| {
        buffered(dc, 0, 0, r.right, r.bottom, |mem| {
            let t = painted_theme(w);
            let mut c = Canvas::new(mem, true, w.scale, t, &w.fonts);
            c.boxed((0.0, 0.0, r.right as f32 / w.scale + 1.0, r.bottom as f32 / w.scale + 1.0), 0.0, t.b.bg, None);
            compose(&mut c, w);
        })
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = EndPaint(h, &ps); }
}

fn color_the_text_box(wp: WPARAM) -> LRESULT {
    let (dc, b) = (HDC(wp.0 as *mut _), get(|w| painted_theme(w).b).unwrap_or(theme().b));
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { SetTextColor(dc, ui::color::cref(b.tx)) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { SetBkColor(dc, ui::color::cref(b.card)) };
    LRESULT(crate::finder::text_box_brush(b.card).0 as isize)
}

fn follow_each_key_typed(lp: LPARAM) {
    if let Some(e) = BOX_EDIT.get()
        && e.0 as isize == lp.0
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        && unsafe { GetFocus() } == e
    {
        let text = edit_text(e);
        let words = BOX_FIELD_AS_TAKEN.with_borrow(|f| matches!(f, Some((Ctl::Words, _))));
        let _ = set(|w| if words { w.typed_words = Some(text) } else { w.typed_name = Some(text) });
        repaint_the_whole_box_since_its_hint_shows_only_while_empty(e);
        layout();
    }
}

fn repaint_the_whole_box_since_its_hint_shows_only_while_empty(e: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = InvalidateRect(Some(e), None, true); }
}

fn is_a_held_delete_repeating(vk: VIRTUAL_KEY, repeat: bool) -> bool {
    vk == VK_DELETE && repeat
}

fn on_key_down(h: HWND, wp: WPARAM, lp: LPARAM) {
    let (vk, repeat) = (VIRTUAL_KEY(wp.0 as u16), lp.0 >> 30 & 1 == 1);
    ease_finish();
    if picker_is_open() {
        pick_key(vk, repeat);
    } else if !is_a_held_delete_repeating(vk, repeat) {
        on_key(h, vk);
    }
}

fn pointer_over(w: &Win, ctl: Option<Ctl>) -> PCWSTR {
    match (ctl, &w.screen_picture) {
        (Some(Ctl::Corner), Some(picture)) if picture.corner_leans_like_a_backslash() => IDC_SIZENWSE,
        (Some(Ctl::Corner), Some(_)) => IDC_SIZENESW,
        _ if click_opens_the_picker(w, ctl) => IDC_HAND,
        _ => IDC_ARROW,
    }
}

fn show_the_pointer_for_what_is_under_it(h: HWND) {
    let mut pt = POINT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetCursorPos(&mut pt); }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = ScreenToClient(h, &mut pt); }
    let pointer = get(|w| pointer_over(w, hit_at(w, (pt.x as f32 / w.scale, pt.y as f32 / w.scale)))).unwrap_or(IDC_ARROW);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let _ = unsafe { SetCursor(LoadCursorW(None, pointer).ok()) };
}

fn start_editing_the_hex_box(k: &'static str) -> bool {
    enter_if_new(k);
    get(|w| w.unsaved_hexes.iter().any(|x| x.key == k)) == Some(true)
}

fn type_a_hex_digit(wp: WPARAM) {
    if let Some(Some(Ctl::Hex(k))) = get(|w| w.focus)
        && let Some(c) = char::from_u32(wp.0 as u32).filter(char::is_ascii_hexdigit)
        && start_editing_the_hex_box(k)
    {
        hex_insert(k, &c.to_string());
    }
}

fn on_wheel(wp: WPARAM) {
    ease_finish();
    let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
    if get(menu_open) == Some(true) {
        if get(|w| matches!(w.chooser, Some((Ctl::WallPick(_), ..)))) == Some(true) {
            wall_wheel(delta);
        }
        return;
    }
    scroll_by(-delta / 120.0 * 48.0);
}

fn remember_where_the_press_went_down() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let pos = unsafe { GetMessagePos() };
    let _ = set(|w| w.last_press_px = ((pos & 0xFFFF) as i16 as i32, (pos >> 16 & 0xFFFF) as i16 as i32));
}

fn closed_the_menu_from_outside(lp: LPARAM) -> bool {
    let outside = get(|w| menu_open(w) && hit_at(w, point(lp, w.scale)).is_none()) == Some(true);
    if outside {
        close_menu();
    }
    outside
}

fn takes_the_focus(c: &Ctl) -> bool {
    !matches!(c, Ctl::Item(_) | Ctl::ScreenItem(_) | Ctl::WallTick(_) | Ctl::WsTile(..) | Ctl::ShowTile(..) | Ctl::Corner)
}

fn press_on_the_picture_moves_the_card_there(w: &mut Win, (x, y): (f32, f32)) {
    if w.press == Some(Ctl::Picture)
        && settings::get().indicator_enabled
        && settings::store::parse_error().is_none()
        && let Some(at) = w.hits.iter().find(|h| h.ctl == Ctl::Picture).map(|h| h.at)
    {
        w.custom_drag_percent = Some(whole_percent_of_work_area(at, (x, y)));
    }
}

fn press_on_the_corner_grabs_it(w: &mut Win, at: (f32, f32)) {
    if w.press == Some(Ctl::Corner)
        && let Some(picture) = w.screen_picture
    {
        w.focus = Some(Ctl::Stepper(SIZE));
        w.corner_drag = Some(CornerDrag::start(picture, at));
    }
}

fn press_the_thumb_or_a_control(w: &mut Win, (x, y): (f32, f32)) {
    w.last_input_was_a_key = false;
    match scroll_thumb(w.scroll, w.column_h, w.client_h - w.banners_h, w.banners_h) {
        Some((ty, th)) if x >= w.client_w - 12.0 && y > w.banners_h && w.menu.is_none() => {
            let on_the_thumb = (ty..ty + th).contains(&y);
            let grab = if on_the_thumb { y - ty } else { th / 2.0 };
            w.thumb_grabbed_at = Some(grab);
        }
        _ => {
            w.press = hit_at(w, (x, y));
            if let Some(p) = w.press.filter(takes_the_focus) {
                w.focus = Some(p.keyboard_stop());
            }
            press_on_the_picture_moves_the_card_there(w, (x, y));
            press_on_the_corner_grabs_it(w, (x, y));
        }
    }
}

fn leave_and_enter_hex_boxes(was: Option<Ctl>, lp: LPARAM) {
    let now = get(|w| w.focus).flatten();
    if let Some(Ctl::Hex(k)) = was
        && now != was
    {
        leave_hex(k);
    }
    if let Some(Ctl::Hex(k)) = now
        && let Some(at) = get(|w| w.hits.iter().find(|x| x.ctl == Ctl::Hex(k)).map(|x| x.at)).flatten()
    {
        let x = get(|w| point(lp, w.scale).0).unwrap_or(0.0);
        enter_hex(k, Some(caret_at_nearest_digit_edge(at, x)));
    }
}

fn on_press(h: HWND, wp: WPARAM, lp: LPARAM) {
    remember_where_the_press_went_down();
    ease_finish();
    if stop_recording_if_on() {
        return;
    }
    if picker_is_open() {
        pick_down(h, lp);
        return;
    }
    if closed_the_menu_from_outside(lp) {
        return;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetCapture(h); }
    let was = get(|w| w.focus).flatten();
    let _ = set(|w| press_the_thumb_or_a_control(w, point(lp, w.scale)));
    leave_and_enter_hex_boxes(was, lp);
    place_box();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = PostMessageW(Some(h), WM_MOUSEMOVE, wp, lp); }
    repaint();
}

fn scroll_for_the_thumb_dragged_to(w: &Win, lp: LPARAM) -> Option<f32> {
    let (_, y) = point(lp, w.scale);
    let view = w.client_h - w.banners_h;
    let (_, th) = scroll_thumb(w.scroll, w.column_h, view, w.banners_h)?;
    let grab = w.thumb_grabbed_at?;
    Some((y - grab - w.banners_h - 4.0) / (view - 8.0 - th) * (w.column_h - view))
}

fn move_the_custom_spot(w: &mut Win, lp: LPARAM) -> bool {
    let at = w.hits.iter().find(|h| h.ctl == Ctl::Picture).map(|h| h.at);
    match (w.custom_drag_percent, at) {
        (Some(_), Some(at)) => {
            w.custom_drag_percent = Some(whole_percent_of_work_area(at, point(lp, w.scale)));
            true
        }
        _ => false,
    }
}

fn resize_by_the_corner(w: &mut Win, lp: LPARAM) -> bool {
    let to = point(lp, w.scale);
    w.corner_drag.as_mut().map(|drag| drag.move_to(to)).is_some()
}

fn hover_changed(w: &mut Win, lp: LPARAM) -> bool {
    let hover = hit_at(w, point(lp, w.scale));
    std::mem::replace(&mut w.hover, hover) != hover
}

fn hear_when_the_mouse_leaves(h: HWND) {
    let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = TrackMouseEvent(&mut tme); }
}

fn on_mouse_move(h: HWND, lp: LPARAM) {
    if let Some((part, pt)) = get(|w| w.pick.as_ref().and_then(|p| p.dragging).map(|d| (d, point(lp, w.scale)))).flatten() {
        pick_move(part, pt);
        return;
    }
    let drag = get(|w| scroll_for_the_thumb_dragged_to(w, lp)).flatten();
    if let Some(to) = drag {
        scroll_to(to);
    } else if set(|w| move_the_custom_spot(w, lp) || resize_by_the_corner(w, lp)) == Some(true) {
        layout();
    } else if set(|w| hover_changed(w, lp)) == Some(true) {
        hear_when_the_mouse_leaves(h);
        layout();
    }
}

fn write_the_custom_spot_across_then_down(x: f64, y: f64) {
    set_place(ACROSS, x);
    set_place(DOWN, y);
}

fn click_released_where_it_was_pressed(w: &mut Win, lp: LPARAM) -> Option<Ctl> {
    let was = w.press.take();
    let dragged = w.thumb_grabbed_at.take().is_some();
    let now = hit_at(w, point(lp, w.scale));
    (!dragged && was.is_some() && was == now).then_some(was).flatten()
}

fn take_what_was_dragged_before_releasing_the_mouse_clears_it() -> (Option<(f64, f64)>, Option<CornerDrag>) {
    let dragged = set(|w| (w.custom_drag_percent.take(), w.corner_drag.take())).unwrap_or_default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { let _ = ReleaseCapture(); }
    dragged
}

fn on_release(lp: LPARAM) {
    let (custom_spot, corner) = take_what_was_dragged_before_releasing_the_mouse_clears_it();
    if let Some((x, y)) = custom_spot {
        write_the_custom_spot_across_then_down(x, y);
    }
    if let Some(drag) = corner {
        set_place(SIZE, drag.size as f64);
    }
    let click = set(|w| click_released_where_it_was_pressed(w, lp)).flatten();
    if let Some(c) = click {
        act(c);
    }
    repaint();
}

fn on_size(wp: WPARAM, lp: LPARAM) {
    if wp.0 as u32 == SIZE_MINIMIZED {
        return;
    }
    ease_finish();
    if set(|w| {
        w.client_w = (lp.0 & 0xFFFF) as f32 / w.scale;
        w.client_h = ((lp.0 >> 16) & 0xFFFF) as f32 / w.scale;
        w.menu = None;
        w.chooser = None;
    })
    .is_some()
    {
        pick_close(How::Keep { from_the_card: false });
        layout();
    }
}

fn keep_the_least_size(h: HWND, lp: LPARAM) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let mm = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
    let (min_w, min_h) = outer_size_for_client(h, CLIENT_W, CLIENT_MIN_H);
    mm.ptMinTrackSize = POINT { x: min_w, y: min_h };
}

fn close_what_is_open_as_the_focus_leaves() {
    stop_recording_if_on();
    pick_close(How::Keep { from_the_card: false });
    if get(menu_open) == Some(true) {
        close_menu();
    }
}

fn on_activate(wp: WPARAM) {
    if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
        close_what_is_open_as_the_focus_leaves();
    }
    refresh();
}

fn on_destroy(h: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(h), EASE_TIMER); }
    RING_PICTURE.set(None);
    SQUARE_PICTURE.set(None);
    BOX_EDIT.set(None);
    BOX_FONT.set(0);
    BOX_FIELD_AS_TAKEN.set(None);
    BOX_EMPTY_HINT.set((String::new(), 0));
    crate::keys::record(h, false);
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { let _ = UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None); }
    drop(PAGE.with_borrow_mut(Option::take));
}

fn follow_the_dpi(h: HWND, dpi: usize, to: RECT) {
    let scale = dpi as f32 / 96.0;
    let (vw, vh) = set(|w| {
        w.scale = scale;
        w.fonts = Fonts::new(scale);
        (w.client_w, w.client_h)
    })
    .unwrap_or((CLIENT_W, CLIENT_H));
    let (ww, wh) = outer_size_for_client(h, vw, vh);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let (work, _) = work_and_screen_rects(unsafe { MonitorFromRect(&to, MONITOR_DEFAULTTONEAREST) });
    let no_taller_than_the_screen = wh.min(work.bottom - work.top);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(h, None, to.left, to.top, ww, no_taller_than_the_screen, SWP_NOZORDER | SWP_NOACTIVATE); }
    layout();
}

fn rebuild_the_picker_preview(w: &mut Win, t: Theme) {
    if let Some(p) = w.pick.as_mut() {
        p.preview = preview_for(t, p.key, p.color);
    }
}

fn follow_the_theme(h: HWND) {
    crate::ui::refresh();
    let t = theme();
    if set(|w| {
        rebuild_the_picker_preview(w, t);
        std::mem::replace(&mut w.theme, t) != t
    }) == Some(true)
    {
        dark_title(h, &t);
        layout();
    }
    if get(must_close_quietly) == Some(true) {
        pick_close(How::Quiet);
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
pub(super) unsafe extern "system" fn wndproc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::uia::let_go_when_gone(h, m, wp);
    match m {
        WM_PAINT => paint(h),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT => return color_the_text_box(wp),
        WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => follow_each_key_typed(lp),
        WM_KEYDOWN => on_key_down(h, wp, lp),
        WM_KEYUP => pick_key_up(VIRTUAL_KEY(wp.0 as u16)),
        WM_KILLFOCUS => pick_lost_keys(),
        WM_TIMER if wp.0 == EASE_TIMER => ease_step(),
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            show_the_pointer_for_what_is_under_it(h);
            return LRESULT(1);
        }
        WM_CHAR if picker_is_open() => {}
        WM_CHAR => type_a_hex_digit(wp),
        WM_MOUSEWHEEL => on_wheel(wp),
        WM_LBUTTONDOWN => on_press(h, wp, lp),
        WM_MOUSEMOVE => on_mouse_move(h, lp),
        WM_MOUSELEAVE => {
            let _ = set(|w| w.hover = None);
            layout();
        }
        WM_LBUTTONUP => on_release(lp),
        WM_CAPTURECHANGED => {
            let _ = set(|w| {
                w.thumb_grabbed_at = None;
                w.custom_drag_percent = None;
                w.corner_drag = None;
            });
            finish_drag();
        }
        WM_SIZE => on_size(wp, lp),
        WM_GETMINMAXINFO => keep_the_least_size(h, lp),
        WM_ACTIVATE => on_activate(wp),
        WM_GETOBJECT => match get(|w| w.tree.clone()) {
            Some(tree) => return uia::answer_tree(h, wp, lp, &tree),
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            None => return unsafe { DefWindowProcW(h, m, wp, lp) },
        },
        WM_DESTROY => on_destroy(h),
        WM_DPICHANGED => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
            let suggested = unsafe { *(lp.0 as *const RECT) };
            follow_the_dpi(h, wp.0 & 0xFFFF, suggested);
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(h);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            return unsafe { DefWindowProcW(h, m, wp, lp) };
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests;
