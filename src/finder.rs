use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use windows::Management::Deployment::PackageManager;
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_SUCCESS, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    Storage::{
        FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        Packaging::Appx::{FindPackagesByPackageFamily, GetPackageFullName, PACKAGE_FILTER_HEAD},
    },
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::{
        Accessibility::{UIA_ListControlTypeId, UIA_ListItemControlTypeId, UIA_PaneControlTypeId, UIA_TextControlTypeId},
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::restore;
use crate::ui::{self, canvas::Canvas, color::{alpha, mix, op}, fonts::F};
use crate::uia::{self, Node, Tree};
use crate::ws::{self, moves::Miss};

mod draw;
pub(crate) mod names;
mod rank;

use draw::paint;
use names::{icon, program};
use rank::{first_pick, rank, recency_order};

const CLASS: PCWSTR = w!("des-k-finder");
const CLOSING_TIMER: usize = 1;
const CLOSING_POLL_MS: u32 = 200;
const FROZEN_APP_ICON_WAIT_MS: u32 = 50;
const WHO: &str = "des-k finder";
const PLACEHOLDER: &str = "Find a window";

const WIDTH: f32 = 720.0;
const SEARCH_BOX: f32 = 48.0;
const SIDE_PADDING: f32 = 16.0;
const SEARCH_TEXT_X: f32 = 44.0;
const SEARCH_TEXT_H: f32 = 20.0;
const COUNT_ROOM: f32 = 100.0;
const LIST_PADDING: f32 = 4.0;
const ROW: f32 = 36.0;
const ROWS: usize = 9;
const ROW_X: f32 = 4.0;
const SCROLL_THUMB_ROOM: f32 = 10.0;
const ROW_W: f32 = WIDTH - ROW_X - SCROLL_THUMB_ROOM;
const ROW_PAD: f32 = 12.0;
const GAP: f32 = 12.0;
const ICON: f32 = 16.0;
const PROGRAM_X: f32 = ROW_X + ROW_PAD + ICON + GAP;
const PROGRAM_W: f32 = 140.0;
const TITLE_X: f32 = PROGRAM_X + PROGRAM_W + GAP;
const CHIP_RIGHT: f32 = ROW_X + ROW_W - ROW_PAD;
const SCREEN_RIGHT: f32 = CHIP_RIGHT - 24.0 - GAP;
const SCREEN_W: f32 = 140.0;
const TITLE_W: f32 = SCREEN_RIGHT - SCREEN_W - GAP - TITLE_X;
const KEY_LINE: f32 = 40.0;
const WHEEL_ROWS: isize = 3;
const NO_MATCH_TWO_LINES_H: f32 = 52.0;
const NOTE_PADDING: f32 = 8.0;
const NOTE_LINE_H: f32 = 20.0;
const NOTE_UNDER_LINE_H: f32 = 16.0;
const NOTE_MARGIN_BELOW: f32 = 8.0;

const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_GETMARGINS: u32 = 0x00D4;
const WM_MOUSELEAVE: u32 = 0x02A3;

const KEY_N: VIRTUAL_KEY = VIRTUAL_KEY(b'N' as u16);
const KEY_P: VIRTUAL_KEY = VIRTUAL_KEY(b'P' as u16);
const KEY_W: VIRTUAL_KEY = VIRTUAL_KEY(b'W' as u16);

struct Row {
    hwnd: HWND,
    title: String,
    program: String,
    icon: HICON,
    screen_number: usize,
    screen_name: String,
    workspace_number: usize,
    on_screen: bool,
    pinned: bool,
    unplugged: bool,
    ws_name: String,
    used: Option<Instant>,
    recency_order: usize,
    closed: bool,
    matched_letters: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    CantMove,
    CantClose,
    Gone,
    Unplugged,
}

struct NoteText {
    icon: &'static str,
    line: &'static str,
    grey_line_under: Option<String>,
    warns: bool,
}

impl Note {
    fn text(self, main_display_name: &str) -> NoteText {
        let main = if main_display_name.is_empty() { "the main display" } else { main_display_name };
        let (icon, line, grey_line_under, warns) = match self {
            Note::CantMove => ("\u{E7BA}", "Can't move this window", Some("It stays where it was.".into()), true),
            Note::CantClose => ("\u{E7BA}", "Can't close an admin window", Some("It stays open.".into()), true),
            Note::Gone => ("\u{E946}", "That window is gone", None, false),
            Note::Unplugged => ("\u{E7F4}", "Its screen was just unplugged", Some(format!("In a moment it moves to {main}; try again then.")), false),
        };
        NoteText { icon, line, grey_line_under, warns }
    }
}

struct Session {
    rows: Vec<Row>,
    shown: Vec<(usize, u32)>,
    selected: usize,
    scroll: usize,
    hover: Option<usize>,
    came_from: HWND,
    bring_here_device: String,
    present_screens: usize,
    main_display_name: String,
    query: String,
    note: Option<Note>,
    closing: Vec<HWND>,
    matcher: Matcher,
    scale: f32,
    narrator_heard: Option<(isize, String, Option<Note>)>,
}

thread_local! {
    static FINDER_WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    static TEXT_BOX: Cell<Option<HWND>> = const { Cell::new(None) };
    static TEXT_BOX_OWN_PROC: Cell<isize> = const { Cell::new(0) };
    static TEXT_BOX_BRUSH: Cell<Option<(HBRUSH, u32)>> = const { Cell::new(None) };
    static ROOT_OWNER_LAST_IN_FRONT: RefCell<HashMap<isize, Instant>> = RefCell::default();
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static TREE: Tree = Tree::default();
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with_borrow_mut(|session| session.as_mut().map(f))
}

impl Session {
    fn new(rows: Vec<Row>, came_from: HWND, bring_here_device: String, present_screens: usize, main_display_name: String, scale: f32) -> Session {
        let mut session = Session {
            rows,
            shown: Vec::new(),
            selected: 0,
            scroll: 0,
            hover: None,
            came_from,
            bring_here_device,
            present_screens,
            main_display_name,
            query: String::new(),
            note: None,
            closing: Vec::new(),
            matcher: Matcher::new(Config::DEFAULT),
            scale,
            narrator_heard: None,
        };
        session.refilter(false);
        session
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    fn refilter(&mut self, keep_selected_window: bool) {
        let kept = self.shown.get(self.selected).map(|&(i, _)| self.rows[i].hwnd);
        let (scores, by_name) = if self.query.trim().is_empty() { self.unfiltered_scores() } else { self.match_scores() };
        let old = self.selected;
        self.shown = rank(&self.rows, &scores, &by_name);
        self.selected = if keep_selected_window {
            let last = self.shown.len().saturating_sub(1);
            kept.and_then(|window| self.shown.iter().position(|&(i, _)| self.rows[i].hwnd == window)).unwrap_or(old.min(last))
        } else {
            self.scroll = 0;
            first_pick(&self.query, self.shown.len())
        };
        self.hover = None;
        self.scroll_to_selection();
    }

    fn unfiltered_scores(&mut self) -> (Vec<Option<u32>>, Vec<bool>) {
        self.rows
            .iter_mut()
            .map(|row| {
                row.matched_letters.clear();
                ((!row.closed).then_some(0), false)
            })
            .unzip()
    }

    fn match_scores(&mut self) -> (Vec<Option<u32>>, Vec<bool>) {
        let pattern = Pattern::new(&self.query, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);
        let (mut buf, mut letters) = (Vec::new(), Vec::new());
        let matcher = &mut self.matcher;
        self.rows
            .iter_mut()
            .map(|row| {
                row.matched_letters.clear();
                if row.closed {
                    return (None, false);
                }
                letters.clear();
                let Some(score) = pattern.indices(Utf32Str::new(&format!("{} {}", row.program, row.title), &mut buf), matcher, &mut letters) else {
                    let matches_its_workspace_name = !row.pinned && !row.ws_name.is_empty() && pattern.score(Utf32Str::new(&row.ws_name, &mut buf), matcher).is_some();
                    return (None, matches_its_workspace_name);
                };
                letters.sort_unstable();
                letters.dedup();
                row.matched_letters.clone_from(&letters);
                (Some(score), false)
            })
            .unzip()
    }

    fn scroll_to_selection(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + ROWS {
            self.scroll = self.selected + 1 - ROWS;
        }
        self.scroll_by(0);
    }

    fn scroll_by(&mut self, rows: isize) {
        let most = self.shown.len().saturating_sub(ROWS);
        self.scroll = (self.scroll as isize + rows).clamp(0, most as isize) as usize;
    }

    fn empty_text(&self) -> Option<&'static str> {
        match () {
            _ if !self.shown.is_empty() => None,
            _ if self.rows.iter().all(|row| row.closed) => Some("No windows"),
            _ => Some("No match"),
        }
    }

    fn count_text(&self) -> Option<String> {
        let all = self.rows.iter().filter(|row| !row.closed).count();
        match all {
            0 => None,
            _ if !self.query.trim().is_empty() => Some(format!("{} of {all}", self.shown.len())),
            1 => Some("1 window".into()),
            _ => Some(format!("{all} windows")),
        }
    }

    fn visible_rows(&self) -> usize {
        self.shown.len().min(ROWS)
    }

    fn list_h(&self) -> f32 {
        let inner = match (self.visible_rows(), self.empty_text()) {
            (0, Some("No match")) => NO_MATCH_TWO_LINES_H,
            (0, _) => ROW,
            (rows, _) => rows as f32 * ROW,
        };
        2.0 * LIST_PADDING + inner
    }

    fn note_h(&self) -> f32 {
        self.note.map_or(0.0, |note| NOTE_PADDING + NOTE_LINE_H + if note.text("").grey_line_under.is_some() { NOTE_UNDER_LINE_H } else { 0.0 } + NOTE_PADDING + NOTE_MARGIN_BELOW)
    }

    fn height(&self) -> f32 {
        SEARCH_BOX + self.list_h() + self.note_h() + KEY_LINE
    }

    fn shown_index_at(&self, y_px: i32) -> Option<usize> {
        let row = (y_px as f32 / self.scale - SEARCH_BOX - LIST_PADDING) / ROW;
        (row >= 0.0 && (row as usize) < self.visible_rows()).then(|| self.scroll + row as usize)
    }

    fn spoken_row(&self, i: usize) -> String {
        let row = &self.rows[i];
        let mut words = format!("{}, {}", row.title, row.program);
        if !row.ws_name.is_empty() {
            words += &format!(", {}", row.ws_name);
        }
        if self.present_screens > 1 || row.unplugged {
            words += &format!(", {}", row.screen_name);
        }
        words += &format!(", workspace {}", row.workspace_number);
        words += match () {
            _ if self.closing.contains(&row.hwnd) => ", closing",
            _ if row.unplugged => ", its screen was unplugged",
            _ if row.pinned => ", pinned, on every workspace",
            _ if row.on_screen => ", shown",
            _ => ", hidden",
        };
        words
    }

    fn next_narration(&mut self) -> Option<(String, bool)> {
        let now = (self.shown.get(self.selected).map_or(0, |&(i, _)| self.rows[i].hwnd.0 as isize), self.query.clone(), self.note);
        if self.narrator_heard.as_ref() == Some(&now) {
            return None;
        }
        let before = self.narrator_heard.replace(now);
        if let Some(note) = self.note
            && before.as_ref().map(|heard| heard.2) != Some(Some(note))
        {
            let NoteText { line, grey_line_under, .. } = note.text(&self.main_display_name);
            return Some((grey_line_under.map_or_else(|| line.to_string(), |u| format!("{line}. {u}")), false));
        }
        let what = match self.shown.get(self.selected) {
            Some(&(i, _)) => self.spoken_row(i),
            None => self.empty_text().unwrap_or_default().to_string(),
        };
        let filtered = before.as_ref().is_none_or(|heard| heard.1 != self.query);
        let say = match self.count_text() {
            Some(count) if filtered && !self.shown.is_empty() => format!("{count}, {what}"),
            _ => what,
        };
        let wait_for_the_text_box_to_be_read = before.is_none();
        Some((say, wait_for_the_text_box_to_be_read))
    }

    fn narrator_tree(&self) -> Node {
        let rect = |x: f32, y: f32, w: f32, h: f32| RECT { left: self.px(x), top: self.px(y), right: self.px(x + w), bottom: self.px(y + h) };
        let text = |name: String, r: RECT| Node { role: UIA_TextControlTypeId, name, rect: r, ..Node::default() };
        let mut kids = vec![];
        if let Some(count) = self.count_text() {
            kids.push(text(count, rect(WIDTH - SIDE_PADDING - COUNT_ROOM, 0.0, COUNT_ROOM, SEARCH_BOX)));
        }
        let rows = (self.shown.iter().enumerate().skip(self.scroll).take(ROWS))
            .map(|(k, &(i, _))| Node {
                role: UIA_ListItemControlTypeId,
                name: self.spoken_row(i),
                rect: rect(ROW_X, SEARCH_BOX + LIST_PADDING + (k - self.scroll) as f32 * ROW, ROW_W, ROW),
                selected: Some(k == self.selected),
                ..Node::default()
            })
            .collect();
        kids.push(Node { role: UIA_ListControlTypeId, name: "Windows".into(), rect: rect(0.0, SEARCH_BOX, WIDTH, self.list_h()), selected: None, kids: rows, ..Node::default() });
        if let Some(empty) = self.empty_text() {
            kids.push(text(empty.into(), rect(ROW_X, SEARCH_BOX + LIST_PADDING, ROW_W, self.list_h() - 2.0 * LIST_PADDING)));
        }
        if let Some(note) = self.note {
            let NoteText { line, grey_line_under, .. } = note.text(&self.main_display_name);
            kids.push(text(grey_line_under.map_or_else(|| line.to_string(), |u| format!("{line}. {u}")), rect(8.0, SEARCH_BOX + self.list_h(), WIDTH - 16.0, self.note_h() - 8.0)));
        }
        Node { role: UIA_PaneControlTypeId, name: PLACEHOLDER.into(), rect: rect(0.0, 0.0, WIDTH, self.height()), selected: None, kids, ..Node::default() }
    }
}

fn word_start_before_caret(before: &[u16]) -> usize {
    let space = |c: u16| c == b' ' as u16;
    let letter_digit_or_surrogate_half = |c: u16| (0xD800..0xE000).contains(&c) || char::from_u32(c as u32).is_some_and(char::is_alphanumeric);
    let mut start = before.len();
    while start > 0 && space(before[start - 1]) {
        start -= 1;
    }
    if start > 0 {
        let kind = letter_digit_or_surrogate_half(before[start - 1]);
        while start > 0 && !space(before[start - 1]) && letter_digit_or_surrogate_half(before[start - 1]) == kind {
            start -= 1;
        }
    }
    start
}

fn rows_of_every_window() -> Vec<Row> {
    let order = ws::views::screen_order();
    let mut rows: Vec<Row> = ROOT_OWNER_LAST_IN_FRONT.with_borrow(|last_in_front| {
        ws::views::windows()
            .into_iter()
            .map(|place| Row {
                title: ws::views::title(place.hwnd),
                program: program(place.hwnd),
                icon: icon(place.hwnd),
                screen_number: order.iter().position(|device| *device == place.device).map_or(0, |i| i + 1),
                screen_name: place.screen,
                workspace_number: place.workspace + 1,
                on_screen: place.on_screen,
                pinned: place.pinned,
                unplugged: place.unplugged,
                ws_name: place.ws_name,
                used: last_in_front.get(&(place.hwnd.0 as isize)).copied(),
                recency_order: 0,
                closed: false,
                matched_letters: vec![],
                hwnd: place.hwnd,
            })
            .collect()
    });
    recency_order(&mut rows);
    rows
}

pub fn came_to_front(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let root_owner = unsafe { GetAncestor(window, GA_ROOTOWNER) };
    let root_owner = if root_owner.is_invalid() { window } else { root_owner };
    ROOT_OWNER_LAST_IN_FRONT.with_borrow_mut(|last_in_front| last_in_front.insert(root_owner.0 as isize, Instant::now()));
}

pub fn is_open() -> bool {
    SESSION.with_borrow(Option::is_some)
}

pub fn toggle(from: ws::switch::Source) {
    if SESSION.with_borrow(Option::is_some) {
        close(true);
    } else {
        open(from);
    }
}

fn forget_windows_that_closed() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    ROOT_OWNER_LAST_IN_FRONT.with_borrow_mut(|last_in_front| last_in_front.retain(|&window, _| unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()));
}

fn scale_of(monitor: HMONITOR) -> f32 {
    let (mut dpi, mut dpi_y) = (96u32, 96u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y); }
    dpi as f32 / 96.0
}

fn empty_the_text_box_before_the_session_exists(text_box: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowTextW(text_box, w!("")) };
}

fn work_area(monitor: HMONITOR) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    info.rcWork
}

fn open(from: ws::switch::Source) {
    let Some((popup, text_box)) = window() else { return warn!("finder: window not created") };
    ui::canvas::gdiplus();
    let (monitor, device) = ws::switch::target(from);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let came_from = unsafe { GetForegroundWindow() };
    came_to_front(came_from);
    forget_windows_that_closed();
    let (present_screens, main_display_name) = ws::views::present();
    let session = Session::new(rows_of_every_window(), came_from, device.clone(), present_screens, main_display_name, scale_of(monitor));
    let (window_count, width_px, height_px, scale) = (session.rows.len(), session.px(WIDTH), session.px(session.height()), session.scale);
    empty_the_text_box_before_the_session_exists(text_box);
    SESSION.set(Some(session));
    let work = work_area(monitor);
    let (x, y) = ((work.left + work.right - width_px) / 2, work.top + (work.bottom - work.top) / 5);
    ui::border(popup, ui::theme().b.popup_edge);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(popup, Some(HWND_TOPMOST), x, y, width_px, height_px, SWP_NOACTIVATE) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SendMessageW(text_box, WM_SETFONT, Some(WPARAM(ui::fonts::fonts(scale).get(F::Body).0 as usize)), Some(LPARAM(0))) };
    refresh();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = ShowWindow(popup, SW_SHOW);
        let _ = SetForegroundWindow(popup);
        let _ = SetFocus(Some(text_box));
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    if unsafe { GetForegroundWindow() } != popup {
        close(false);
        return warn!("finder: Windows refused focus");
    }
    info!("finder: opened on {device}, {window_count} windows");
}

fn give_focus_back_before_hiding(came_from: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let to = unsafe { if IsWindow(Some(came_from)).as_bool() { came_from } else { GetShellWindow() } };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(to) };
}

pub fn close(give_back: bool) {
    let Some(session) = SESSION.with_borrow_mut(Option::take) else { return };
    let Some(popup) = FINDER_WINDOW.get() else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    let _ = unsafe { KillTimer(Some(popup), CLOSING_TIMER) };
    if give_back {
        give_focus_back_before_hiding(session.came_from);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { ShowWindow(popup, SW_HIDE) };
}

fn refresh() {
    let (Some(popup), Some(text_box)) = (FINDER_WINDOW.get(), TEXT_BOX.get()) else { return };
    let Some((width_px, height_px, text_box_at, tree, narration)) = with_session(|session| {
        let at = RECT { left: session.px(SEARCH_TEXT_X), top: session.px((SEARCH_BOX - 1.0 - SEARCH_TEXT_H) / 2.0), right: session.px(WIDTH - SIDE_PADDING - COUNT_ROOM), bottom: 0 };
        (session.px(WIDTH), session.px(session.height()), RECT { bottom: at.top + session.px(SEARCH_TEXT_H), ..at }, session.narrator_tree(), session.next_narration())
    }) else {
        return;
    };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = SetWindowPos(popup, None, 0, 0, width_px, height_px, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = MoveWindow(text_box, text_box_at.left, text_box_at.top, text_box_at.right - text_box_at.left, text_box_at.bottom - text_box_at.top, true);
        let _ = InvalidateRect(Some(popup), None, false);
    }
    TREE.with(|shared| {
        if let Ok(mut current) = shared.try_lock() {
            *current = tree;
        }
    });
    if let Some((words, queue)) = narration {
        uia::notify(popup, &words, WHO, queue);
    }
}

fn step(by: isize) {
    with_session(|session| {
        if let Some(last) = session.shown.len().checked_sub(1) {
            session.selected = (session.selected as isize + by).clamp(0, last as isize) as usize;
            session.note = None;
            session.scroll_to_selection();
        }
    });
    refresh();
}

fn set_note(note: Note) {
    with_session(|session| session.note = Some(note));
    refresh();
}

fn drop_row(window: HWND, note: Option<Note>) {
    with_session(|session| {
        if let Some(row) = session.rows.iter_mut().find(|row| row.hwnd == window) {
            row.closed = true;
        }
        session.refilter(true);
        session.note = note;
    });
    refresh();
}

enum Act {
    Go,
    Bring,
    Close,
}

fn act(how: Act) {
    let Some((window, bring_here_device)) = with_session(|session| {
        let &(i, _) = session.shown.get(session.selected)?;
        Some((session.rows[i].hwnd, session.bring_here_device.clone()))
    })
    .flatten() else {
        return;
    };
    let done = match how {
        Act::Go => ws::moves::go_to(window),
        Act::Bring => ws::moves::bring(window, &bring_here_device),
        Act::Close => return close_window(window),
    };
    match done {
        Ok(()) => {
            came_to_front(window);
            close(false);
            if matches!(how, Act::Go) {
                crate::welcome::tried(crate::welcome::Try::Find);
            }
        }
        Err(Miss::Gone) => {
            info!("finder: {} is gone", ws::views::who(window));
            drop_row(window, Some(Note::Gone));
        }
        Err(Miss::CantMove) => set_note(Note::CantMove),
        Err(Miss::Unplugged) => {
            info!("finder: {} waits for its unplugged screen to fold", ws::views::who(window));
            set_note(Note::Unplugged);
        }
    }
}

fn close_window(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        info!("finder: {} is gone", ws::views::who(window));
        return drop_row(window, Some(Note::Gone));
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    match unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
        Ok(()) => {
            with_session(|session| {
                if !session.closing.contains(&window) {
                    session.closing.push(window);
                }
            });
            if let Some(popup) = FINDER_WINDOW.get() {
                // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
                unsafe { SetTimer(Some(popup), CLOSING_TIMER, CLOSING_POLL_MS, None) };
            }
            refresh();
        }
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            warn!("finder: can't close {}, it runs as admin", ws::views::who(window));
            set_note(Note::CantClose);
        }
        Err(e) => warn!("finder: can't close {}: {e}", ws::views::who(window)),
    }
}

fn closed_or_hid_itself(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { !IsWindow(Some(window)).as_bool() || !IsWindowVisible(window).as_bool() }
}

fn drop_rows_that_closed() {
    let gone = with_session(|session| {
        let gone: Vec<(HWND, String)> = session.closing.iter().filter(|&&window| closed_or_hid_itself(window)).map(|&window| (window, ws::views::who(window))).collect();
        session.closing.retain(|window| !gone.iter().any(|(closed, _)| closed == window));
        (gone, session.closing.is_empty())
    });
    let Some((gone, none_left)) = gone else { return };
    for (window, app) in gone {
        info!("finder: closed {app}");
        drop_row(window, None);
    }
    if none_left && let Some(popup) = FINDER_WINDOW.get() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = KillTimer(Some(popup), CLOSING_TIMER); }
    }
}

fn text_box_text(text_box: HWND) -> Vec<u16> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let mut buf = vec![0u16; unsafe { GetWindowTextLengthW(text_box) } as usize + 1];
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let len = unsafe { GetWindowTextW(text_box, &mut buf) }.max(0) as usize;
    buf.truncate(len);
    buf
}

fn delete_word_before_caret(text_box: HWND) {
    let (mut start, mut end) = (0u32, 0u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { SendMessageW(text_box, EM_GETSEL, Some(WPARAM(&mut start as *mut _ as usize)), Some(LPARAM(&mut end as *mut _ as isize))) };
    if start == end {
        let text = text_box_text(text_box);
        start = word_start_before_caret(&text[..(end as usize).min(text.len())]) as u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SendMessageW(text_box, EM_SETSEL, Some(WPARAM(start as usize)), Some(LPARAM(end as isize))) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SendMessageW(text_box, EM_REPLACESEL, Some(WPARAM(1)), Some(LPARAM(w!("").as_ptr() as isize))) };
}

pub fn took_key(msg: &MSG) -> bool {
    if !matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) || TEXT_BOX.get() != Some(msg.hwnd) || SESSION.with_borrow(Option::is_none) {
        return false;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let held = |vk: VIRTUAL_KEY| unsafe { GetKeyState(vk.0 as i32) } < 0;
    let (ctrl, shift) = (held(VK_CONTROL), held(VK_SHIFT));
    match VIRTUAL_KEY(msg.wParam.0 as u16) {
        VK_UP => step(-1),
        VK_DOWN => step(1),
        VK_TAB => step(if shift { -1 } else { 1 }),
        KEY_P if ctrl => step(-1),
        KEY_N if ctrl => step(1),
        VK_RETURN => act(if shift { Act::Bring } else { Act::Go }),
        KEY_W if ctrl => act(Act::Close),
        VK_ESCAPE => close(true),
        VK_BACK if ctrl => delete_word_before_caret(msg.hwnd),
        _ => return false,
    }
    true
}

fn show_or_hide_the_placeholder(text_box: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = InvalidateRect(Some(text_box), None, true); }
}

fn on_text_change() {
    let Some(text_box) = TEXT_BOX.get() else { return };
    let text = String::from_utf16_lossy(&text_box_text(text_box));
    show_or_hide_the_placeholder(text_box);
    if with_session(|session| {
        session.query = text;
        session.note = None;
        session.refilter(false);
    })
    .is_some()
    {
        refresh();
    }
}

fn on_click(y_px: i32) {
    let hit = with_session(|session| {
        let shown_index = session.shown_index_at(y_px)?;
        session.selected = shown_index;
        session.note = None;
        Some(())
    });
    if hit.flatten().is_some() {
        refresh();
        act(Act::Go);
    }
}

fn on_hover(popup: HWND, y_px: Option<i32>) {
    let changed = with_session(|session| {
        let shown_index = y_px.and_then(|y| session.shown_index_at(y));
        std::mem::replace(&mut session.hover, shown_index) != shown_index
    });
    if changed == Some(true) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(popup), None, false); }
    }
    if y_px.is_some() {
        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: popup, dwHoverTime: 0 };
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { let _ = TrackMouseEvent(&mut track); }
    }
}

fn on_wheel(delta: i16) {
    with_session(|session| session.scroll_by(-(delta as isize) * WHEEL_ROWS / WHEEL_DELTA as isize));
    refresh();
}

pub(crate) fn text_box_brush(color: u32) -> HBRUSH {
    if let Some((brush, made_for)) = TEXT_BOX_BRUSH.get()
        && made_for == color
    {
        return brush;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let brush = unsafe { CreateSolidBrush(ui::color::cref(color)) };
    if let Some((old, _)) = TEXT_BOX_BRUSH.replace(Some((brush, color))) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { let _ = DeleteObject(old.into()); }
    }
    brush
}

fn paint_placeholder(text_box: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let dc = GetDC(Some(text_box));
        let font = HFONT(SendMessageW(text_box, WM_GETFONT, None, None).0 as *mut _);
        let old = SelectObject(dc, font.into());
        SetTextColor(dc, ui::color::cref(ui::theme().b.tx2));
        SetBkMode(dc, TRANSPARENT);
        let left_margin = (SendMessageW(text_box, EM_GETMARGINS, None, None).0 & 0xFFFF) as i32;
        let caret_width = (GetDpiForWindow(text_box) as i32 + 95) / 96;
        let wide: Vec<u16> = PLACEHOLDER.encode_utf16().collect();
        let _ = HideCaret(Some(text_box));
        let _ = TextOutW(dc, left_margin + caret_width, 0, &wide);
        let _ = ShowCaret(Some(text_box));
        SelectObject(dc, old);
        ReleaseDC(Some(text_box), dc);
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn text_box_proc(text_box: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEWHEEL
        && let Some(popup) = FINDER_WINDOW.get()
    {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        return unsafe { SendMessageW(popup, msg, Some(wp), Some(lp)) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let own: WNDPROC = unsafe { std::mem::transmute(TEXT_BOX_OWN_PROC.get()) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let result = unsafe { CallWindowProcW(own, text_box, msg, wp, lp) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if msg == WM_PAINT && unsafe { GetWindowTextLengthW(text_box) } == 0 {
        paint_placeholder(text_box);
    }
    result
}

fn color_the_text_box(dc: HDC) -> LRESULT {
    let b = ui::theme().b;
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        SetTextColor(dc, ui::color::cref(b.tx));
        SetBkColor(dc, ui::color::cref(b.card));
    }
    LRESULT(text_box_brush(b.card).0 as isize)
}

fn follow_the_theme(popup: HWND) {
    ui::refresh();
    ui::border(popup, ui::theme().b.popup_edge);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = InvalidateRect(Some(popup), None, false); }
    if let Some(text_box) = TEXT_BOX.get() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(text_box), None, true); }
    }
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
        WM_CTLCOLOREDIT => color_the_text_box(HDC(wp.0 as *mut _)),
        WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => {
            on_text_change();
            LRESULT(0)
        }
        WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            close(false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            on_click((lp.0 >> 16) as i16 as i32);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            on_hover(hwnd, Some((lp.0 >> 16) as i16 as i32));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            on_hover(hwnd, None);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            on_wheel((wp.0 >> 16) as i16);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == CLOSING_TIMER => {
            drop_rows_that_closed();
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(hwnd);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_GETOBJECT => TREE.with(|tree| uia::answer_tree(hwnd, wp, lp, tree)),
        WM_DPICHANGED => LRESULT(0),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn window() -> Option<(HWND, HWND)> {
    if let (Some(popup), Some(text_box)) = (FINDER_WINDOW.get(), TEXT_BOX.get()) {
        return Some((popup, text_box));
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let program = unsafe { GetModuleHandleW(None) }.ok()?;
    let popup = ui::popup(CLASS, Some(wndproc), WS_EX_TOPMOST, false)?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowTextW(popup, &HSTRING::from(PLACEHOLDER)) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let text_box = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), w!(""), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32), 0, 0, 0, 0, Some(popup), None, Some(program.into()), None) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    TEXT_BOX_OWN_PROC.set(unsafe { SetWindowLongPtrW(text_box, GWLP_WNDPROC, text_box_proc as *const () as isize) });
    uia::name_control(text_box, PLACEHOLDER);
    FINDER_WINDOW.set(Some(popup));
    TEXT_BOX.set(Some(text_box));
    Some((popup, text_box))
}

#[cfg(test)]
mod tests;
