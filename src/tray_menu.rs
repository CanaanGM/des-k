use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::*,
    System::SystemInformation::GetTickCount,
    UI::{
        Accessibility::{UIA_MenuClosedEventId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId, UIA_MenuOpenedEventId, UIA_TextControlTypeId},
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::install::InstallFail;
use crate::settings::Combo;
use crate::ui::{self, Theme, canvas::{Bx, Canvas}, color::{mix, op}, fonts::F};
use crate::uia::{self, Node, Tree};
use crate::update::{Fail, Version};
use crate::ws::views::TrayScreen;

const CLASS: PCWSTR = w!("des-k-tray-menu");
const TIP_CLASS: PCWSTR = w!("des-k-tip");
const WHO: &str = "des-k tray menu";
const TIP_TIMER: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

const MENU_WIDTH: f32 = 288.0;
const PAD: f32 = 4.0;
const HEADER_HEIGHT: f32 = 40.0;
const CONTENT_X: f32 = PAD + 12.0;
const CONTENT_RIGHT: f32 = MENU_WIDTH - PAD - 12.0;
const ICON_WIDTH: f32 = 16.0;
const LABEL_X: f32 = CONTENT_X + ICON_WIDTH + 12.0;
const ITEM_HEIGHT: f32 = 32.0;
const MAP_W: f32 = 264.0;
const MAP_H: f32 = 88.0;
const MAP_SCREEN_LEAST_SIDE: f32 = 8.0;
const LANDED_BAR_HEIGHT: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Id {
    Hints,
    Settings,
    Log,
    Update,
    Pause,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Check {
    Ready,
    Busy,
    Newer(Version),
    UpToDate(Version),
    Failed(Fail),
    Install(Version),
    Downloading(Version),
    Installing(Version),
    Refused(Version, InstallFail),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Quit {
    Plain,
    GesturesBackAtSignIn,
    NoGesturesUntilYouTurnThemOn,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Menu {
    pub(crate) version: String,
    pub(crate) screens: Vec<TrayScreen>,
    pub(crate) broken: bool,
    pub(crate) hints_key: Option<Combo>,
    pub(crate) paused: bool,
    pub(crate) swipes_off: bool,
    pub(crate) log_file_exists: bool,
    pub(crate) check: Check,
    pub(crate) quit: Quit,
}

struct Item {
    id: Id,
    icon: &'static str,
    label: String,
    line: String,
    keys: Vec<String>,
    new_badge: bool,
    works_now: bool,
}

fn item(id: Id, icon: &'static str, label: &str) -> Item {
    Item { id, icon, label: label.into(), line: String::new(), keys: vec![], new_badge: false, works_now: true }
}

fn failed_line(f: Fail) -> String {
    let words = f.balloon_words();
    let what = words.trim_end_matches(" des-k carries on as before.");
    let starts_with_a_name = what.starts_with("GitHub");
    let what = if starts_with_a_name {
        what.to_string()
    } else {
        let mut c = what.chars();
        c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
    };
    format!("Couldn't check: {what}")
}

fn update_item(check: Check) -> Item {
    let mut update = item(Id::Update, "\u{E895}", "Check for updates");
    match check {
        Check::Ready => {}
        Check::Busy => {
            update.label = "Checking for updates…".into();
            update.works_now = false;
        }
        Check::Newer(v) => {
            update = Item { icon: "\u{E8A7}", label: format!("Update to {v}"), line: "Opens its page on github.com".into(), new_badge: true, ..update };
        }
        Check::UpToDate(v) => update.line = format!("You have the newest ({v})."),
        Check::Failed(f) => update.line = failed_line(f),
        Check::Install(v) => {
            update = Item { icon: "\u{E896}", label: format!("Install {v}"), line: "Downloads and installs it".into(), new_badge: true, ..update };
        }
        Check::Downloading(v) => {
            update.label = format!("Downloading des-k {v}…");
            update.works_now = false;
        }
        Check::Installing(v) => {
            update.label = format!("Installing des-k {v}…");
            update.works_now = false;
        }
        Check::Refused(v, f) => {
            let line = if f == InstallFail::Mismatch { "Did not match its signed checksum" } else { "Not signed by des-k's publisher" };
            update = Item { icon: "\u{E7BA}", label: format!("des-k {v} refused"), line: line.into(), ..update };
        }
    }
    update
}

fn quit_line(quit: Quit) -> &'static str {
    match quit {
        Quit::Plain => "Every hidden window comes back.",
        Quit::GesturesBackAtSignIn => "Every hidden window comes back. Windows' touchpad gestures return at your next sign in.",
        Quit::NoGesturesUntilYouTurnThemOn => "Every hidden window comes back. Your touchpad has no gestures until you turn Windows' on.",
    }
}

impl Menu {
    fn items(&self) -> Vec<Item> {
        let update = update_item(self.check);
        let quit = quit_line(self.quit);
        let keys = self.hints_key.map_or_else(Vec::new, |c| c.to_string().split('+').map(String::from).collect());
        vec![
            Item { keys, ..item(Id::Hints, "\u{E765}", "Shortcut hints") },
            item(Id::Settings, "\u{E713}", "Settings"),
            Item { works_now: self.log_file_exists, ..item(Id::Log, "\u{E8A5}", "Open log") },
            update,
            match (self.paused, self.swipes_off) {
                (false, _) => item(Id::Pause, "\u{E769}", "Pause des-k"),
                (true, false) => item(Id::Pause, "\u{E768}", "Resume des-k"),
                (true, true) => Item { line: "Swipes do nothing until you resume".into(), ..item(Id::Pause, "\u{E768}", "Resume des-k") },
            },
            Item { line: quit.into(), ..item(Id::Quit, "\u{E7E8}", "Quit des-k") },
        ]
    }
}

struct ChipLine {
    chip: Bx,
    words_x: f32,
    screen: String,
    ws_name: String,
}

#[derive(Default)]
struct Lay {
    height: f32,
    chips_for_one_or_two_screens: Vec<ChipLine>,
    map_for_three_or_more: Vec<Bx>,
    warn: Option<Bx>,
    rules: Vec<f32>,
    items: Vec<Bx>,
}

const WARN_TITLE: &str = "des-k cannot hide windows";
const WARN_TEXT: &str = "A Windows update most likely changed what des-k uses. Switching hides nothing until des-k is updated.";

fn screen_map(rects: &[RECT]) -> (Vec<Bx>, f32) {
    let (Some(x0), Some(y0)) = (rects.iter().map(|r| r.left).min(), rects.iter().map(|r| r.top).min()) else { return (vec![], 0.0) };
    let span_w = (rects.iter().map(|r| r.right).max().unwrap_or(0) - x0).max(1) as f32;
    let span_h = (rects.iter().map(|r| r.bottom).max().unwrap_or(0) - y0).max(1) as f32;
    let smallest_side = rects.iter().map(|r| (r.right - r.left).min(r.bottom - r.top)).min().unwrap_or(1).max(1) as f32;
    let scale = (MAP_W / span_w).min(MAP_H / span_h).max((MAP_SCREEN_LEAST_SIDE + 2.0) / smallest_side);
    let centring_x = ((MAP_W - span_w * scale) / 2.0).round();
    let boxes = rects
        .iter()
        .map(|r| {
            let (x, y) = (centring_x + ((r.left - x0) as f32 * scale).round() + 1.0, ((r.top - y0) as f32 * scale).round() + 1.0);
            (x, y, ((r.right - r.left) as f32 * scale).round() - 2.0, ((r.bottom - r.top) as f32 * scale).round() - 2.0)
        })
        .collect();
    (boxes, (span_h * scale).round())
}

fn badge_or_caps_width(c: &Canvas, it: &Item) -> f32 {
    if it.new_badge {
        return c.width("New", F::SmallBold) + 12.0;
    }
    let caps: f32 = it.keys.iter().map(|k| c.measuring().key_cap(0.0, 0.0, 20.0, k, false) + 4.0).sum();
    (caps - 4.0).max(0.0)
}

fn words_width_clear_of_badge_or_caps(c: &Canvas, it: &Item) -> f32 {
    let right = badge_or_caps_width(c, it);
    CONTENT_RIGHT - LABEL_X - if right > 0.0 { right + 12.0 } else { 0.0 }
}

const SEP: &str = " · ";

fn tray_cut(c: &Canvas, screen: &str, name: &str, room: f32) -> (String, String) {
    if name.is_empty() {
        return (c.fit(screen, F::Small, room), String::new());
    }
    let w = |s: &str| c.width(s, F::Small);
    let ten: String = name.chars().take(10).collect();
    let name_cut_no_further = if name.chars().count() > 10 { c.fit_name(name, F::Small, w(&format!("{ten}…"))) } else { name.to_string() };
    let name_room = room - w(screen) - w(SEP);
    if name_room >= w(&name_cut_no_further) {
        return (screen.to_string(), c.fit_name(name, F::Small, name_room));
    }
    let (base, twin_number) = match screen.rsplit_once(" #") {
        Some((base, n)) if !n.is_empty() && n.chars().all(|d| d.is_ascii_digit()) => (base, format!(" #{n}")),
        _ => (screen, String::new()),
    };
    let first_word = base.split(' ').next().unwrap_or(base);
    let mut cut = c.fit_name(base, F::Small, room - w(SEP) - w(&name_cut_no_further) - w(&twin_number));
    if cut.trim_end_matches('…').chars().count() < first_word.chars().count() {
        cut = format!("{first_word}…");
    }
    (cut + &twin_number, name_cut_no_further)
}

fn layout(c: &Canvas, menu: &Menu) -> Lay {
    let mut lay = Lay::default();
    let mut y = PAD + HEADER_HEIGHT;
    if menu.screens.len() >= 3 {
        y = lay_out_map(&mut lay, menu, y);
    } else {
        y = lay_out_chips_wrapping_like_the_designs_flex_line(&mut lay, c, menu, y);
    }
    if menu.broken {
        let h = 8.0 + 20.0 + c.measuring().para(0.0, 0.0, MENU_WIDTH - 16.0 - 24.0 - 28.0, 16.0, &[(WARN_TEXT, F::Small, 0)]) + 8.0;
        lay.warn = Some((PAD + 4.0, y, MENU_WIDTH - 16.0, h));
        y += h + 4.0;
    }
    y = lay_out_items(&mut lay, c, menu, y);
    lay.height = y + PAD;
    lay
}

fn lay_out_map(lay: &mut Lay, menu: &Menu, y: f32) -> f32 {
    let (boxes, h) = screen_map(&menu.screens.iter().map(|s| s.rect).collect::<Vec<_>>());
    lay.map_for_three_or_more = boxes.into_iter().map(|(x, by, w, bh)| (CONTENT_X - 4.0 + x, y + by, w, bh)).collect();
    y + h + 10.0
}

fn lay_out_chips_wrapping_like_the_designs_flex_line(lay: &mut Lay, c: &Canvas, menu: &Menu, y: f32) -> f32 {
    let (mut x, mut line) = (CONTENT_X, y);
    for s in &menu.screens {
        let n = (s.active + 1).to_string();
        let chip_w = (c.width(&n, F::SmallBold) + 10.0).max(20.0);
        let (screen, ws_name) = tray_cut(c, &s.name, &s.ws_name, CONTENT_RIGHT - CONTENT_X - chip_w - 6.0);
        let named = if ws_name.is_empty() { 0.0 } else { c.width(SEP, F::Small) + c.width(&ws_name, F::Small) };
        let span = chip_w + 6.0 + c.width(&screen, F::Small) + named;
        if x > CONTENT_X && x + span > CONTENT_RIGHT {
            (x, line) = (CONTENT_X, line + 18.0 + 4.0);
        }
        lay.chips_for_one_or_two_screens.push(ChipLine { chip: (x, line, chip_w, 18.0), words_x: x + chip_w + 6.0, screen, ws_name });
        x += span + 12.0;
    }
    line + 18.0 + 10.0
}

fn lay_out_items(lay: &mut Lay, c: &Canvas, menu: &Menu, mut y: f32) -> f32 {
    for (i, it) in menu.items().iter().enumerate() {
        let starts_a_group = matches!(i, 0 | 2 | 4);
        if starts_a_group {
            lay.rules.push(y + 4.0);
            y += 9.0;
        }
        let h = if it.line.is_empty() { ITEM_HEIGHT } else { 6.0 + 20.0 + c.measuring().para(0.0, 0.0, words_width_clear_of_badge_or_caps(c, it), 16.0, &[(&it.line, F::Small, 0)]) + 6.0 };
        lay.items.push((PAD, y, MENU_WIDTH - 2.0 * PAD, h));
        y += h;
    }
    y
}

struct Session {
    menu: Menu,
    lay: Lay,
    scale: f32,
    theme: Theme,
    item_under_mouse: Option<usize>,
    item_with_key_focus: Option<usize>,
    screen_the_menu_is_on: Option<usize>,
    map_screen_under_mouse: Option<usize>,
    came_from: HWND,
}

impl Session {
    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        self.lay.items.iter().position(|&(bx, by, bw, bh)| x >= bx && x < bx + bw && y >= by && y < by + bh)
    }

    fn screen_at(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        self.lay.map_for_three_or_more.iter().position(|&(bx, by, bw, bh)| x >= bx && x < bx + bw && y >= by && y < by + bh)
    }

    fn screen_words(&self, i: usize, workspace: bool) -> String {
        let s = &self.menu.screens[i];
        let name = if s.ws_name.is_empty() { String::new() } else { format!(", {}", s.ws_name) };
        let ws = if workspace || !name.is_empty() { format!(", workspace {}{name}", s.active + 1) } else { String::new() };
        format!("{}{ws}{}", s.name, if s.main { ", main display" } else { "" })
    }

    fn tree(&self) -> Node {
        let rect = |(x, y, w, h): Bx| RECT { left: self.px(x), top: self.px(y), right: self.px(x + w), bottom: self.px(y + h) };
        let text = |name: String, b: Bx| Node { role: UIA_TextControlTypeId, name, rect: rect(b), ..Node::default() };
        let mut kids = vec![text(format!("des-k {}", self.menu.version), (PAD, PAD, MENU_WIDTH - 2.0 * PAD, HEADER_HEIGHT))];
        let boxes: Vec<Bx> = if self.lay.map_for_three_or_more.is_empty() { self.lay.chips_for_one_or_two_screens.iter().map(|c| c.chip).collect() } else { self.lay.map_for_three_or_more.clone() };
        kids.extend(boxes.into_iter().enumerate().map(|(i, b)| text(self.screen_words(i, true), b)));
        if let Some(b) = self.lay.warn {
            kids.push(text(format!("{WARN_TITLE}. {WARN_TEXT}"), b));
        }
        for (i, (it, b)) in self.menu.items().into_iter().zip(&self.lay.items).enumerate() {
            let keys = it.keys.join("+");
            let help = [it.line.as_str(), keys.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
            kids.push(Node { role: UIA_MenuItemControlTypeId, name: it.label, rect: rect(*b), help, greyed: !it.works_now, focusable: true, focused: self.item_with_key_focus == Some(i), ..Node::default() });
        }
        Node { role: UIA_MenuControlTypeId, name: "des-k".into(), rect: rect((0.0, 0.0, MENU_WIDTH, self.lay.height)), kids, ..Node::default() }
    }
}

thread_local! {
    static WND: Cell<Option<HWND>> = const { Cell::new(None) };
    static TIP: Cell<Option<HWND>> = const { Cell::new(None) };
    static TIP_TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static TREE: Tree = Tree::default();
    static CLOSED_BY_LOSING_FOCUS_AT: Cell<Option<u32>> = const { Cell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    ui::set(&SESSION, "tray menu", f)
}

pub(crate) fn is_open() -> bool {
    SESSION.with_borrow(Option::is_some)
}

pub(crate) fn just_lost() -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    CLOSED_BY_LOSING_FOCUS_AT.get().is_some_and(|t| unsafe { GetTickCount().wrapping_sub(t) < GetDoubleClickTime() })
}

pub(crate) fn open(menu: Menu, at: POINT, icon: Option<RECT>, keyboard: bool) {
    let Some(popup) = window() else { return warn!("tray menu: window not created") };
    ui::canvas::gdiplus();
    let anchor = match (keyboard, icon) {
        (true, Some(r)) => POINT { x: (r.left + r.right) / 2, y: r.top },
        _ => at,
    };
    let (scale, theme) = (scale_at(anchor), ui::system_theme());
    let fonts = ui::fonts::fonts(scale);
    let lay = measure(|dc| layout(&Canvas::new(dc, false, scale, theme, &fonts), &menu));
    let size = SIZE { cx: (MENU_WIDTH * scale).round() as i32, cy: (lay.height * scale).round() as i32 };
    let r = place_as_windows_places_a_tray_menu(anchor, size, icon);
    let screen_the_menu_is_on = screen_under_the_middle_of(r, &menu);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let came_from = unsafe { GetForegroundWindow() };
    let item_with_key_focus = keyboard.then_some(0);
    SESSION.set(Some(Session { menu, lay, scale, theme, item_under_mouse: None, item_with_key_focus, screen_the_menu_is_on, map_screen_under_mouse: None, came_from }));
    CLOSED_BY_LOSING_FOCUS_AT.set(None);
    show_and_take_focus(popup, r, size, theme);
    TREE.with(|t| uia::raise(popup, t, &[], UIA_MenuOpenedEventId, WHO));
    if keyboard {
        TREE.with(|t| uia::focus_moved(popup, t, WHO));
    }
}

fn scale_at(anchor: POINT) -> f32 {
    let (mut dpi, mut dy) = (96u32, 96u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let mon = unsafe { MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy); }
    dpi as f32 / 96.0
}

fn measure<R>(f: impl FnOnce(HDC) -> R) -> R {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let dc = GetDC(None);
        let measured = f(dc);
        ReleaseDC(None, dc);
        measured
    }
}

fn place_as_windows_places_a_tray_menu(anchor: POINT, size: SIZE, icon: Option<RECT>) -> RECT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let side = if unsafe { GetSystemMetrics(SM_MENUDROPALIGNMENT) } != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
    let in_the_work_area_above_or_below_never_on_the_icon = TPM_WORKAREA | TPM_BOTTOMALIGN | TPM_VERTICAL | side;
    let mut r = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    if unsafe { CalculatePopupWindowPosition(&anchor, &size, in_the_work_area_above_or_below_never_on_the_icon.0, icon.as_ref().map(|r| r as *const RECT), &mut r) }.is_err() {
        r = RECT { left: anchor.x - size.cx, top: anchor.y - size.cy, right: anchor.x, bottom: anchor.y };
    }
    r
}

fn screen_under_the_middle_of(r: RECT, menu: &Menu) -> Option<usize> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe {
        let m = MonitorFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut mi);
        menu.screens.iter().position(|s| s.rect == mi.rcMonitor)
    }
}

fn show_and_take_focus(popup: HWND, r: RECT, size: SIZE, theme: Theme) {
    ui::border(popup, theme.b.popup_edge);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(popup, Some(HWND_TOPMOST), r.left, r.top, size.cx, size.cy, SWP_NOACTIVATE); }
    refresh();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe {
        let _ = ShowWindow(popup, SW_SHOW);
        let _ = SetForegroundWindow(popup);
        if GetForegroundWindow() != popup {
            warn!("tray menu: Windows refused focus, so it closes when you click elsewhere only");
        }
    }
}

pub(crate) fn close(give_back: bool) {
    let Some(s) = SESSION.with_borrow_mut(Option::take) else { return };
    let Some(popup) = WND.get() else { return };
    hide_tip();
    TREE.with(|t| uia::raise(popup, t, &[], UIA_MenuClosedEventId, WHO));
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(popup), TIP_TIMER); }
    if give_back {
        give_focus_back_before_hiding_or_windows_picks_a_window(s.came_from);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = ShowWindow(popup, SW_HIDE); }
}

fn give_focus_back_before_hiding_or_windows_picks_a_window(came_from: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        if IsWindow(Some(came_from)).as_bool() {
            let _ = SetForegroundWindow(came_from);
        }
    }
}

fn refresh() {
    let Some(popup) = WND.get() else { return };
    let Some(tree) = with(|s| s.tree()) else { return };
    TREE.with(|t| {
        if let Ok(mut n) = t.try_lock() {
            *n = tree;
        }
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = InvalidateRect(Some(popup), None, false); }
}

fn close_then_run_if_it_works_now(i: usize) {
    let Some(Some(id)) = with(|s| s.menu.items().get(i).filter(|it| it.works_now).map(|it| it.id)) else { return };
    close(true);
    crate::tray::act(id);
}

fn move_key_focus_to(i: usize) {
    let Some(popup) = WND.get() else { return };
    let moved = with(|s| {
        s.item_under_mouse = None;
        s.item_with_key_focus.replace(i) != Some(i)
    });
    refresh();
    if moved == Some(true) {
        TREE.with(|t| uia::focus_moved(popup, t, WHO));
    }
}

fn on_key(vk: VIRTUAL_KEY) {
    let Some((n, at, first_letters)) = with(|s| {
        let items = s.menu.items();
        let first_letters: Vec<char> = items.iter().map(|it| it.label.chars().next().unwrap_or(' ').to_ascii_uppercase()).collect();
        (items.len(), s.item_with_key_focus.or(s.item_under_mouse), first_letters)
    }) else {
        return;
    };
    match vk {
        VK_DOWN => move_key_focus_to(at.map_or(0, |i| (i + 1) % n)),
        VK_UP => move_key_focus_to(at.map_or(n - 1, |i| (i + n - 1) % n)),
        VK_HOME => move_key_focus_to(0),
        VK_END => move_key_focus_to(n - 1),
        VK_RETURN | VK_SPACE => {
            if let Some(i) = at {
                close_then_run_if_it_works_now(i);
            }
        }
        VK_ESCAPE => close(true),
        v if (b'A' as u16..=b'Z' as u16).contains(&v.0) => only_move_to_the_next_item_starting_with(v, at, &first_letters),
        _ => {}
    }
}

fn only_move_to_the_next_item_starting_with(letter: VIRTUAL_KEY, at: Option<usize>, first_letters: &[char]) {
    let n = first_letters.len();
    let from = at.map_or(0, |i| i + 1);
    if let Some(i) = (0..n).map(|k| (from + k) % n).find(|&i| first_letters[i] as u16 == letter.0) {
        move_key_focus_to(i);
    }
}

fn on_mouse(popup: HWND, x: i32, y: i32) {
    let Some((changed, moved_to_another_map_screen_or_off)) = with(|s| {
        let hot = s.item_at(x, y);
        let changed = hot != s.item_under_mouse || (hot.is_some() && s.item_with_key_focus.is_some());
        if hot.is_some() {
            s.item_with_key_focus = None;
        }
        s.item_under_mouse = hot;
        let screen = s.screen_at(x, y);
        let moved = (screen != s.map_screen_under_mouse).then(|| {
            s.map_screen_under_mouse = screen;
            screen
        });
        (changed, moved)
    }) else {
        return;
    };
    if changed {
        refresh();
    }
    if let Some(screen) = moved_to_another_map_screen_or_off {
        hide_tip();
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe {
            let _ = KillTimer(Some(popup), TIP_TIMER);
            if screen.is_some() {
                SetTimer(Some(popup), TIP_TIMER, GetDoubleClickTime(), None);
            }
        }
    }
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: popup, dwHoverTime: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = TrackMouseEvent(&mut t); }
}

fn on_leave(popup: HWND) {
    if with(|s| {
        s.map_screen_under_mouse = None;
        s.item_under_mouse.take().is_some()
    }) == Some(true)
    {
        refresh();
    }
    hide_tip();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(popup), TIP_TIMER); }
}

fn show_tip(popup: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(popup), TIP_TIMER); }
    let Some(Some((words, scale, theme))) = with(|s| s.map_screen_under_mouse.map(|i| (s.screen_words(i, false), s.scale, s.theme))) else { return };
    let Some(tip) = tip_window() else { return };
    TIP_TEXT.set(words.clone());
    let fonts = ui::fonts::fonts(scale);
    let text_w = measure(|dc| Canvas::new(dc, false, scale, theme, &fonts).width(&words, F::Small));
    let (w, h) = (((text_w + 16.0) * scale).round() as i32, (28.0 * scale).round() as i32);
    place_tip_just_under_the_mouse(tip, w, h, scale, theme);
}

fn place_tip_just_under_the_mouse(tip: HWND, w: i32, h: i32, scale: f32, theme: Theme) {
    let mut p = POINT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = GetCursorPos(&mut p);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
        let work = mi.rcWork;
        let below = p.y + (20.0 * scale) as i32;
        let y = if below + h > work.bottom { p.y - h - (4.0 * scale) as i32 } else { below };
        let x = p.x.min(work.right - w).max(work.left);
        ui::border(tip, theme.b.popup_edge);
        let _ = SetWindowPos(tip, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(tip), None, false);
    }
}

fn hide_tip() {
    if let Some(t) = TIP.get() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = ShowWindow(t, SW_HIDE); }
    }
}

fn menu_grey_or_highlight_in_high_contrast(t: &Theme) -> u32 {
    let b = t.b;
    if t.hc { b.acc } else { mix(b.card, b.tx, if t.dark { 0.07 } else { 0.06 }) }
}

fn ws_fill_and_edge(b: &ui::LookB, active: usize) -> (u32, Option<u32>) {
    let color = b.ws[active.min(8)];
    (color, (b.ws_edge > 0.0).then(|| mix(color, 0, b.ws_edge)))
}

fn draw(c: &Canvas, s: &Session) {
    c.fill_rr((0.0, 0.0, MENU_WIDTH, s.lay.height), 0.0, op(c.t.b.card));
    draw_header(c, &s.menu);
    draw_chips(c, s);
    draw_map(c, s);
    draw_hiding_warning_as_the_finders_note_box(c, s);
    for &y in &s.lay.rules {
        c.rule(PAD, y, MENU_WIDTH - 2.0 * PAD, op(c.t.b.line));
    }
    draw_items(c, s);
}

fn draw_header(c: &Canvas, menu: &Menu) {
    let b = c.t.b;
    c.logo(CONTENT_X, PAD + (HEADER_HEIGHT - 16.0) / 2.0);
    c.text(CONTENT_X + 24.0, PAD, HEADER_HEIGHT, "des-k", F::Bold, b.tx);
    c.text(CONTENT_RIGHT - c.width(&menu.version, F::Small), PAD, HEADER_HEIGHT, &menu.version, F::Small, b.tx2);
}

fn draw_chips(c: &Canvas, s: &Session) {
    let b = c.t.b;
    for (i, line) in s.lay.chips_for_one_or_two_screens.iter().enumerate() {
        let (x, y, w, h) = line.chip;
        let sc = &s.menu.screens[i];
        let (fill, edge) = ws_fill_and_edge(&b, sc.active);
        let n = (sc.active + 1).to_string();
        c.boxed((x, y, w, h), 4.0, fill, edge);
        c.text(x + (w - c.width(&n, F::SmallBold)) / 2.0, y, h, &n, F::SmallBold, b.on_ws[sc.active.min(8)]);
        c.text(line.words_x, y, h, &line.screen, F::Small, b.tx2);
        if !line.ws_name.is_empty() {
            let sep_x = line.words_x + c.width(&line.screen, F::Small);
            c.text(sep_x, y, h, SEP, F::Small, b.tx2);
            c.text(sep_x + c.width(SEP, F::Small), y, h, &line.ws_name, F::Small, b.tx);
        }
    }
}

fn draw_map(c: &Canvas, s: &Session) {
    let b = c.t.b;
    for (i, &(x, y, w, h)) in s.lay.map_for_three_or_more.iter().enumerate() {
        let sc = &s.menu.screens[i];
        let (fill, edge) = ws_fill_and_edge(&b, sc.active);
        c.boxed((x, y, w, h), 2.0, fill, edge);
        let landed = s.screen_the_menu_is_on == Some(i);
        if landed {
            c.fill_rr((x, y + h - LANDED_BAR_HEIGHT, w, LANDED_BAR_HEIGHT), 1.5, op(b.tx));
        }
        let side = w.min(h);
        if side >= 12.0 {
            let f = if side < 18.0 { F::TinyBold } else { F::SmallBold };
            let n = (sc.active + 1).to_string();
            let number_room_above_the_bar = if landed { h - LANDED_BAR_HEIGHT } else { h };
            c.text(x + (w - c.width(&n, f)) / 2.0, y, number_room_above_the_bar, &n, f, b.on_ws[sc.active.min(8)]);
        }
    }
}

fn draw_hiding_warning_as_the_finders_note_box(c: &Canvas, s: &Session) {
    let b = c.t.b;
    let Some((x, y, w, h)) = s.lay.warn else { return };
    c.boxed((x, y, w, h), 6.0, b.bg, Some(b.line));
    c.text(x + 12.0, y + 8.0, 20.0, "\u{E7BA}", F::Icon, b.warn);
    c.text(x + 40.0, y + 8.0, 20.0, WARN_TITLE, F::Bold, b.tx);
    c.para(x + 40.0, y + 28.0, w - 24.0 - 28.0, 16.0, &[(WARN_TEXT, F::Small, b.tx2)]);
}

fn draw_items(c: &Canvas, s: &Session) {
    let (t, b) = (c.t, c.t.b);
    for (i, (it, &(x, y, w, h))) in s.menu.items().iter().zip(&s.lay.items).enumerate() {
        let (hot, ring) = (s.item_under_mouse == Some(i) || s.item_with_key_focus == Some(i), s.item_with_key_focus == Some(i));
        if hot {
            c.fill_rr((x, y, w, h), 4.0, op(menu_grey_or_highlight_in_high_contrast(&t)));
        }
        if ring {
            c.stroke_rr((x + 1.0, y + 1.0, w - 2.0, h - 2.0), 3.0, 2.0, op(b.tx));
        }
        let ink = |color: u32| match () {
            _ if !it.works_now => b.tx3,
            _ if hot && t.hc => b.on_acc,
            _ => color,
        };
        c.text(CONTENT_X, y, h, it.icon, F::Icon, ink(b.tx));
        let words_w = words_width_clear_of_badge_or_caps(c, it);
        let top = if it.line.is_empty() { y + (h - 20.0) / 2.0 } else { y + 6.0 };
        c.text(LABEL_X, top, 20.0, &c.fit(&it.label, F::Body, words_w), F::Body, ink(b.tx));
        if !it.line.is_empty() {
            c.para(LABEL_X, top + 20.0, words_w, 16.0, &[(&it.line, F::Small, ink(b.tx2))]);
        }
        let right_w = badge_or_caps_width(c, it);
        if it.new_badge {
            let bx = (CONTENT_RIGHT - right_w, y + (h - 18.0) / 2.0, right_w, 18.0);
            c.boxed(bx, 4.0, b.acc, t.hc.then_some(b.on_acc));
            c.text(bx.0 + 6.0, bx.1, 18.0, "New", F::SmallBold, b.on_acc);
        }
        let mut kx = CONTENT_RIGHT - right_w;
        for k in &it.keys {
            kx += c.key_cap(kx, y + (h - 20.0) / 2.0, 20.0, k, false) + 4.0;
        }
    }
}

fn paint(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        ui::canvas::buffered(hdc, 0, 0, rc.right, rc.bottom, |mem| {
            let _ = ui::get(&SESSION, "tray menu paint", |s| {
                let fonts = ui::fonts::fonts(s.scale);
                draw(&Canvas::new(mem, true, s.scale, s.theme, &fonts), s);
            });
        });
        let _ = EndPaint(hwnd, &ps);
    }
}

fn closes_like_a_windows_menu(wp: WPARAM) -> bool {
    matches!(VIRTUAL_KEY(wp.0 as u16), VK_MENU | VK_F10)
}

fn run_the_item_the_button_comes_up_on(x: i32, y: i32) {
    if let Some(Some(i)) = with(|s| s.item_at(x, y)) {
        close_then_run_if_it_works_now(i);
    }
}

fn close_as_a_click_outside_or_another_window_takes_focus() {
    if is_open() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        CLOSED_BY_LOSING_FOCUS_AT.set(Some(unsafe { GetTickCount() }));
        close(false);
    }
}

fn follow_the_theme(hwnd: HWND) {
    ui::refresh();
    let t = ui::system_theme();
    if with(|s| s.theme = t).is_some() {
        ui::border(hwnd, t.b.popup_edge);
        refresh();
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::uia::let_go_when_gone(hwnd, msg, wp);
    let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return LRESULT(1),
        WM_KEYDOWN => on_key(VIRTUAL_KEY(wp.0 as u16)),
        WM_SYSKEYDOWN if closes_like_a_windows_menu(wp) => close(true),
        WM_MOUSEMOVE => on_mouse(hwnd, x, y),
        WM_MOUSELEAVE => on_leave(hwnd),
        WM_LBUTTONUP | WM_RBUTTONUP => run_the_item_the_button_comes_up_on(x, y),
        WM_TIMER if wp.0 == TIP_TIMER => show_tip(hwnd),
        WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => close_as_a_click_outside_or_another_window_takes_focus(),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(hwnd);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_GETOBJECT => return TREE.with(|t| uia::answer_tree(hwnd, wp, lp, t)),
        WM_DPICHANGED => {}
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

fn paint_tip(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let scale = ui::get(&SESSION, "tray tip paint", |s| (s.scale, s.theme));
        if let Some((scale, t)) = scale {
            ui::canvas::buffered(hdc, 0, 0, rc.right, rc.bottom, |mem| {
                let fonts = ui::fonts::fonts(scale);
                let c = Canvas::new(mem, true, scale, t, &fonts);
                c.fill_rr((0.0, 0.0, rc.right as f32 / scale, rc.bottom as f32 / scale), 0.0, op(t.b.card));
                TIP_TEXT.with_borrow(|words| c.text(8.0, 0.0, rc.bottom as f32 / scale, words, F::Small, t.b.tx));
            });
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint_tip(hwnd),
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT as isize),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

fn window() -> Option<HWND> {
    if let Some(h) = WND.get() {
        return Some(h);
    }
    let h = ui::popup(CLASS, Some(wndproc), WS_EX_TOPMOST, false)?;
    let what_narrator_calls_the_window = HSTRING::from("des-k");
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowTextW(h, &what_narrator_calls_the_window); }
    WND.set(Some(h));
    Some(h)
}

fn tip_window() -> Option<HWND> {
    if let Some(h) = TIP.get() {
        return Some(h);
    }
    let never_focused_and_the_mouse_goes_through = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
    let h = ui::popup(TIP_CLASS, Some(tip_proc), never_focused_and_the_mouse_goes_through, false)?;
    TIP.set(Some(h));
    Some(h)
}

#[cfg(test)]
mod tests;
