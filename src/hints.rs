use std::cell::RefCell;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{UIA_PaneControlTypeId, UIA_TextControlTypeId},
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        Input::KeyboardAndMouse::{GetActiveWindow, GetFocus, IsWindowEnabled, SetFocus, VIRTUAL_KEY, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT},
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::controls::record;
use crate::settings::{self, Action, Combo, Motion, Owner, Settings, edit::Edit};
use crate::setup::{self, GaveBack, Row as PadRow, State};
use crate::ui::{self, Theme, canvas::{Bx, Canvas, buffered}, color::{mix, op}, dark_title, fonts::F};
use crate::uia::{self, Node, Tree};
use crate::ws::switch::Source;

mod draw;
pub(crate) mod rows;

use draw::{Fit, Place, compose, paint_button};
use rows::{Does, Pad, PadNote, View, after_recording, list, read_now, touchpad_column_words};

const CLASS: PCWSTR = w!("des-k-hints");
const TITLE: &str = "Shortcut hints";
const STYLE_WITH_NO_MINIMIZE_BOX: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);

const ID_SET_OR_CHANGE: i32 = 101;
const ID_REMOVE: i32 = 102;
const ID_TOUCHPAD_NOTE: i32 = 103;
const ID_MOVE_IT_HERE: i32 = 104;
const ID_CANCEL_RECORDING: i32 = 105;
const ID_SETTINGS: i32 = 106;
const IDS_IN_TAB_ORDER: [i32; 6] = [ID_SET_OR_CHANGE, ID_REMOVE, ID_TOUCHPAD_NOTE, ID_MOVE_IT_HERE, ID_CANCEL_RECORDING, ID_SETTINGS];

const CLIENT_W: f32 = 960.0;
const CLIENT_H: f32 = 640.0;
const SIDE_PADDING: f32 = 32.0;
const MIDDLE_TOP: f32 = 88.0;
const KEYBOARD_COLUMN_W: f32 = 480.0;
const COLUMN_GAP: f32 = 16.0;
const TOUCHPAD_COLUMN_X: f32 = SIDE_PADDING + KEYBOARD_COLUMN_W + COLUMN_GAP;
const TOUCHPAD_COLUMN_W: f32 = CLIENT_W - SIDE_PADDING - TOUCHPAD_COLUMN_X;
const CARD_HEADER: f32 = 37.0;
const KEY_ROW: f32 = 36.0;
const BUTTON_H: f32 = 32.0;
const KEY_CAP_H: f32 = 22.0;
const FOCUS_RING_ROOM: f32 = 4.0;
const LEAST_CLIENT_H: f32 = 320.0;
const WHEEL_NOTCH: f32 = 120.0;
const SCROLL_PER_NOTCH: f32 = 48.0;

const COPILOT_LINE: &str = "The Copilot key works as Right Ctrl, so Win Ctrl keys work with it.";
const REMOTE_APP_LINE: &str =
    "A remote control app (TeamViewer, AnyDesk, Remote Desktop) can keep these keys from working while it has focus. Click another window first, and they work again.";

#[derive(Clone, PartialEq, Debug)]
enum Rec {
    Idle,
    Recording(Option<(String, String)>),
    Clash { combo: Combo, title: String, sub: String, other: Option<(&'static str, Vec<Combo>)> },
}

struct Win {
    hwnd: HWND,
    dpi: u32,
    scale: f32,
    theme: Theme,
    view: View,
    rec: Rec,
    save_error: Option<String>,
    places: Vec<Place>,
    buttons: Vec<(i32, HWND)>,
    focus_while_inactive: Option<HWND>,
    fit: Fit,
    scroll: f32,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
    static TREE: Tree = Tree::default();
}

fn get<R>(f: impl FnOnce(&Win) -> R) -> Option<R> {
    ui::get(&WIN, "hints get", f)
}

fn set<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    ui::set(&WIN, "hints set", f)
}

fn window() -> Option<HWND> {
    get(|win| win.hwnd)
}

impl Win {
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn narrator_tree(&self) -> Node {
        let rect = |(x, y, w, h): Bx| RECT { left: self.px(x), top: self.px(y), right: self.px(x + w), bottom: self.px(y + h) };
        let text = |name: String, at: Bx| Node { role: UIA_TextControlTypeId, name, rect: rect(at), ..Node::default() };
        let keys = |combos: &[Vec<String>]| if combos.is_empty() { "No key".to_string() } else { combos.iter().map(|caps| caps.join(" ")).collect::<Vec<_>>().join(", or ") };
        let middle = (0.0, MIDDLE_TOP, CLIENT_W, self.fit.shown);
        let mut kids = vec![text(TITLE.into(), (SIDE_PADDING, 16.0, CLIENT_W - 2.0 * SIDE_PADDING, 32.0))];
        for row in self.view.around.iter().chain(&self.view.windows) {
            kids.push(text(format!("{}: {}", row.title, keys(&row.keys)), (SIDE_PADDING, MIDDLE_TOP, KEYBOARD_COLUMN_W, self.fit.shown)));
        }
        kids.push(text(self.view.act_on_line.into(), middle));
        kids.push(text(REMOTE_APP_LINE.into(), middle));
        if self.view.copilot {
            kids.push(text(COPILOT_LINE.into(), middle));
        }
        let (status, note, _) = touchpad_column_words(self.view.pad);
        kids.push(text(format!("Touchpad: {status}"), (TOUCHPAD_COLUMN_X, MIDDLE_TOP, TOUCHPAD_COLUMN_W, 20.0)));
        if let Some(PadNote { title, line, .. }) = note {
            kids.push(text(format!("{title}. {line}"), (TOUCHPAD_COLUMN_X, MIDDLE_TOP, TOUCHPAD_COLUMN_W, self.fit.shown)));
        }
        for (fingers, gestures) in &self.view.cards {
            for gesture in gestures {
                let what = match &gesture.once {
                    Does::Name(name) => name.clone(),
                    Does::Nothing => "Nothing".into(),
                    Does::Types(keys) => format!("Types {}", keys.join(" ")),
                };
                let how = if gesture.motion == Motion::Tap { "tap".to_string() } else { format!("swipe {}", gesture.motion.word()) };
                let twice = gesture.twice.as_ref().map_or(String::new(), |twice| format!(", {}", twice.to_lowercase()));
                kids.push(text(format!("{fingers} fingers, {how}: {what}{twice}"), (TOUCHPAD_COLUMN_X, MIDDLE_TOP, TOUCHPAD_COLUMN_W, self.fit.shown)));
            }
        }
        let opens = if self.view.opens_with.is_empty() { "Opens with: no key".to_string() } else { format!("Opens with {}", keys(&list(&self.view.opens_with))) };
        kids.push(text(opens, (SIDE_PADDING, self.fit.height - BUTTON_H - 20.0, 400.0, BUTTON_H)));
        Node { role: UIA_PaneControlTypeId, name: TITLE.into(), rect: rect((0.0, 0.0, CLIENT_W, self.fit.height)), kids, ..Node::default() }
    }
}

fn work_area(window: HWND, dpi_change_rect: Option<RECT>) -> Option<RECT> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let monitor = unsafe {
        match dpi_change_rect {
            Some(at) => MonitorFromRect(&at, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
        }
    };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(info.rcWork)
}

fn window_rect_around(client: RECT, dpi: u32) -> RECT {
    let mut rect = client;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = AdjustWindowRectExForDpi(&mut rect, STYLE_WITH_NO_MINIMIZE_BOX, false, WINDOW_EX_STYLE(0), dpi); }
    rect
}

fn client_h_that_fits(work_h_px: i32, dpi: u32, scale: f32) -> f32 {
    let frame = window_rect_around(RECT::default(), dpi);
    (work_h_px - (frame.bottom - frame.top)) as f32 / scale
}

type Buttons = Vec<(i32, HWND)>;

fn lay_out(height: f32) -> Option<(Vec<Place>, Buttons, Node)> {
    set(|win| {
        let fonts = ui::fonts::fonts(win.scale);
        let mut places = vec![];
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { GetDC(None) };
        let c = Canvas::new(dc, false, win.scale, win.theme, &fonts);
        win.fit = compose(&c, &mut places, &win.view, &win.rec, win.save_error.as_deref(), height, win.scroll);
        drop(c);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { ReleaseDC(None, dc) };
        win.scroll = win.scroll.clamp(0.0, (win.fit.content - win.fit.shown).max(0.0));
        win.places.clone_from(&places);
        (places, win.buttons.clone(), win.narrator_tree())
    })
}

fn resize_window(window: HWND, size_px: (i32, i32), dpi: u32, dpi_change_rect: Option<RECT>, work: Option<RECT>) {
    let outer = window_rect_around(RECT { left: 0, top: 0, right: size_px.0, bottom: size_px.1 }, dpi);
    let (outer_w, outer_h) = (outer.right - outer.left, outer.bottom - outer.top);
    let mut now = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetWindowRect(window, &mut now) };
    let (x, mut y) = dpi_change_rect.map_or((now.left, now.top), |to| (to.left, to.top));
    if let Some(work) = work.filter(|_| outer_h > now.bottom - now.top || dpi_change_rect.is_some()) {
        y = y.min(work.bottom - outer_h).max(work.top);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(window, None, x, y, outer_w, outer_h, SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn clip_to_the_middle(button: HWND, place_y_px: i32, size_px: (i32, i32), middle_px: (i32, i32)) -> bool {
    let (top, bottom) = ((middle_px.0 - place_y_px).max(0), (middle_px.1 - place_y_px).min(size_px.1));
    if bottom <= top {
        return false;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let region_the_button_now_owns = CreateRectRgn(0, top, size_px.0, bottom);
        SetWindowRgn(button, Some(region_the_button_now_owns), true);
    }
    true
}

fn place_buttons(places: &[Place], buttons: &[(i32, HWND)], px: impl Fn(f32) -> i32, middle_px: (i32, i32)) {
    for (id, button) in buttons {
        let shown = places.iter().find(|place| place.id == *id).is_some_and(|place| {
            let (x, y) = (px(place.bx.0 - FOCUS_RING_ROOM), px(place.bx.1 - FOCUS_RING_ROOM));
            let size = (px(place.bx.0 + place.bx.2 + FOCUS_RING_ROOM) - x, px(place.bx.1 + place.bx.3 + FOCUS_RING_ROOM) - y);
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            unsafe {
                let _ = SetWindowTextW(*button, &HSTRING::from(place.label));
                let _ = MoveWindow(*button, x, y, size.0, size.1, true);
            }
            !place.scrolls || clip_to_the_middle(*button, y, size, middle_px)
        });
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe {
            if shown {
                let _ = ShowWindow(*button, SW_SHOWNA);
                let _ = InvalidateRect(Some(*button), None, false);
            } else {
                let _ = ShowWindow(*button, SW_HIDE);
            }
        }
    }
}

fn move_focus_off_hidden_buttons(window: HWND, places: &[Place], buttons: &[(i32, HWND)]) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let usable = |button: HWND| buttons.iter().any(|(_, known)| *known == button) && unsafe { IsWindowVisible(button).as_bool() && IsWindowEnabled(button).as_bool() };
    let first = IDS_IN_TAB_ORDER.iter().copied().find(|id| places.iter().any(|place| place.id == *id && !place.scrolls));
    let Some(first_shown) = buttons.iter().find(|(id, _)| Some(*id) == first).map(|(_, button)| *button) else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    if unsafe { GetActiveWindow() } == window && !usable(unsafe { GetFocus() }) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { SetFocus(Some(first_shown)) };
    }
    let _ = set(|win| {
        if win.focus_while_inactive.is_some_and(|focused| !usable(focused)) {
            win.focus_while_inactive = Some(first_shown);
        }
    });
}

fn relayout(dpi_change_rect: Option<RECT>) {
    let Some((window, scale, dpi)) = get(|win| (win.hwnd, win.scale, win.dpi)) else { return };
    let work = work_area(window, dpi_change_rect);
    let fits = work.map_or(CLIENT_H, |work| client_h_that_fits(work.bottom - work.top, dpi, scale));
    let height = CLIENT_H.min(fits).max(LEAST_CLIENT_H);
    let Some((places, buttons, tree)) = lay_out(height) else { return };
    TREE.with(|shared| {
        if let Ok(mut current) = shared.try_lock() {
            *current = tree;
        }
    });
    let px = |v: f32| (v * scale).round() as i32;
    resize_window(window, (px(CLIENT_W), px(height)), dpi, dpi_change_rect, work);
    let middle_px = (px(MIDDLE_TOP), px(MIDDLE_TOP) + get(|win| px(win.fit.shown)).unwrap_or(0));
    place_buttons(&places, &buttons, px, middle_px);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { InvalidateRect(Some(window), None, false) };
    move_focus_off_hidden_buttons(window, &places, &buttons);
}

fn scroll_by(dy: f32) {
    let moved = set(|win| {
        let scroll = (win.scroll + dy).clamp(0.0, (win.fit.content - win.fit.shown).max(0.0));
        (scroll != win.scroll).then(|| win.scroll = scroll)
    });
    if moved.flatten().is_some() {
        relayout(None);
    }
}

pub fn refresh() {
    if window().is_none() {
        return;
    }
    let view = read_now();
    if set(|win| std::mem::replace(&mut win.view, view.clone()) != view) == Some(true) {
        relayout(None);
    }
}

fn page_keys_scroll(window: HWND, msg: &MSG) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if msg.message != WM_KEYDOWN || (msg.hwnd != window && !unsafe { IsChild(window, msg.hwnd) }.as_bool()) {
        return false;
    }
    let page = get(|win| (win.fit.shown - 40.0).max(20.0)).unwrap_or(0.0);
    let dy = match VIRTUAL_KEY(msg.wParam.0 as u16) {
        VK_PRIOR => -page,
        VK_NEXT => page,
        _ => return false,
    };
    scroll_by(dy);
    true
}

pub fn took_key(msg: &MSG) -> bool {
    let Some(window) = window() else { return false };
    if page_keys_scroll(window, msg) {
        return true;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let took = unsafe { IsDialogMessageW(window, msg) }.as_bool();
    if took {
        scroll_to_the_focused_touchpad_note_button();
    }
    took
}

fn scroll_to_the_focused_touchpad_note_button() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let focused = unsafe { GetFocus() };
    let dy = get(|win| {
        let note = win.buttons.iter().find(|(id, button)| *id == ID_TOUCHPAD_NOTE && *button == focused)?;
        let place = win.places.iter().find(|place| place.id == note.0)?;
        let (top, bottom) = (MIDDLE_TOP + FOCUS_RING_ROOM, MIDDLE_TOP + win.fit.shown - FOCUS_RING_ROOM);
        if place.bx.1 < top {
            Some(place.bx.1 - top)
        } else if place.bx.1 + place.bx.3 > bottom {
            Some(place.bx.1 + place.bx.3 - bottom)
        } else {
            None
        }
    });
    if let Some(Some(dy)) = dy {
        scroll_by(dy);
    }
}

fn under_mouse() -> (HMONITOR, RECT) {
    screen_for(Source::Pointer)
}

fn screen_for(from: Source) -> (HMONITOR, RECT) {
    let (monitor, _) = crate::ws::switch::target(from);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetMonitorInfoW(monitor, &mut info); }
    (monitor, info.rcWork)
}

fn centre(window: HWND, work: RECT) {
    let mut rect = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    let (outer_w, outer_h) = (rect.right - rect.left, rect.bottom - rect.top);
    let (x, y) = ((work.left + work.right - outer_w) / 2, ((work.top + work.bottom - outer_h) / 2).max(work.top));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn bring(window: HWND) {
    let (monitor, work) = under_mouse();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) } != monitor {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _move_first_since_the_new_dpi_may_resize_it = unsafe { SetWindowPos(window, None, work.left, work.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        centre(window, work);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(window) };
}

pub fn show() {
    match window() {
        Some(window) => bring(window),
        None => open(Source::Pointer),
    }
}

pub fn toggle(from: Source) {
    let Some(window) = window() else { return open(from) };
    let (monitor, _) = under_mouse();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) } == monitor {
        close(window);
    } else {
        bring(window);
    }
}

fn register_class(program: HINSTANCE) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: program, lpszClassName: CLASS, hCursor: arrow, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let _fails_harmlessly_when_it_opens_again = unsafe { RegisterClassW(&class) };
}

fn create_buttons(window: HWND, program: HINSTANCE) -> Vec<(i32, HWND)> {
    let style = WINDOW_STYLE(WS_CHILD.0 | WS_TABSTOP.0 | BS_OWNERDRAW as u32);
    let make = |id: i32| {
        let menu = HMENU(id as isize as *mut core::ffi::c_void);
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("BUTTON"), w!(""), style, 0, 0, 0, 0, Some(window), Some(menu), Some(program), None) }.ok().map(|button| (id, button))
    };
    IDS_IN_TAB_ORDER.into_iter().filter_map(make).collect()
}

fn open(from: Source) {
    ui::canvas::gdiplus();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else { return };
    let program: HINSTANCE = module.into();
    register_class(program);
    let (_, work) = screen_for(from);
    let tray_window_keeps_it_off_the_taskbar = crate::tray::window();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let window = match unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(TITLE), STYLE_WITH_NO_MINIMIZE_BOX, work.left, work.top, 100, 100, tray_window_keeps_it_off_the_taskbar, None, Some(program), None) } {
        Ok(window) => window,
        Err(e) => return warn!("hints: no window: {e}"),
    };
    if let Some(icon) = crate::tray::draw_icon() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize))) };
    }
    let buttons = create_buttons(window, program);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let dpi = unsafe { GetDpiForWindow(window) };
    let theme = ui::theme();
    dark_title(window, &theme);
    ui::transitions(window, false);
    let view = read_now();
    WIN.with_borrow_mut(|win| {
        *win = Some(Win { hwnd: window, dpi, scale: dpi as f32 / 96.0, theme, view, rec: Rec::Idle, save_error: None, places: vec![], buttons, focus_while_inactive: None, fit: Fit::default(), scroll: 0.0 })
    });
    relayout(None);
    centre(window, work);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
    }
    info!("hints: opened");
}

fn close(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(window); }
}

fn start_rec() {
    let Some(window) = window() else { return };
    crate::settings_page::recording::cancel_recording();
    crate::welcome::cancel_recording();
    let _ = set(|win| {
        win.rec = Rec::Recording(None);
        win.save_error = None;
    });
    record::start(Some(window));
    relayout(None);
    focus_button(ID_CANCEL_RECORDING);
}

fn stop_rec() {
    let Some(window) = window() else { return };
    record::stop(Some(window));
    let _ = set(|win| win.rec = Rec::Idle);
    relayout(None);
    focus_button(ID_SET_OR_CHANGE);
}

pub fn cancel_recording() {
    if get(|win| win.rec != Rec::Idle) == Some(true) {
        stop_rec();
    }
}

fn focus_button(id: i32) {
    if let Some(Some(button)) = get(|win| win.buttons.iter().find(|(known, _)| *known == id).map(|(_, button)| *button)) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = SetFocus(Some(button)); }
    }
}

fn save(edit: Edit) {
    let failed = settings::edit::write(edit).err();
    let _ = set(|win| win.save_error = failed);
    refresh();
    relayout(None);
}

pub fn owns(window: HWND) -> bool {
    self::window() == Some(window)
}

const WORDS: record::Words = record::Words { not_savable: ("This key can't be saved; try another", "Use a letter, a number row digit, F1 to F24, an arrow, or Home, End, Page Up, Page Down, Insert, Delete, Space, Enter, Tab, or Esc with a modifier. Still recording."), no_mods: ("Hold Win, Ctrl, Alt or Shift with the key.", "A combo needs at least one of them. Still recording; Esc alone cancels."), ..record::WORDS };

pub fn recorded(vk: u16, mods: u8) {
    if !matches!(get(|win| win.rec.clone()), Some(Rec::Recording(_))) {
        return;
    }
    if vk == VK_ESCAPE.0 && mods == 0 {
        return stop_rec();
    }
    if let Err((title, sub)) = record::check(vk, mods, record::Kind::Combo, &WORDS) {
        let _ = set(|win| win.rec = Rec::Recording(Some((title.into(), sub.into()))));
        return relayout(None);
    }
    let Some(window) = window() else { return };
    record::stop(Some(window));
    let combo = Combo { mods, vk };
    match after_recording(&settings::get(), combo) {
        None => stop_rec(),
        Some(Rec::Idle) => {
            let _ = set(|win| win.rec = Rec::Idle);
            save(Edit::Combos("shortcuts.hints", vec![combo]));
            focus_button(ID_SET_OR_CHANGE);
        }
        Some(clash) => {
            let _ = set(|win| win.rec = clash);
            relayout(None);
            focus_button(ID_CANCEL_RECORDING);
        }
    }
}

fn move_here() {
    let Some(Rec::Clash { combo, other, .. }) = get(|win| win.rec.clone()) else { return };
    let mine = Edit::Combos("shortcuts.hints", vec![combo]);
    let edit = match other {
        Some((key, rest)) => Edit::Pair(Box::new(mine), Box::new(Edit::Combos(key, rest))),
        None => mine,
    };
    let _ = set(|win| win.rec = Rec::Idle);
    save(edit);
    focus_button(ID_SET_OR_CHANGE);
}

fn esc_backs_out_of_the_prompt_first(window: HWND) {
    match get(|win| win.rec.clone()) {
        Some(Rec::Idle) | None => close(window),
        Some(_) => stop_rec(),
    }
}

fn on_command(window: HWND, id: i32) {
    match id {
        ID_SET_OR_CHANGE => start_rec(),
        ID_REMOVE => save(Edit::Combos("shortcuts.hints", vec![])),
        ID_TOUCHPAD_NOTE if matches!(get(|win| win.view.pad), Some(Pad::ReadingAndWindowsOff | Pad::ReadingOffWindowsRunsItsOwn)) => save(Edit::Value("touchpad.enabled", true.into())),
        ID_TOUCHPAD_NOTE => crate::settings_page::open(Some(crate::settings_page::rows::Section::Touchpad)),
        ID_MOVE_IT_HERE => move_here(),
        ID_CANCEL_RECORDING => stop_rec(),
        ID_SETTINGS => crate::settings_page::open(Some(crate::settings_page::rows::Section::Shortcuts)),
        _ if id == IDCANCEL.0 => esc_backs_out_of_the_prompt_first(window),
        _ => {}
    }
}

fn on_draw_item(item: &DRAWITEMSTRUCT) {
    let _ = get(|win| {
        let Some(place) = win.places.iter().find(|place| place.id == item.CtlID as i32) else { return };
        let rect = item.rcItem;
        let (w_px, h_px) = (rect.right - rect.left, rect.bottom - rect.top);
        let state = item.itemState;
        let fonts = ui::fonts::fonts(win.scale);
        buffered(item.hDC, rect.left, rect.top, w_px, h_px, |dc| {
            let c = Canvas::new(dc, true, win.scale, win.theme, &fonts);
            let (w, h) = (w_px as f32 / win.scale, h_px as f32 / win.scale);
            c.fill_rr((0.0, 0.0, w + 1.0, h + 1.0), 0.0, op(place.back));
            let focus = state.0 & ODS_FOCUS.0 != 0 && state.0 & ODS_NOFOCUSRECT.0 == 0;
            paint_button(&c, place, (FOCUS_RING_ROOM, FOCUS_RING_ROOM, w - 2.0 * FOCUS_RING_ROOM, h - 2.0 * FOCUS_RING_ROOM), state.0 & ODS_SELECTED.0 != 0, focus);
        });
    });
}

fn paint(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(window, &mut paint) };
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetClientRect(window, &mut client) };
    let _ = get(|win| {
        let fonts = ui::fonts::fonts(win.scale);
        buffered(dc, 0, 0, client.right, client.bottom, |back| {
            let c = Canvas::new(back, true, win.scale, win.theme, &fonts);
            compose(&c, &mut vec![], &win.view, &win.rec, win.save_error.as_deref(), win.fit.height, win.scroll);
        });
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let _ = unsafe { EndPaint(window, &paint) };
}

fn enter_presses_the_focused_button() -> LRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let focused = unsafe { GetFocus() };
    let id = get(|win| win.buttons.iter().find(|(_, button)| *button == focused).map(|(id, _)| *id)).flatten();
    match id {
        Some(id) => LRESULT(((DC_HASDEFID as isize) << 16) | id as isize),
        None => LRESULT(0),
    }
}

fn on_deactivate() {
    if matches!(get(|win| win.rec.clone()), Some(Rec::Recording(_))) {
        stop_rec();
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let focused = unsafe { GetFocus() };
    let _ = set(|win| win.focus_while_inactive = win.buttons.iter().any(|(_, button)| *button == focused).then_some(focused));
}

fn on_activate() {
    refresh();
    if let Some(Some(button)) = get(|win| win.focus_while_inactive) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = SetFocus(Some(button)); }
    }
}

fn follow_the_theme(window: HWND) {
    ui::refresh();
    let theme = ui::theme();
    if set(|win| std::mem::replace(&mut win.theme, theme) != theme) == Some(true) {
        dark_title(window, &theme);
        relayout(None);
    }
}

fn follow_the_dpi(dpi: u32, suggested: RECT) {
    let _ = set(|win| {
        win.dpi = dpi;
        win.scale = dpi as f32 / 96.0;
    });
    relayout(Some(suggested));
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::uia::let_go_when_gone(hwnd, msg, wp);
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            scroll_by(-delta / WHEEL_NOTCH * SCROLL_PER_NOTCH);
            LRESULT(0)
        }
        WM_DRAWITEM => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
            on_draw_item(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) });
            LRESULT(1)
        }
        WM_COMMAND if (wp.0 >> 16) & 0xFFFF == BN_CLICKED as usize => {
            on_command(hwnd, (wp.0 & 0xFFFF) as i32);
            LRESULT(0)
        }
        DM_GETDEFID => enter_presses_the_focused_button(),
        WM_ACTIVATE => {
            if wp.0 & 0xFFFF == WA_INACTIVE as usize {
                on_deactivate();
            } else if (wp.0 >> 16) & 0xFFFF == 0 {
                on_activate();
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            close(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            crate::keys::record(hwnd, false);
            drop(WIN.with_borrow_mut(Option::take));
            LRESULT(0)
        }
        WM_GETOBJECT => TREE.with(|tree| uia::answer_tree(hwnd, wp, lp, tree)),
        WM_DPICHANGED => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
            let suggested = unsafe { *(lp.0 as *const RECT) };
            follow_the_dpi((wp.0 & 0xFFFF) as u32, suggested);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(hwnd);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests;
