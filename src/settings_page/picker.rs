pub(super) mod draw;

use super::*;
use crate::settings_page::cards::colors::{color_edit, color_title, path_of, ws_index};
use crate::settings_page::input::keys::{hit_at, point};
use draw::{Place, part_at, wheel_at};

pub(super) struct ColorPick {
    pub(super) key: &'static str,
    pub(super) swatch_to_refocus: Option<Ctl>,
    pub(super) anchor: Anchor,
    pub(super) file_raw_at_open: Option<toml_edit::Value>,
    pub(super) color_at_open: u32,
    pub(super) file_holds: u32,
    pub(super) color: u32,
    pub(super) hsv: ui::color::Hsv,
    pub(super) preview: Option<Theme>,
    pub(super) write_in_flight: Option<u32>,
    pub(super) not_saved_because: Option<String>,
    pub(super) a_write_worked: bool,
    pub(super) held_edit: Option<(String, Vec<String>)>,
    pub(super) placed: Option<Place>,
    pub(super) scroll_at_open: f32,
    pub(super) opening_click: Option<OpeningClick>,
    pub(super) focus: Stop,
    pub(super) last_swatch: usize,
    pub(super) dragging: Option<Part>,
    pub(super) held_arrow: Option<VIRTUAL_KEY>,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Anchor {
    Tile(String, usize),
    Show(String, usize),
    Swatch(&'static str),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Stop {
    Swatches(usize),
    Ring,
    Square,
    Done,
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Part {
    Ring,
    Square,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct OpeningClick {
    down_at_px: (i32, i32),
    presses_count_again_at: Instant,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Ease {
    from: f32,
    to: f32,
    start: Instant,
    ms: u32,
    shows_the_card_at_the_end: bool,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Geo {
    pub(super) plugged_in_tile_rows: Vec<(String, Bx)>,
    pub(super) tiles: Vec<(String, usize, Bx)>,
    pub(super) overview_picture: Option<Bx>,
    pub(super) overview_screens: Vec<(String, Bx)>,
    pub(super) overview_tiles: Vec<(String, usize, Bx)>,
    pub(super) swatches: Vec<(&'static str, Bx)>,
    pub(super) colors_legend: Option<Bx>,
}

pub(super) const PICK_W: f32 = 388.0;
pub(super) const PICK_H: f32 = 326.0;
const NOT_SAVED: &str = "Not saved: couldn't update the file.";
pub(super) const EASE_TIMER: usize = 1;
const EASE_OUT_MS: u32 = 150;
const CARD_GAP: f32 = 8.0;
const RING_AND_HOVER_OUTSET: f32 = 4.0;
const VERY_CLOSE_COLOR_DISTANCE: f32 = 10.0;
const PRESETS_PER_ROW: usize = 3;

type ScaleBits = u32;
type HueBits = u32;

thread_local! {
    pub(super) static RING_PICTURE: RefCell<Option<(ScaleBits, ui::canvas::Picture)>> = const { RefCell::new(None) };
    pub(super) static SQUARE_PICTURE: RefCell<Option<(ScaleBits, HueBits, ui::canvas::Picture)>> = const { RefCell::new(None) };
}

type Same = bool;

fn lowest_other_workspace_with_this_or_a_close_color(color: u32, me: usize, ws: &[u32; 9], n: usize) -> Option<(usize, Same)> {
    (0..n.min(9)).filter(|&j| j != me).find_map(|j| match ws[j] {
        c if c == color => Some((j, true)),
        c if ui::color::distance(c, color) < VERY_CLOSE_COLOR_DISTANCE => Some((j, false)),
        _ => None,
    })
}

fn ease_to(to: f32, shows_the_card_at_the_end: bool) {
    let ms = ui::motion_ms(EASE_OUT_MS);
    let h = set(|w| {
        let to = to.clamp(0.0, (w.column_h - (w.client_h - w.banners_h)).max(0.0));
        if ms == 0 || (to - w.scroll).abs() < 0.5 {
            w.scroll = to;
            return None;
        }
        w.picker_scroll = Some(Ease { from: w.scroll, to, start: Instant::now(), ms, shows_the_card_at_the_end });
        Some(w.hwnd)
    })
    .flatten();
    if let Some(h) = h {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SetTimer(Some(h), EASE_TIMER, 16, None) };
    }
}

fn stop_the_ease_timer(h: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(h), EASE_TIMER); }
}

pub(super) fn ease_step() {
    let done = set(|w| {
        let Some(e) = w.picker_scroll else { return true };
        let k = (e.start.elapsed().as_secs_f32() * 1000.0 / e.ms as f32).clamp(0.0, 1.0);
        let max = (w.column_h - (w.client_h - w.banners_h)).max(0.0);
        let eased_out = 1.0 - (1.0 - k).powi(3);
        w.scroll = (e.from + (e.to - e.from) * eased_out).clamp(0.0, max);
        k >= 1.0
    });
    match done {
        Some(true) => {
            if let Some(h) = hwnd() {
                stop_the_ease_timer(h);
            }
            ease_finish();
        }
        Some(false) => {
            lay();
            repaint();
        }
        None => {}
    }
}

pub(super) fn ease_finish() {
    let Some(h) = set(|w| w.picker_scroll.take().map(|e| {
        w.scroll = e.to;
        w.hwnd
    }))
    .flatten() else {
        return;
    };
    stop_the_ease_timer(h);
    layout();
}

pub(super) fn file_color(s: &Settings, key: &str) -> Option<u32> {
    match ws_index(key) {
        Some(i) => Some(s.ws_colors[i].unwrap_or(ui::WS[i])),
        None => match s.accent {
            settings::Accent::Rgb(c) => Some(c),
            settings::Accent::Windows => None,
        },
    }
}

fn changed_outside_the_picker(now: Option<u32>, file_holds: u32, write_in_flight: Option<u32>) -> bool {
    now.is_none_or(|c| c != file_holds && Some(c) != write_in_flight)
}

pub(super) fn must_close_quietly(w: &Win) -> bool {
    let Some(p) = &w.pick else { return false };
    let s = settings::get();
    w.theme.hc || settings::store::parse_error().is_some() || ws_index(p.key).is_some_and(|i| i >= s.most()) || changed_outside_the_picker(file_color(&s, p.key), p.file_holds, p.write_in_flight)
}

pub(super) fn preview_for(t: Theme, key: &str, color: u32) -> Option<Theme> {
    let shown = ws_index(key).map_or(t.b.acc, |i| t.b.ws[i]);
    (!t.hc && shown != color).then(|| {
        let l = ui::look();
        ui::theme_preview(l.apps_light, l, ws_index(key), color)
    })
}

fn show_color(w: &mut Win, color: u32, hsv: ui::color::Hsv) {
    let theme = w.theme;
    if let Some(p) = w.pick.as_mut() {
        (p.color, p.hsv, p.not_saved_because) = (color, hsv, None);
        p.preview = preview_for(theme, p.key, color);
    }
}

pub(super) fn pick_open(key: &'static str, anchor: Anchor, swatch_to_refocus: Option<Ctl>) {
    ease_finish();
    let s = settings::get();
    let Some(color) = file_color(&s, key) else { return };
    if ws_index(key).is_some_and(|i| i >= s.most()) || settings::store::parse_error().is_some() {
        return;
    }
    let file_raw_at_open = settings::edit::raw_at(&path_of(key));
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let wait = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
    let _ = set(|w| {
        if w.theme.hc || w.pick.is_some() {
            return;
        }
        let preset = ui::PRESETS.iter().position(|&c| c == color);
        w.pick = Some(ColorPick {
            key,
            swatch_to_refocus,
            anchor,
            file_raw_at_open,
            color_at_open: color,
            file_holds: color,
            color,
            hsv: ui::color::hsv_of(color, (0.0, 0.0, 0.0)),
            preview: None,
            write_in_flight: None,
            not_saved_because: None,
            a_write_worked: false,
            held_edit: None,
            placed: None,
            scroll_at_open: w.scroll,
            opening_click: (!w.last_input_was_a_key).then(|| OpeningClick { down_at_px: w.last_press_px, presses_count_again_at: Instant::now() + wait }),
            focus: preset.map_or(Stop::Ring, Stop::Swatches),
            last_swatch: preset.unwrap_or(0),
            dragging: None,
            held_arrow: None,
        });
    });
    layout();
}

pub(super) fn windows_words(why: &str) -> String {
    why.rsplit_once(" (").map_or(why.to_string(), |(_, w)| w.trim_end_matches(')').to_string())
}

fn pick_write(edit: Edit, value: u32) -> bool {
    if set(|w| w.pick.as_mut().map(|p| p.write_in_flight = Some(value))).flatten().is_none() {
        return false;
    }
    let result = settings::edit::write(edit);
    let _ = set(|w| {
        let theme = w.theme;
        let Some(p) = w.pick.as_mut() else { return };
        p.write_in_flight = None;
        match &result {
            Ok(()) => (p.file_holds, p.a_write_worked, p.not_saved_because) = (value, true, None),
            Err(why) => {
                (p.not_saved_because, p.color) = (Some(windows_words(why)), p.file_holds);
                p.hsv = ui::color::hsv_of(p.file_holds, p.hsv);
            }
        }
        p.preview = preview_for(theme, p.key, p.color);
    });
    result.is_ok()
}

fn save_the_shown_color() {
    if let Some((key, color)) = get(|w| w.pick.as_ref().filter(|p| p.color != p.file_holds).map(|p| (p.key, p.color))).flatten() {
        pick_write(color_edit(key, color), color);
    }
    layout();
}

fn undo_edit(key: &str, file_raw_at_open: Option<&toml_edit::Value>, now: Option<&toml_edit::Value>) -> Option<Edit> {
    let without_decor = |v: &toml_edit::Value| {
        let mut v = v.clone();
        v.decor_mut().clear();
        v.to_string()
    };
    if file_raw_at_open.map(without_decor) == now.map(without_decor) {
        return None;
    }
    Some(match file_raw_at_open {
        Some(v) => Edit::At(path_of(key), v.clone()),
        None => Edit::Remove(path_of(key)),
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum How {
    Keep { from_the_card: bool },
    Undo,
    Quiet,
}

fn failed_save_note_after_close(not_saved_because: Option<&String>, a_write_worked: bool, how: How, title: String, was: Option<(String, String)>) -> Option<(String, String)> {
    match not_saved_because {
        Some(why) if how != How::Undo => Some((title, why.clone())),
        _ if a_write_worked => None,
        _ => was,
    }
}

pub(super) fn pick_close(how: How) {
    ease_finish();
    let Some((h, dragging, key, color, file_holds, color_at_open, file_raw_at_open)) = set(|w| {
        let p = w.pick.as_mut()?;
        p.held_arrow = None;
        Some((w.hwnd, p.dragging.take(), p.key, p.color, p.file_holds, p.color_at_open, p.file_raw_at_open.clone()))
    })
    .flatten() else {
        return;
    };
    if dragging.is_some() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        unsafe { let _ = ReleaseCapture(); }
    }
    let write_worked = match how {
        How::Keep { .. } if color != file_holds => pick_write(color_edit(key, color), color),
        How::Undo => match undo_edit(key, file_raw_at_open.as_ref(), settings::edit::raw_at(&path_of(key)).as_ref()) {
            Some(edit) => pick_write(edit, color_at_open),
            None => true,
        },
        _ => true,
    };
    if !write_worked {
        return layout();
    }
    let banners_h_before = get(|w| w.banners_h).unwrap_or(0.0);
    let Some(p) = set(|w| w.pick.take()).flatten() else { return layout() };
    RING_PICTURE.set(None);
    SQUARE_PICTURE.set(None);
    let _ = set(|w| {
        w.failed_save = failed_save_note_after_close(p.not_saved_because.as_ref(), p.a_write_worked, how, color_title(p.key), w.failed_save.take());
        if p.held_edit.is_some() {
            w.hand_edit_banner = p.held_edit.clone();
        }
        if p.swatch_to_refocus.is_some() {
            w.focus = p.swatch_to_refocus;
        }
        (w.hover, w.press) = (None, None);
    });
    lay();
    let banners_grew_by = get(|w| w.banners_h).unwrap_or(banners_h_before) - banners_h_before;
    if banners_grew_by != 0.0 {
        let _ = set(|w| w.scroll += banners_grew_by);
        lay();
    }
    if matches!(how, How::Keep { from_the_card: true } | How::Undo) {
        ease_to(p.scroll_at_open + banners_grew_by, false);
    }
    layout();
    if let Some(tree) = get(|w| w.tree.clone()) {
        uia::focus_moved(h, &tree, WHO);
    }
}

fn within_the_opening_double_click(opening_click: Option<OpeningClick>, at: (i32, i32), now: Instant, (cx, cy): (i32, i32)) -> bool {
    opening_click.is_some_and(|g| now < g.presses_count_again_at && (at.0 - g.down_at_px.0).abs() * 2 <= cx && (at.1 - g.down_at_px.1).abs() * 2 <= cy)
}

fn start_dragging_or_press(w: &mut Win, pt: (f32, f32)) -> Option<Part> {
    w.last_input_was_a_key = false;
    let at = w.pick.as_ref()?.placed?;
    let ((cx, cy), sq) = wheel_at(at, w.scale);
    let Some(part) = part_at((pt.0 - cx, pt.1 - cy), sq.2 / 2.0) else {
        w.press = hit_at(w, pt);
        return None;
    };
    let p = w.pick.as_mut()?;
    p.dragging = Some(part);
    p.focus = if part == Part::Ring { Stop::Ring } else { Stop::Square };
    Some(part)
}

pub(super) fn pick_down(h: HWND, lp: LPARAM) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let double_click_rect = unsafe { (GetSystemMetrics(SM_CXDOUBLECLK), GetSystemMetrics(SM_CYDOUBLECLK)) };
    let Some((pt, part_of_the_opening_double_click, inside_the_card)) = get(|w| {
        let p = w.pick.as_ref()?;
        let pt = point(lp, w.scale);
        let inside = p.placed.is_none_or(|at| pt.0 >= at.x && pt.0 < at.x + PICK_W && pt.1 >= at.y && pt.1 < at.y + PICK_H);
        Some((pt, within_the_opening_double_click(p.opening_click, w.last_press_px, Instant::now(), double_click_rect), inside))
    })
    .flatten() else {
        return;
    };
    if part_of_the_opening_double_click {
        return;
    }
    if !inside_the_card {
        return pick_close(How::Keep { from_the_card: false });
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetCapture(h); }
    let dragging = set(|w| start_dragging_or_press(w, pt)).flatten();
    match dragging {
        Some(part) => pick_move(part, pt),
        None => layout(),
    }
}

pub(super) fn pick_move(part: Part, pt: (f32, f32)) {
    let _ = set(|w| {
        let Some((at, (h, s, v))) = w.pick.as_ref().and_then(|p| Some((p.placed?, p.hsv))) else { return };
        let ((cx, cy), sq) = wheel_at(at, w.scale);
        let hsv = match part {
            Part::Ring => ((pt.0 - cx).atan2(-(pt.1 - cy)).to_degrees().rem_euclid(360.0), s, v),
            Part::Square => (h, ((pt.0 - sq.0) / sq.2).clamp(0.0, 1.0), (1.0 - (pt.1 - sq.1) / sq.3).clamp(0.0, 1.0)),
        };
        show_color(w, ui::color::rgb_of(hsv), hsv);
    });
    layout();
}

pub(super) fn finish_drag() {
    if set(|w| w.pick.as_mut().and_then(|p| p.dragging.take())).flatten().is_some() {
        save_the_shown_color();
    }
}

pub(super) fn pick_preset(i: usize) {
    let _ = set(|w| {
        let Some(p) = w.pick.as_mut() else { return };
        (p.focus, p.last_swatch) = (Stop::Swatches(i), i);
        let (c, hsv) = (ui::PRESETS[i], ui::color::hsv_of(ui::PRESETS[i], p.hsv));
        show_color(w, c, hsv);
    });
    save_the_shown_color();
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Arrow {
    Swatch(usize),
    Hsv(ui::color::Hsv),
}

fn arrow(focus: Stop, vk: VIRTUAL_KEY, shift: bool, (h, s, v): ui::color::Hsv) -> Option<Arrow> {
    let degrees_or_percent = if shift { 10.0 } else { 1.0 };
    match focus {
        Stop::Swatches(i) => {
            let n = match vk {
                VK_LEFT => i.checked_sub(1)?,
                VK_RIGHT => i + 1,
                VK_UP => i.checked_sub(PRESETS_PER_ROW)?,
                VK_DOWN => i + PRESETS_PER_ROW,
                _ => return None,
            };
            (n < ui::PRESETS.len()).then_some(Arrow::Swatch(n))
        }
        Stop::Ring => match vk {
            VK_LEFT => Some(Arrow::Hsv(((h.round() - degrees_or_percent).rem_euclid(360.0), s, v))),
            VK_RIGHT => Some(Arrow::Hsv(((h.round() + degrees_or_percent).rem_euclid(360.0), s, v))),
            _ => None,
        },
        Stop::Square => {
            let d = degrees_or_percent / 100.0;
            Some(Arrow::Hsv(match vk {
                VK_LEFT => (h, (s - d).max(0.0), v),
                VK_RIGHT => (h, (s + d).min(1.0), v),
                VK_UP => (h, s, (v + d).min(1.0)),
                VK_DOWN => (h, s, (v - d).max(0.0)),
                _ => return None,
            }))
        }
        Stop::Done | Stop::Cancel => None,
    }
}

fn tab(focus: Stop, back: bool, color: u32, last: usize) -> Stop {
    const TAB_ORDER: [Stop; 5] = [Stop::Swatches(0), Stop::Ring, Stop::Square, Stop::Done, Stop::Cancel];
    let i = TAB_ORDER.iter().position(|s| std::mem::discriminant(s) == std::mem::discriminant(&focus)).unwrap_or(0);
    match TAB_ORDER[(i + if back { 4 } else { 1 }) % 5] {
        Stop::Swatches(_) => Stop::Swatches(ui::PRESETS.iter().position(|&c| c == color).unwrap_or(last)),
        s => s,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum KeyDoes {
    Close(How),
    Pick(usize),
    TabOrArrow,
    Nothing,
}

fn key_does(vk: VIRTUAL_KEY, focus: Stop, repeat: bool) -> KeyDoes {
    match (vk, focus) {
        (VK_RETURN | VK_SPACE | VK_ESCAPE, _) if repeat => KeyDoes::Nothing,
        (VK_ESCAPE, _) | (VK_RETURN | VK_SPACE, Stop::Cancel) => KeyDoes::Close(How::Undo),
        (VK_RETURN, _) | (VK_SPACE, Stop::Done) => KeyDoes::Close(How::Keep { from_the_card: true }),
        (VK_SPACE, Stop::Swatches(i)) => KeyDoes::Pick(i),
        (VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, _) => KeyDoes::TabOrArrow,
        _ => KeyDoes::Nothing,
    }
}

fn move_the_tab_focus(shift: bool) {
    let _ = set(|w| {
        if let Some(p) = w.pick.as_mut() {
            p.focus = tab(p.focus, shift, p.color, p.last_swatch);
            if let Stop::Swatches(i) = p.focus {
                p.last_swatch = i;
            }
        }
    });
    layout();
}

fn show_the_arrows_color_until_its_key_up_saves(vk: VIRTUAL_KEY, shift: bool) {
    let _ = set(|w| {
        let Some(p) = w.pick.as_mut() else { return };
        let (c, hsv) = match arrow(p.focus, vk, shift, p.hsv) {
            Some(Arrow::Swatch(n)) => {
                (p.focus, p.last_swatch) = (Stop::Swatches(n), n);
                (ui::PRESETS[n], ui::color::hsv_of(ui::PRESETS[n], p.hsv))
            }
            Some(Arrow::Hsv(hsv)) => (ui::color::rgb_of(hsv), hsv),
            None => return,
        };
        p.held_arrow = Some(vk);
        show_color(w, c, hsv);
    });
    layout();
}

pub(super) fn pick_key(vk: VIRTUAL_KEY, repeat: bool) {
    let Some(focus) = set(|w| {
        w.last_input_was_a_key = true;
        w.pick.as_ref().map(|p| p.focus)
    })
    .flatten() else {
        return;
    };
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match key_does(vk, focus, repeat) {
        KeyDoes::Close(how) => pick_close(how),
        KeyDoes::Pick(i) => pick_preset(i),
        KeyDoes::Nothing => repaint(),
        KeyDoes::TabOrArrow if vk == VK_TAB => move_the_tab_focus(shift),
        KeyDoes::TabOrArrow => show_the_arrows_color_until_its_key_up_saves(vk, shift),
    }
}

pub(super) fn pick_key_up(vk: VIRTUAL_KEY) {
    let up = set(|w| w.pick.as_mut().is_some_and(|p| p.held_arrow == Some(vk) && p.held_arrow.take().is_some()));
    if up == Some(true) {
        save_the_shown_color();
    }
}

pub(super) fn pick_lost_keys() {
    if set(|w| w.pick.as_mut().is_some_and(|p| p.held_arrow.take().is_some())) == Some(true) {
        save_the_shown_color();
    }
}

pub(super) fn click_opens_the_picker(w: &Win, ctl: Option<Ctl>) -> bool {
    !w.theme.hc && settings::store::parse_error().is_none() && w.rec.is_none() && matches!(ctl, Some(Ctl::WsTile(..) | Ctl::ShowTile(..) | Ctl::Swatch(_)))
}

#[cfg(test)]
mod tests;
