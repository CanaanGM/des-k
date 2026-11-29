use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{COLORREF, ERROR_ACCESS_DENIED, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::{
        Dwm::{DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE, DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties},
        Gdi::*,
        GdiPlus as gp,
    },
    System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount},
    UI::{
        Accessibility::{UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_PaneControlTypeId, UIA_TextControlTypeId},
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{BOOL, PCWSTR, w};

use crate::finder;
use crate::settings::{self, Animation, Labels, Pick, Settings};
use crate::ui::{self, Theme, canvas::{Bx, Canvas}, color::{alpha, mix, op}, fonts::F};
use crate::uia::{self, Node, Tree};
use crate::wallpaper::{self, Face};
use crate::ws::{self, moves::Miss};

mod anim;
mod drag;
mod draw;
mod layout;

use anim::{Leaving, animation_tick, fade_in_step, leave};
use drag::{Drag, Stage, aim_rects, cancel_drag, capture_lost, close_button_wndproc, drag_move, hover_changed, on_middle_click, on_press, on_release, track_hover};
use draw::{Marks, paint, paint_close_button};
use layout::{Screen, bar_words, grow, nearest, tab_step, top_left, window_words};

const CLASS: PCWSTR = w!("des-k-overview");
const CLOSE_CLASS: PCWSTR = w!("des-k-overview-close");
const GHOST_CLASS: PCWSTR = w!("des-k-overview-ghost");
const WHO: &str = "des-k overview";
const CLOSING_TIMER: usize = 1;
const CLOSING_POLL_MS: u32 = 200;
const SHOWN_AGAIN_IF_STILL_OPEN_AFTER: Duration = Duration::from_secs(2);
const NOTE_TIMER: usize = 2;
const NOTE_MS: u32 = 2000;
const REFRESH_TIMER: usize = 3;
const REFRESH_MS: u32 = 250;
const ANIM_TIMER: usize = 4;
const FRAME_MS: u32 = 10;
const WALL_TIMER: usize = 5;
const WALL_POLL_MS: u32 = 50;
const SPEED_LIMIT_MS: u32 = 100;
const KEY_W: VIRTUAL_KEY = VIRTUAL_KEY(b'W' as u16);
const WM_MOUSELEAVE: u32 = 0x02A3;

const TILE_TOP: f32 = 24.0;
const TILE_GAP: f32 = 16.0;
const TILE_HEIGHT_OF_SCREEN: f32 = 0.12;
const MARGIN: f32 = 48.0;
const TILE_TO_CHIP: f32 = 8.0;
const CHIP_H: f32 = 18.0;
const CHIP_TO_NAME: f32 = 6.0;
const CHIPS_TO_BAND_RULE: f32 = 16.0;
const BAND_TO_SPREAD: f32 = 24.0;
const BAR_ROOM: f32 = 64.0;
const SLOT_GAP: f32 = 32.0;
const RING_WIDTH: f32 = 2.0;
const RING_GAP: f32 = 3.0;
const TILE_RING_GAP: f32 = 2.0;
const HIGH_CONTRAST_AIM_RING: f32 = 3.0;
const MARK_DOT: f32 = 6.0;
const CHIP_TO_MARK: f32 = 4.0;
const LABEL_BAND: f32 = 22.0;
const LABEL_PAD: f32 = 4.0;
const ICON: f32 = 16.0;
const ICON_GAP: f32 = 6.0;
const MINI_ICON: f32 = 12.0;
const CARD_ICON: f32 = 32.0;
const CARD_PAD: f32 = 8.0;
const CLOSE_BUTTON: f32 = 28.0;
const CLOSE_BUTTON_RADIUS: f32 = 6.0;
const CLOSE_INSET_FROM_CORNER: f32 = 6.0;
const WINDOWS_CLOSE_RED: u32 = 0xC42B1C;
const GHOST_W: f32 = 240.0;
const GHOST_LEAST_OVER_BAND: f32 = 32.0;
const SPREAD_AIM_RING_OUT: f32 = 16.0;
const BAR_H: f32 = 40.0;
const BAR_ABOVE_BOTTOM: f32 = 12.0;
const BAR_PAD: f32 = 16.0;
const BAR_GAP: f32 = 20.0;
const SHADOW_DOWN: f32 = 8.0;
const SHADOW_BLUR: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Note {
    CantMove,
    CantCloseAdmin,
    CantClose,
    DidntClose,
}

struct NoteWords {
    icon: &'static str,
    line: &'static str,
    under: &'static str,
    warns: bool,
}

fn note_words(icon: &'static str, line: &'static str, under: &'static str, warns: bool) -> NoteWords {
    NoteWords { icon, line, under, warns }
}

impl Note {
    fn words(self) -> NoteWords {
        match self {
            Note::CantMove => note_words("\u{E7BA}", "Can't move this window", "It stays where it was.", true),
            Note::CantCloseAdmin => note_words("\u{E7BA}", "Can't close an admin window", "It stays open.", true),
            Note::CantClose => note_words("\u{E7BA}", "Can't close this window", "It stays open.", true),
            Note::DidntClose => note_words("\u{E946}", "A window didn't close", "It may be asking you something. Enter goes to it.", false),
        }
    }
}

fn close_note(error: &windows::core::Error) -> Note {
    if error.code() == ERROR_ACCESS_DENIED.to_hresult() { Note::CantCloseAdmin } else { Note::CantClose }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Bar {
    Keys,
    Drag,
    Note(Note),
}

type PopupAndWindow = (HWND, HWND);
type PopupAndTile = (HWND, usize);
type WhereItLives = (HWND, String, usize, bool);

#[derive(Clone, Copy)]
struct Selected {
    screen: usize,
    window: Option<HWND>,
}

struct Closing {
    window: HWND,
    app: String,
    asked_at: Instant,
    asked_on: HWND,
}

struct Session {
    screens: Vec<Screen>,
    came_from: HWND,
    hovered: Option<PopupAndWindow>,
    hovered_tile: Option<PopupAndTile>,
    selected: Selected,
    closing: Vec<Closing>,
    drag: Option<Drag>,
    laid_out_from: Vec<WhereItLives>,
    fade_in_started: Option<Instant>,
    popups_alpha: u8,
    key_pressed_at_tick: u32,
    speed_logged: bool,
    slides_gen_tiles_took: u64,
}

fn where_each_lives(places: &[ws::views::Place]) -> Vec<WhereItLives> {
    places.iter().map(|place| (place.hwnd, place.device.clone(), place.workspace, place.on_screen)).collect()
}

#[derive(Debug, PartialEq)]
enum Refresh {
    Nothing,
    Rebuild,
    DropGone(Vec<HWND>),
}

fn refresh_plan(live: bool, laid_out_from: &[WhereItLives], now: &[WhereItLives]) -> Refresh {
    if live {
        return if laid_out_from == now { Refresh::Nothing } else { Refresh::Rebuild };
    }
    let gone: Vec<HWND> = laid_out_from.iter().map(|lives| lives.0).filter(|window| !now.iter().any(|lives| lives.0 == *window)).collect();
    if gone.is_empty() { Refresh::Nothing } else { Refresh::DropGone(gone) }
}

impl Session {
    fn selection(&self) -> Option<PopupAndWindow> {
        let screen = self.screens.get(self.selected.screen)?;
        Some((screen.popup, self.selected.window?))
    }

    fn move_selection_off_gone_windows(&mut self) {
        let Some(screen) = self.screens.get(self.selected.screen) else { return };
        if !self.selected.window.is_some_and(|window| screen.slots.iter().any(|slot| slot.hwnd == window)) {
            self.selected.window = screen.top_left_window();
        }
    }

    fn moving(&self) -> Option<&Drag> {
        self.drag.as_ref().filter(|drag| matches!(drag.stage, Stage::Moving(_)))
    }

    fn bar(&self, i: usize) -> Option<Bar> {
        let screen = self.screens.get(i)?;
        if let Some(note) = screen.note {
            return Some(Bar::Note(note));
        }
        (i == self.selected.screen).then(|| if self.moving().is_some() { Bar::Drag } else { Bar::Keys })
    }

    fn marks(&self, i: usize) -> Marks {
        let Some(screen) = self.screens.get(i) else { return Marks::default() };
        let on_this_popup = |at: Option<PopupAndWindow>| at.filter(|(popup, _)| *popup == screen.popup).map(|(_, window)| window);
        let moving = self.moving();
        let chosen_ring_hides_while_moving = moving.is_some();
        Marks {
            hovered: on_this_popup(self.hovered),
            selected: if chosen_ring_hides_while_moving { None } else { on_this_popup(self.selection()) },
            dragged: moving.filter(|drag| drag.home.device == screen.device).map(|drag| drag.window),
            aim: moving.and_then(|drag| drag.would_drop_on).filter(|(k, _)| *k == i).map(|(_, aim)| aim),
            hovered_tile: self.hovered_tile.filter(|(popup, _)| *popup == screen.popup).map(|(_, tile)| tile),
            bar: self.bar(i),
        }
    }

    fn rects_a_drag_repaints(&self) -> Vec<(HWND, RECT)> {
        let mut out = Vec::new();
        if let Some(screen) = self.screens.get(self.selected.screen) {
            out.push((screen.popup, screen.bar_strip()));
            if let Some(rect) = self.selected.window.and_then(|window| screen.ring_and_label_rect(window)) {
                out.push((screen.popup, rect));
            }
        }
        if let Some(drag) = &self.drag {
            for screen in self.screens.iter().filter(|screen| screen.device == drag.home.device) {
                if let Some(rect) = screen.ring_and_label_rect(drag.window).or_else(|| screen.all_previews().find(|slot| slot.hwnd == drag.window).map(|slot| grow(slot.rect, 1))) {
                    out.push((screen.popup, rect));
                }
            }
            if let Some((k, aim)) = drag.would_drop_on {
                out.extend(aim_rects(&self.screens[k], aim).into_iter().map(|rect| (self.screens[k].popup, rect)));
            }
        }
        out
    }
}

thread_local! {
    static CLASSES_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static LEAVING: RefCell<Option<Leaving>> = const { RefCell::new(None) };
    static CLOSE_BUTTON_HOT: Cell<bool> = const { Cell::new(false) };
    static NARRATOR_LAST_HEARD: RefCell<Option<(usize, isize, String)>> = const { RefCell::new(None) };
}

fn register_classes(instance: windows::Win32::Foundation::HMODULE) -> Option<()> {
    if CLASSES_REGISTERED.get() {
        return Some(());
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: CLASS, hCursor: cursor, ..Default::default() }) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(close_button_wndproc), hInstance: instance.into(), lpszClassName: CLOSE_CLASS, hCursor: cursor, ..Default::default() }) };
    CLASSES_REGISTERED.set(true);
    Some(())
}

fn screen_popup(rect: RECT, fades: bool) -> Option<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let instance = unsafe { GetModuleHandleW(None) }.ok()?;
    register_classes(instance)?;
    let ex_style = if fades { WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED } else { WS_EX_TOPMOST | WS_EX_TOOLWINDOW };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let popup = unsafe { CreateWindowExW(ex_style, CLASS, w!("des-k overview"), WS_POPUP, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, None, None, Some(instance.into()), None) }.ok()?;
    if fades {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { SetLayeredWindowAttributes(popup, COLORREF(0), 0, LWA_ALPHA) };
    }
    Some(popup)
}

fn close_button_over_previews(owner: HWND, scale: f32) -> Option<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let instance = unsafe { GetModuleHandleW(None) }.ok()?;
    let side = (CLOSE_BUTTON * scale).round() as i32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let button = unsafe { CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, CLOSE_CLASS, w!("des-k overview close"), WS_POPUP, 0, 0, side, side, Some(owner), None, Some(instance.into()), None) }.ok()?;
    paint_close_button(button, false);
    Some(button)
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetCursorPos(&mut point); }
    point
}

pub fn is_open() -> bool {
    SESSION.with_borrow(Option::is_some)
}

pub fn toggle() {
    if SESSION.with_borrow(Option::is_some) {
        close(true);
    } else {
        open();
    }
}

fn root_of_foreground() -> HWND {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let foreground = unsafe { GetForegroundWindow() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let root = unsafe { GetAncestor(foreground, GA_ROOTOWNER) };
    if root.is_invalid() { foreground } else { root }
}

fn monitor_scale(rect: &RECT) -> f32 {
    let (mut dpi, mut dpi_y) = (96u32, 96u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetDpiForMonitor(MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y); }
    dpi as f32 / 96.0
}

fn open_screen(device: String, monitor_rect: RECT, fades: bool, places: &[ws::views::Place]) -> Option<Screen> {
    let Some(popup) = screen_popup(monitor_rect, fades) else {
        warn!("overview: popup for {device} not created");
        return None;
    };
    let scale = monitor_scale(&monitor_rect);
    let hover_close_button = close_button_over_previews(popup, scale).unwrap_or_else(|| {
        warn!("overview: close button for {device} not created");
        HWND::default()
    });
    let mut screen = Screen { device, popup, monitor_rect, scale, shown: 0, tiles: Vec::new(), slots: Vec::new(), spread_cell_w: 0, labels_laid_out_for: Labels::Hover, tile_face: Face::Card, hover_close_button, note: None, first_full_paint_done: false, tree: Tree::default(), marked_by_workspace: Vec::new() };
    screen.lay_out(places);
    Some(screen)
}

fn start_selection(screen_index: usize, screen: &Screen, came_from: HWND) -> Selected {
    let came_from_is_here = screen.slots.iter().any(|slot| slot.hwnd == came_from);
    Selected { screen: screen_index, window: came_from_is_here.then_some(came_from).or_else(|| screen.top_left_window()) }
}

type WallpaperAsk = (RECT, (i32, i32), Vec<String>);

fn wallpaper_asks(screens: &[Screen]) -> Vec<WallpaperAsk> {
    screens.iter().map(|screen| (screen.monitor_rect, screen.tile_size(), screen.picture_files())).collect()
}

fn first_frame() -> bool {
    SESSION.with_borrow_mut(|session| {
        session.as_mut().is_some_and(|session| {
            fade_in_step(session);
            session.fade_in_started.is_some()
        })
    })
}

fn show_popups_and_start_timers(popups: &[HWND], focus: HWND, animating: bool) {
    for &popup in popups {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { SetWindowPos(popup, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(focus), REFRESH_TIMER, REFRESH_MS, None) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(focus), WALL_TIMER, WALL_POLL_MS, None) };
    if animating {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SetTimer(Some(focus), ANIM_TIMER, FRAME_MS, None) };
    }
}

fn took_focus(focus: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(focus) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetForegroundWindow() == focus }
}

fn open() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let key_pressed_at_tick = unsafe { GetMessageTime() } as u32;
    drop(LEAVING.take());
    let came_from = root_of_foreground();
    let (_, mouse) = ws::switch::under_mouse();
    let places = ws::views::windows();
    let mut left_to_right = ws::views::screens();
    left_to_right.sort_by_key(|(_, rect)| (rect.left, rect.top));
    let style = settings::get().overview_animation;
    ui::canvas::gdiplus();
    let mut screens: Vec<Screen> = left_to_right.into_iter().filter_map(|(device, rect)| open_screen(device, rect, style != Animation::Off, &places)).collect();
    take_marks(&mut screens, &ws::focus::wanted());
    let start = screens.iter().position(|screen| screen.device == mouse).unwrap_or(0);
    let Some(screen) = screens.get(start) else {
        return warn!("overview: no screen to open on");
    };
    let focus = screen.popup;
    let selected = start_selection(start, screen, came_from);
    let windows: usize = screens.iter().map(|screen| screen.slots.len()).sum();
    let popups: Vec<HWND> = screens.iter().map(|screen| screen.popup).collect();
    wallpaper::check(wallpaper_asks(&screens), settings::get().wallpaper_fit);
    let fade_in_started = (style == Animation::Fade).then(Instant::now);
    let popups_alpha = if fade_in_started.is_some() { 0 } else { 255 };
    NARRATOR_LAST_HEARD.set(None);
    let laid_out_from = where_each_lives(&places);
    SESSION.set(Some(Session { screens, came_from, hovered: None, hovered_tile: None, selected, closing: Vec::new(), drag: None, laid_out_from, fade_in_started, popups_alpha, key_pressed_at_tick, speed_logged: false, slides_gen_tiles_took: 0 }));
    let animating = first_frame();
    show_popups_and_start_timers(&popups, focus, animating);
    if !took_focus(focus) {
        close(false);
        return warn!("overview: Windows refused focus");
    }
    info!("overview: opened on {} screen(s), {windows} window(s) shown", popups.len());
}

fn speed_line(screens: usize, ms: u32) -> String {
    let over = if ms > SPEED_LIMIT_MS { " (over the 100 ms limit)" } else { "" };
    format!("overview: shown on {screens} screens in {ms} ms{over}")
}

fn first_full_paint_done(popup: HWND) {
    let line = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let screen = session.screens.iter_mut().find(|screen| screen.popup == popup)?;
        screen.first_full_paint_done = true;
        if session.speed_logged || !session.screens.iter().all(|screen| screen.first_full_paint_done) {
            return None;
        }
        session.speed_logged = true;
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        Some(speed_line(session.screens.len(), unsafe { GetTickCount() }.wrapping_sub(session.key_pressed_at_tick)))
    });
    if let Some(line) = line {
        info!("{line}");
    }
}

fn give_focus_back(came_from: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let came_from_is_open = unsafe { IsWindow(Some(came_from)) }.as_bool();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let to = if came_from_is_open { came_from } else { unsafe { GetShellWindow() } };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(to) };
}

pub fn close(give_back: bool) {
    let Some(session) = SESSION.with_borrow_mut(Option::take) else { return };
    if give_back {
        give_focus_back(session.came_from);
    }
    leave(session);
}

fn wallpaper_tick(popup: HWND) {
    let reads_done_before_asking_what_changed = !wallpaper::read_running();
    if wallpaper::tiles_changed() {
        let bands = SESSION.with_borrow_mut(|session| {
            let session = session.as_mut()?;
            Some(session.screens.iter_mut().map(|screen| {
                screen.take_cached_faces();
                (screen.popup, RECT { left: 0, top: 0, right: screen.size().0, bottom: screen.band_h() })
            }).collect::<Vec<_>>())
        });
        invalidate_rects(bands.unwrap_or_default());
    }
    if reads_done_before_asking_what_changed {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = KillTimer(Some(popup), WALL_TIMER); }
    }
}

fn is_overview_popup(window: HWND) -> bool {
    SESSION.with_borrow(|session| session.as_ref().is_some_and(|session| session.screens.iter().any(|screen| screen.popup == window)))
}

pub fn took_key(message: &MSG) -> bool {
    if !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) || !is_overview_popup(message.hwnd) {
        return false;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let held = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
    let selection = || SESSION.with_borrow(|session| session.as_ref().and_then(Session::selection));
    let key = VIRTUAL_KEY(message.wParam.0 as u16);
    match key {
        VK_ESCAPE if !cancel_drag() => close(true),
        VK_ESCAPE => {}
        VK_LEFT => move_selection_by_arrow((-1, 0)),
        VK_RIGHT => move_selection_by_arrow((1, 0)),
        VK_UP => move_selection_by_arrow((0, -1)),
        VK_DOWN => move_selection_by_arrow((0, 1)),
        VK_TAB => tab_on_this_screen(if held(VK_SHIFT) { -1 } else { 1 }),
        VK_RETURN => {
            if let Some((_, window)) = selection() {
                go_to_window(window);
            }
        }
        KEY_W if held(VK_CONTROL) => {
            if let Some((popup, window)) = selection() {
                ask_window_to_close(popup, window);
            }
        }
        _ => match key.0 {
            0x31..=0x39 => show_workspace_by_digit((key.0 - 0x31) as usize),
            numpad if (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&numpad) => show_workspace_by_digit((numpad - VK_NUMPAD1.0) as usize),
            _ => return false,
        },
    }
    true
}

fn take_marks(screens: &mut [Screen], wanted: &[(String, usize, HWND)]) {
    for screen in screens {
        screen.marked_by_workspace = wanted.iter().filter(|mark| mark.0 == screen.device).map(|mark| (mark.1, mark.2)).collect();
    }
}

pub fn marks_changed() {
    if !is_open() {
        return;
    }
    let wanted = ws::focus::wanted();
    let popups = SESSION.with_borrow_mut(|session| {
        let Some(session) = session.as_mut() else { return Vec::new() };
        take_marks(&mut session.screens, &wanted);
        session.screens.iter().map(|screen| screen.popup).collect::<Vec<_>>()
    });
    invalidate(popups);
}

fn invalidate(popups: impl IntoIterator<Item = HWND>) {
    for popup in popups {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(popup), None, false); }
    }
}

fn invalidate_rects(rects: impl IntoIterator<Item = (HWND, RECT)>) {
    for (popup, rect) in rects {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { let _ = InvalidateRect(Some(popup), Some(&rect), false); }
    }
}

fn selection_moved(old: Option<HWND>) {
    let rects = SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        let screen = session.screens.get(session.selected.screen)?;
        Some([old, session.selected.window].into_iter().flatten().filter_map(|window| screen.ring_and_label_rect(window)).map(|rect| (screen.popup, rect)).collect::<Vec<_>>())
    });
    invalidate_rects(rects.unwrap_or_default());
}

fn move_selection_by_arrow(direction: (i32, i32)) {
    let old = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let screen = session.screens.get(session.selected.screen)?;
        let rects = screen.slot_rects();
        let to = match session.selected.window.and_then(|window| screen.slots.iter().position(|slot| slot.hwnd == window)) {
            Some(from) => nearest(&rects, from, direction)?,
            None => top_left(&rects)?,
        };
        Some(session.selected.window.replace(screen.slots[to].hwnd))
    });
    if let Some(old) = old {
        selection_moved(old);
    }
}

fn tab_on_this_screen(by: isize) {
    let old = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let screen = session.screens.get(session.selected.screen)?;
        let from = session.selected.window.and_then(|window| screen.slots.iter().position(|slot| slot.hwnd == window));
        let to = screen.slots[tab_step(&screen.slot_rects(), from, by)?].hwnd;
        Some(session.selected.window.replace(to))
    });
    if let Some(old) = old {
        selection_moved(old);
    }
}

fn show_workspace_by_digit(i: usize) {
    let target = SESSION.with_borrow(|session| {
        let session = session.as_ref()?;
        let screen = session.screens.get(session.selected.screen)?;
        Some((screen.device.clone(), screen.shown))
    });
    if let Some((device, shown)) = target
        && i < ws::views::count(&device)
    {
        close_then_show(&device, shown, i);
    }
}

fn close_then_show(device: &str, shown: usize, i: usize) {
    close(true);
    if i != shown {
        ws::switch::show_workspace(device, i);
    }
}

fn go_to_window(window: HWND) {
    match ws::moves::go_to(window) {
        Ok(()) => {
            finder::came_to_front(window);
            close(false);
        }
        Err(Miss::Gone | Miss::CantMove | Miss::Unplugged) => {
            info!("overview: a window is gone");
            rebuild();
        }
    }
}

fn rebuild() {
    let mut places = ws::views::windows();
    let wanted = ws::focus::wanted();
    let (popups, old) = SESSION.with_borrow_mut(|session| {
        let Some(session) = session.as_mut() else { return (Vec::new(), None) };
        session.laid_out_from = where_each_lives(&places);
        places.retain(|place| !session.closing.iter().any(|closing| closing.window == place.hwnd));
        for screen in &mut session.screens {
            screen.lay_out(&places);
        }
        take_marks(&mut session.screens, &wanted);
        session.move_selection_off_gone_windows();
        session.hovered_tile = None;
        (session.screens.iter().map(|screen| screen.popup).collect(), session.hovered.take())
    });
    hover_changed(old);
    invalidate(popups);
}

fn tile_picture_file(settings: &Settings, id: &str, i: usize) -> Option<String> {
    match settings.wallpaper_for(id, i)? {
        Pick::Picture(picture) => Some(picture.clone()),
        _ => crate::backdrop::current(id, i),
    }
}

fn take_pictures_if_slides_moved() {
    let moved = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let now = crate::backdrop::current_gen();
        if session.slides_gen_tiles_took == now {
            return None;
        }
        session.slides_gen_tiles_took = now;
        let settings = settings::get();
        let mut any = false;
        for screen in &mut session.screens {
            let id = ws::views::id(&screen.device);
            for (i, tile) in screen.tiles.iter_mut().enumerate() {
                let file = tile_picture_file(&settings, &id, i);
                any |= tile.picture_file != file;
                tile.picture_file = file;
            }
        }
        let popup = session.screens.first()?.popup;
        any.then(|| (popup, wallpaper_asks(&session.screens)))
    });
    if let Some((popup, asks)) = moved {
        wallpaper::check(asks, settings::get().wallpaper_fit);
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SetTimer(Some(popup), WALL_TIMER, WALL_POLL_MS, None) };
    }
}

fn closed_or_dragging() -> bool {
    SESSION.with_borrow(|session| session.as_ref().is_none_or(|session| session.drag.is_some()))
}

fn take_renamed_workspaces() {
    let renamed = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let mut popups = Vec::new();
        for screen in &mut session.screens {
            let names = ws::views::names(&screen.device);
            if screen.tiles.iter().zip(&names).any(|(tile, name)| tile.name != *name) {
                screen.tiles.iter_mut().zip(names).for_each(|(tile, name)| tile.name = name);
                popups.push(screen.popup);
            }
        }
        Some(popups)
    });
    invalidate(renamed.unwrap_or_default());
}

fn refresh() {
    if closed_or_dragging() {
        return;
    }
    take_pictures_if_slides_moved();
    take_renamed_workspaces();
    let now = where_each_lives(&ws::views::windows());
    let plan = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let plan = refresh_plan(settings::get().overview_live, &session.laid_out_from, &now);
        if let Refresh::DropGone(gone) = &plan {
            session.laid_out_from.retain(|lives| !gone.contains(&lives.0));
        }
        Some(plan)
    });
    match plan {
        Some(Refresh::Rebuild) => rebuild(),
        Some(Refresh::DropGone(gone)) => drop_gone(&gone),
        Some(Refresh::Nothing) | None => {}
    }
}

fn ask_window_to_close(popup: HWND, window: HWND) {
    let app = ws::views::who(window);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        info!("overview: {app} is gone");
        return drop_gone(&[window]);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    match unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
        Ok(()) => {
            info!("overview: asked {app} to close");
            SESSION.with_borrow_mut(|session| {
                if let Some(session) = session {
                    session.closing.push(Closing { window, app, asked_at: Instant::now(), asked_on: popup });
                }
            });
            drop_gone(&[window]);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { SetTimer(Some(popup), CLOSING_TIMER, CLOSING_POLL_MS, None) };
        }
        Err(error) => {
            warn!("overview: can't close {app}: {error}");
            show_note(popup, close_note(&error));
        }
    }
}

fn closed_or_hidden(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { !IsWindow(Some(window)).as_bool() || !IsWindowVisible(window).as_bool() }
}

fn sort_closing() -> Option<(Vec<Closing>, Vec<Closing>, bool)> {
    SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let (gone, left): (Vec<_>, Vec<_>) = session.closing.drain(..).partition(|closing| closed_or_hidden(closing.window));
        let (back, left): (Vec<_>, Vec<_>) = left.into_iter().partition(|closing| closing.asked_at.elapsed() >= SHOWN_AGAIN_IF_STILL_OPEN_AFTER);
        session.closing = left;
        Some((gone, back, session.closing.is_empty()))
    })
}

fn show_again_chosen(window: HWND, asked_on: HWND) {
    rebuild();
    let picked = SESSION.with_borrow_mut(|session| {
        let session = session.as_mut()?;
        let i = session.screens.iter().position(|screen| screen.popup == asked_on && screen.slots.iter().any(|slot| slot.hwnd == window))?;
        session.selected = Selected { screen: i, window: Some(window) };
        Some(())
    });
    if picked.is_some() {
        show_note(asked_on, Note::DidntClose);
    }
}

fn closing_tick(popup: HWND) {
    let Some((gone, back, none_left)) = sort_closing() else { return };
    for closing in &gone {
        info!("overview: closed {}", closing.app);
    }
    for closing in &back {
        info!("overview: {} is still open, showing it again", closing.app);
    }
    if let Some(last) = back.last() {
        show_again_chosen(last.window, last.asked_on);
    }
    if none_left {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = KillTimer(Some(popup), CLOSING_TIMER); }
    }
}

fn drop_gone(gone: &[HWND]) {
    let (popups, old) = SESSION.with_borrow_mut(|session| {
        let Some(session) = session.as_mut() else { return (Vec::new(), None) };
        let mut popups = Vec::new();
        for screen in &mut session.screens {
            let count = |screen: &Screen| screen.slots.len() + screen.tiles.iter().map(|tile| tile.minis_back_to_front.len()).sum::<usize>();
            let before = count(screen);
            screen.slots.retain(|slot| !gone.contains(&slot.hwnd));
            for tile in &mut screen.tiles {
                tile.minis_back_to_front.retain(|mini| !gone.contains(&mini.hwnd));
            }
            if count(screen) != before {
                popups.push(screen.popup);
            }
        }
        session.move_selection_off_gone_windows();
        let old = session.hovered.filter(|(_, window)| gone.contains(window));
        if old.is_some() {
            session.hovered = None;
        }
        (popups, old)
    });
    if old.is_some() {
        hover_changed(old);
    }
    invalidate(popups);
}

fn put_note(popup: HWND, note: Option<Note>) -> Option<RECT> {
    SESSION.with_borrow_mut(|session| {
        let screen = session.iter_mut().flat_map(|session| session.screens.iter_mut()).find(|screen| screen.popup == popup)?;
        screen.note = note;
        Some(screen.bar_strip())
    })
}

fn show_note(popup: HWND, note: Note) {
    let strip = put_note(popup, Some(note));
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(popup), NOTE_TIMER, NOTE_MS, None) };
    invalidate_rects(strip.map(|rect| (popup, rect)));
}

fn clear_note(popup: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = KillTimer(Some(popup), NOTE_TIMER); }
    let strip = put_note(popup, None);
    invalidate_rects(strip.map(|rect| (popup, rect)));
}

fn tell_narrator(popup: HWND) {
    if !uia::listening() {
        return;
    }
    let told = SESSION.with(|cell| {
        let session = cell.try_borrow().ok()?;
        let session = session.as_ref()?;
        let i = session.screens.iter().position(|screen| screen.popup == popup)?;
        let screen = &session.screens[i];
        let chosen = session.selection().filter(|(on, _)| *on == popup).map(|(_, window)| window);
        if let Ok(mut tree) = screen.tree.try_lock() {
            *tree = screen.narrator_tree(chosen, session.bar(i));
        }
        let say = what_narrator_hears_now(session)?;
        Some((session.screens[session.selected.screen].popup, say))
    });
    if let Some((on, (words, queue))) = told {
        uia::notify(on, &words, WHO, queue);
    }
}

fn what_narrator_hears_now(session: &Session) -> Option<(String, bool)> {
    let i = session.selected.screen;
    let screen = session.screens.get(i)?;
    let bar = session.bar(i);
    let words = bar.map(|bar| bar_words(screen, bar)).unwrap_or_default();
    let now = (i, session.selected.window.map_or(0, |window| window.0 as isize), words.clone());
    let before = NARRATOR_LAST_HEARD.replace(Some(now.clone()));
    if before.as_ref() == Some(&now) {
        return None;
    }
    let chosen = session.selected.window.and_then(|window| screen.slots.iter().find(|slot| slot.hwnd == window)).map_or_else(|| "No windows".to_string(), |slot| window_words(slot, &finder::names::program(slot.hwnd), true));
    Some(match before {
        None => (format!("Overview. {}. {chosen}", screen.narrator_summary()), true),
        Some(before) if before.2 != words && !matches!(bar, Some(Bar::Keys) | None) => (words, false),
        Some(before) if before.0 != i => (format!("{}. {chosen}", screen.narrator_summary()), false),
        Some(before) if before.1 != now.1 => (chosen, false),
        Some(_) => return None,
    })
}

fn client_point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 }
}

fn focus_left_the_overview(wparam: WPARAM, lparam: LPARAM) -> bool {
    (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && !is_overview_popup(HWND(lparam.0 as *mut _))
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(popup: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(popup);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_ACTIVATE if focus_left_the_overview(wparam, lparam) => {
            close(false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            on_press(popup, client_point(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            on_release(popup, client_point(lparam));
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            cancel_drag();
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            capture_lost();
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            on_middle_click(popup, client_point(lparam));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !drag_move() {
                track_hover(popup, client_point(lparam));
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == CLOSING_TIMER => {
            closing_tick(popup);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == NOTE_TIMER => {
            clear_note(popup);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == REFRESH_TIMER => {
            refresh();
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == ANIM_TIMER => {
            animation_tick(popup);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == WALL_TIMER => {
            wallpaper_tick(popup);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            let _ = ui::refresh();
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            let _ = unsafe { InvalidateRect(Some(popup), None, false) };
            LRESULT(0)
        }
        WM_DPICHANGED => LRESULT(0),
        WM_GETOBJECT => {
            let tree = SESSION.with(|cell| cell.try_borrow().ok()?.as_ref()?.screens.iter().find(|screen| screen.popup == popup).map(|screen| screen.tree.clone()));
            match tree {
                Some(tree) => uia::answer_tree(popup, wparam, lparam, &tree),
                // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
                None => unsafe { DefWindowProcW(popup, message, wparam, lparam) },
            }
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(popup, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests;
