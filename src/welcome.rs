use std::cell::{Cell, RefCell};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{Gdi::*, GdiPlus::DashStyleDash},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::*,
        Controls::WM_MOUSELEAVE,
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, w};

use crate::controls::{self, Screen, Style, Tone, record, widgets::Cards};
use crate::settings::{self, Action, CTRL, Combo, Motion, Owner, Settings, WIN, edit::Edit};
use crate::settings_page::{self as sp, menu::{Does, Menu}, recording::{Plan, Prompt}, rows::{Kind, WinKey}};
use crate::setup::{self, GaveBack, Row as PadRow, State as PadState, Wrote};
use crate::ui::{self, Theme, canvas::{Bx, Canvas, buffered}, color::{mix, op}, dark_title, fonts::{F, Fonts}, theme};
use crate::uia::{self, Node, Tree};

mod draw;
mod keyboard;
mod pad;
mod steps;

use draw::{Out, choice_words, compose};
use steps::{COPILOT_ROW, Field, Rec, Step, TAKES, commit, field_of_key, field_of_recording, field_title, go, grow_tick, next_step, plan_pair, plan_side, recording_for, run, save, stop_growing};

const CLASS: PCWSTR = w!("des-k-welcome");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const ACCESSIBLE_NAME: &str = "des-k first run";

const CLIENT_W: f32 = 640.0;
const SHORT_CLIENT_H: f32 = 568.0;
const TALL_CLIENT_H: f32 = 648.0;
const GROW_MS: u32 = 150;
const GROW_TIMER: usize = 1;
const STEP_LEFT: f32 = 32.0;
const FOOTER_H: f32 = 68.0;
const ROW_LEAST_HEIGHT: f32 = 52.0;
const KEY_COLUMN_W: f32 = 160.0;
const WHEEL_NOTCH: f32 = 120.0;
const SCROLL_PER_NOTCH: f32 = 48.0;

const ABOVE_THE_STEP: u8 = 0;
const IN_THE_STEP: u8 = 1;
const FOOTER: u8 = 2;
const OPEN_MENU: u8 = 3;

const ICON_CHECK: &str = "\u{E73E}";
const ICON_WARNING: &str = "\u{E7BA}";
const ICON_INFO: &str = "\u{E946}";
const ICON_KEYBOARD: &str = "\u{E765}";
const ICON_ADD: &str = "\u{E710}";
const ICON_EDIT: &str = "\u{E70F}";
const ICON_CHEVRON_DOWN: &str = "\u{E70D}";
const ICON_CHEVRON_UP: &str = "\u{E70E}";
const ICON_CHEVRON_RIGHT: &str = "\u{E76C}";
const ICON_SETTINGS: &str = "\u{E713}";

thread_local! {
    static FIRST: RefCell<Option<Win>> = const { RefCell::new(None) };
    static LAST_GIVE_BACK: Cell<Option<GaveBack>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Try {
    Switch,
    Overview,
    Find,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pad {
    Windows,
    ReadOn,
    GiveBack,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Next,
    Back,
    Skip,
    Field(Field),
    Side(usize),
    SideAt(usize, bool),
    More,
    Toggle(&'static str),
    Minus(&'static str),
    Plus(&'static str),
    Pick(&'static str),
    Choice(&'static str, usize),
    Picker(usize),
    Item(usize),
    Pad(Pad),
    Show,
    Cancel,
    Move,
}

impl Ctl {
    fn keyboard_stop(self) -> Ctl {
        match self {
            Ctl::Choice(key, _) => Ctl::Pick(key),
            Ctl::SideAt(row, _) => Ctl::Side(row),
            ctl => ctl,
        }
    }

    fn enter_presses_it(self) -> bool {
        !matches!(self, Ctl::Toggle(_) | Ctl::Pick(_) | Ctl::Side(_))
    }
}

impl controls::Id for Ctl {
    fn writes_settings(self) -> bool {
        false
    }
}

type Hit = controls::Hit<Ctl, u8>;

#[derive(Clone, PartialEq, Default)]
struct Pics {
    screens: Vec<crate::ws::views::ScreenInfo>,
    view: crate::ws::views::View,
    pad: Option<PadState>,
    screen_under_mouse: String,
}

struct Switched {
    screen_name: String,
    to: usize,
    only_screen: bool,
}

#[derive(Clone, Copy)]
struct Grow {
    started: Instant,
    from: f32,
    to: f32,
    ms: u32,
}

struct Win {
    hwnd: HWND,
    scale: f32,
    theme: Theme,
    fonts: Fonts,
    step: Step,
    more_open: [bool; 5],
    tried: [bool; 3],
    switched: Option<Switched>,
    scroll: f32,
    scroll_to_end_next: bool,
    content: f32,
    step_view: (f32, f32),
    hits: Vec<Hit>,
    focus: Option<Ctl>,
    last_input_was_a_key: bool,
    hover: Option<Ctl>,
    press: Option<Ctl>,
    client_w: f32,
    client_h: f32,
    tallest_client_h: f32,
    grow: Option<Grow>,
    rec: Option<Rec>,
    refused: Option<(String, String)>,
    prompt: Option<Prompt>,
    menu: Option<Menu>,
    failed_save: Option<(String, String)>,
    pics: Pics,
    tree: Tree,
}

impl Win {
    fn new(hwnd: HWND, scale: f32, theme: Theme, tallest_client_h: f32) -> Win {
        Win {
            hwnd,
            scale,
            theme,
            fonts: Fonts::new(scale),
            step: Step::Try,
            more_open: [false; 5],
            tried: [false; 3],
            switched: None,
            scroll: 0.0,
            scroll_to_end_next: false,
            content: 0.0,
            step_view: (0.0, 0.0),
            hits: vec![],
            focus: Some(Ctl::Next),
            last_input_was_a_key: false,
            hover: None,
            press: None,
            client_w: CLIENT_W,
            client_h: SHORT_CLIENT_H.min(tallest_client_h),
            tallest_client_h,
            grow: None,
            rec: None,
            refused: None,
            prompt: None,
            menu: None,
            failed_save: None,
            pics: Pics::default(),
            tree: Arc::new(Mutex::new(Node::default())),
        }
    }
}

fn get<R>(f: impl FnOnce(&Win) -> R) -> Option<R> {
    ui::get(&FIRST, "first run get", f)
}

fn set<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    ui::set(&FIRST, "first run set", f)
}

fn hwnd() -> Option<HWND> {
    get(|win| win.hwnd)
}

fn is_recording() -> bool {
    get(|win| win.rec.is_some()) == Some(true)
}

fn menu_is_open() -> bool {
    get(|win| win.menu.is_some()) == Some(true)
}

fn is_minimized(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsIconic(window) }.as_bool()
}

fn repaint() {
    if let Some(window) = hwnd() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(window), None, false); }
    }
}

fn close_window(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(window); }
}

fn measure(win: &Win) -> Out {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { GetDC(Some(win.hwnd)) };
    let out = compose(&mut Canvas::new(dc, false, win.scale, win.theme, &win.fonts), win);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(Some(win.hwnd), dc) };
    out
}

fn keep_the_focus_on_a_stop_still_there(win: &mut Win) {
    if let Some(focus) = win.focus
        && !win.hits.iter().any(|hit| hit.ctl.keyboard_stop() == focus)
    {
        win.focus = Some(Ctl::Next);
    }
}

fn give_narrator_the_step_as_painted(win: &Win, words_around_stops: Vec<Node>, narrator_reads: Vec<(Ctl, Node)>) {
    let scale = win.scale;
    let px = |at: Bx| RECT { left: (at.0 * scale) as i32, top: (at.1 * scale) as i32, right: ((at.0 + at.2) * scale) as i32, bottom: ((at.1 + at.3) * scale) as i32 };
    let mut kids: Vec<Node> = words_around_stops;
    kids.extend(narrator_reads.into_iter().map(|(ctl, mut node)| {
        if let Some(hit) = win.hits.iter().find(|hit| hit.ctl.keyboard_stop() == ctl) {
            node.rect = px(hit.at);
        }
        node.focused = win.focus == Some(ctl);
        node
    }));
    let root = Node { role: UIA_PaneControlTypeId, name: ACCESSIBLE_NAME.into(), rect: px((0.0, 0.0, win.client_w, win.client_h)), kids, ..Node::default() };
    if let Ok(mut tree) = win.tree.lock() {
        *tree = root;
    }
}

fn apply_layout(win: &mut Win, out: Out) -> bool {
    let most = (out.content - (out.step_view.1 - out.step_view.0)).max(0.0);
    let scroll = if std::mem::take(&mut win.scroll_to_end_next) { most } else { win.scroll.clamp(0.0, most) };
    let moved = scroll != win.scroll;
    win.scroll = scroll;
    win.content = out.content;
    win.step_view = out.step_view;
    win.hits = out.hits;
    keep_the_focus_on_a_stop_still_there(win);
    give_narrator_the_step_as_painted(win, out.words_around_stops, out.narrator_reads);
    moved
}

fn layout() {
    for _ in 0..2 {
        let Some(out) = get(measure) else {
            return;
        };
        if set(|win| apply_layout(win, out)) != Some(true) {
            break;
        }
    }
    repaint();
}

pub fn refresh() {
    if hwnd().is_some() {
        took_new_pictures();
        layout();
    }
}

pub fn tick() {
    if let Some(window) = hwnd()
        && !is_minimized(window)
        && took_new_pictures()
    {
        layout();
    }
}

fn end_a_give_back_that_worked_once_gestures_read_off(pad: &PadState) {
    if pad.windows_gestures_off && LAST_GIVE_BACK.get().is_some_and(|give_back| !give_back.some_write_failed()) {
        LAST_GIVE_BACK.set(None);
    }
}

fn took_new_pictures() -> bool {
    let settings = settings::get();
    let lowered_shared_count = |id: &str| settings.follows_shared(id).then(|| settings.shared_count.saturating_sub(1).max(2));
    let Some(view) = crate::ws::views::view(&[&lowered_shared_count]) else { return false };
    let pad = setup::state();
    end_a_give_back_that_worked_once_gestures_read_off(&pad);
    let new = Pics { screens: crate::ws::views::screen_info(), view, pad: Some(pad), screen_under_mouse: crate::ws::switch::under_mouse().1 };
    set(|win| {
        let changed = win.pics != new;
        win.pics = new;
        changed
    }) == Some(true)
}

fn scroll_to(y: f32) {
    let _ = set(|win| win.scroll = y);
    layout();
}

fn scroll_by(dy: f32) {
    if let Some(y) = get(|win| win.scroll + dy) {
        scroll_to(y);
    }
}

fn scroll_that_shows_the_focus(win: &Win) -> Option<f32> {
    let at = win.hits.iter().filter(|hit| Some(hit.ctl.keyboard_stop()) == win.focus && hit.group == IN_THE_STEP).map(|hit| hit.at).next()?;
    let (top, bottom) = (at.1 - 12.0, at.1 + at.3 + 12.0);
    if top < win.step_view.0 {
        Some(top - win.step_view.0)
    } else if bottom > win.step_view.1 {
        Some(bottom - win.step_view.1)
    } else {
        None
    }
}

fn tell_narrator_the_focus_moved() {
    if let Some((window, tree)) = get(|win| (win.hwnd, win.tree.clone())) {
        uia::focus_moved(window, &tree, ACCESSIBLE_NAME);
    }
}

fn reveal_focus() {
    match get(scroll_that_shows_the_focus).flatten() {
        Some(dy) => scroll_by(dy),
        None => layout(),
    }
    tell_narrator_the_focus_moved();
}

fn stop_other_windows_recording() {
    crate::hints::cancel_recording();
    crate::settings_page::recording::cancel_recording();
}

fn start_recording(rec: Rec) {
    let _ = set(|win| {
        win.rec = Some(rec);
        win.refused = None;
        win.prompt = None;
        win.menu = None;
        win.focus = Some(Ctl::Cancel);
    });
    stop_other_windows_recording();
    record::start(hwnd());
    layout();
    reveal_focus();
}

fn stop_recording() {
    record::stop(hwnd());
    let _ = set(|win| {
        let field = win.rec.and_then(field_of_recording);
        win.rec = None;
        win.refused = None;
        if win.focus == Some(Ctl::Cancel) {
            win.focus = Some(field.map_or(Ctl::Next, Ctl::Field));
        }
    });
    layout();
}

pub fn cancel_recording() {
    if is_recording() {
        stop_recording();
    }
}

pub fn owns(window: HWND) -> bool {
    hwnd() == Some(window)
}

pub fn recorded(vk: u16, mods: u8) {
    let Some(rec) = get(|win| win.rec).flatten() else { return };
    let esc_alone = vk == VK_ESCAPE.0 && mods == 0;
    if esc_alone {
        return stop_recording();
    }
    let kind = match rec {
        Rec::Digits(_) => record::Kind::Digit,
        Rec::Pair { .. } => record::Kind::Arrow,
        Rec::List { .. } | Rec::Gesture { .. } => record::Kind::Combo,
    };
    if let Err((title, sub)) = record::check(vk, mods, kind, &record::WORDS) {
        let _ = set(|win| win.refused = Some((title.into(), sub.into())));
        return layout();
    }
    stop_recording();
    let title = |rec: Rec| field_of_recording(rec).map_or("Gestures", field_title);
    match rec {
        Rec::Digits(key) => run(sp::recording::plan_digits(key, mods)),
        Rec::Pair { previous, next } => run(plan_pair(previous, next, mods, true, title(rec))),
        Rec::List { key, replaces } => run(sp::recording::plan_combo(key, replaces, Combo { mods, vk })),
        Rec::Gesture { row, times } => {
            if let Some(edit) = sp::menu::gesture_edit(row, times, Some(Action::Combo(Combo { mods, vk }))) {
                commit(edit, "Gestures");
            }
        }
    }
}

fn what_switched() -> Switched {
    let (_, device) = crate::ws::switch::under_mouse();
    let screens = crate::ws::views::screen_info();
    let view = crate::ws::views::view(&[]);
    let to = view.as_ref().and_then(|view| view.active.iter().find(|(d, _)| *d == device).map(|(_, active)| *active)).unwrap_or(0);
    let screen_name = view.as_ref().and_then(|view| view.names.iter().find(|(d, _)| *d == device).map(|(_, name)| name.clone())).or_else(|| screens.iter().find(|screen| screen.device == device).map(|screen| screen.name.clone())).unwrap_or_default();
    Switched { screen_name, to, only_screen: screens.len() < 2 }
}

pub(crate) fn tried(what: Try) {
    if hwnd().is_none() {
        return;
    }
    let switched = (what == Try::Switch).then(what_switched);
    let _ = set(|win| {
        win.tried[what as usize] = true;
        if let Some(switched) = switched {
            win.switched = Some(switched);
        }
    });
    took_new_pictures();
    layout();
}

fn step_value(key: &'static str, up: bool) {
    let settings = settings::get();
    let Some(sp::rows::Row { kind: Kind::Step { lo, hi, by, .. }, .. }) = sp::rows::find_row(key) else { return };
    let not_in_use = !sp::rows::unused(&settings, key).is_empty();
    if not_in_use {
        return;
    }
    let value = sp::rows::value(&settings, key);
    let stepped = sp::rows::stepped(value, *lo, *hi, *by, up);
    if stepped != value {
        save(key, stepped);
    }
}

fn open_menu(row: usize, times: u8, family: Option<usize>) {
    let Some(at) = get(|win| win.hits.iter().find(|hit| hit.ctl == Ctl::Picker(row)).map(|hit| hit.at)).flatten() else { return };
    let menu = Menu { row, times, digit_family: family, picker_at: at, focus: 0 };
    let focus = sp::menu::menu_lines(&menu, &settings::get()).iter().position(|line| line.on).unwrap_or(0);
    let _ = set(|win| win.menu = Some(Menu { focus, ..menu }));
    layout();
}

fn close_menu() {
    let _ = set(|win| win.menu = None);
    layout();
}

fn choose(line: usize) {
    let Some(menu) = get(|win| win.menu).flatten() else { return };
    let lines = sp::menu::menu_lines(&menu, &settings::get());
    let Some(chosen) = lines.get(line) else { return };
    match chosen.does {
        Does::Set(action) => {
            close_menu();
            if let Some(edit) = sp::menu::gesture_edit(menu.row, menu.times, action) {
                commit(edit, "Gestures");
            }
        }
        Does::RecordCombo => start_recording(Rec::Gesture { row: menu.row, times: menu.times }),
        Does::OpenFamily(family) => open_menu(menu.row, menu.times, Some(family)),
        Does::OpenTwiceMenu => open_menu(menu.row, 2, None),
    }
}

pub(crate) fn give_back_gestures() {
    if let Some(give_back) = setup::give_back() {
        LAST_GIVE_BACK.set(Some(give_back));
    }
    refresh();
}

pub(crate) fn gave_back() -> Option<GaveBack> {
    LAST_GIVE_BACK.get()
}

fn toggle_more() {
    let _ = set(|win| {
        let step = win.step.index();
        win.more_open[step] = !win.more_open[step];
        win.scroll_to_end_next = win.more_open[step];
    });
    layout();
}

fn cancel() {
    if is_recording() {
        stop_recording();
        return;
    }
    let _ = set(|win| {
        let field = win.prompt.take().and_then(|prompt| field_of_key(prompt.under_row));
        win.focus = Some(field.map_or(Ctl::Next, Ctl::Field));
    });
    layout();
}

fn move_the_key_here() {
    if let Some(prompt) = set(|win| win.prompt.take()).flatten() {
        let field = field_of_key(prompt.under_row);
        let _ = set(|win| win.focus = Some(field.map_or(Ctl::Next, Ctl::Field)));
        commit(prompt.edit, field.map_or("Shortcuts", field_title));
    }
}

fn act(ctl: Ctl) {
    let Some(window) = hwnd() else { return };
    let settings = settings::get();
    match ctl {
        Ctl::Next => match next_step(false) {
            Some(step) => go(step),
            None => close_window(window),
        },
        Ctl::Back => {
            if let Some(step) = next_step(true) {
                go(step);
            }
        }
        Ctl::Skip => go(Step::Done),
        Ctl::Field(field) => {
            if let Some(rec) = recording_for(field) {
                start_recording(rec);
            }
        }
        Ctl::SideAt(COPILOT_ROW, to_des_k) => {
            if settings.copilot_as_right_ctrl != to_des_k {
                commit(Edit::Value("copilot_as_right_ctrl", to_des_k.into()), TAKES[COPILOT_ROW].title);
            }
        }
        Ctl::SideAt(row, to_des_k) => run(plan_side(row, to_des_k)),
        Ctl::Side(_) | Ctl::Pick(_) => {}
        Ctl::More => toggle_more(),
        Ctl::Toggle(key) => save(key, 1 - sp::rows::value(&settings, key)),
        Ctl::Minus(key) => step_value(key, false),
        Ctl::Plus(key) => step_value(key, true),
        Ctl::Choice(key, chosen) => match sp::rows::find_row(key).map(|row| row.kind) {
            Some(Kind::Pair(..)) => save(key, (chosen == 0) as i64),
            _ => save(key, chosen as i64),
        },
        Ctl::Picker(row) => open_menu(row, 1, None),
        Ctl::Item(usize::MAX) => {}
        Ctl::Item(line) => choose(line),
        Ctl::Pad(Pad::Windows) => {
            setup::use_gestures();
            refresh();
        }
        Ctl::Pad(Pad::ReadOn) => save("touchpad.enabled", 1),
        Ctl::Pad(Pad::GiveBack) => give_back_gestures(),
        Ctl::Show => crate::hints::show(),
        Ctl::Cancel => cancel(),
        Ctl::Move => move_the_key_here(),
    }
}

fn client_point_dip(lp: LPARAM, scale: f32) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32 / scale, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / scale)
}

fn hit_at(win: &Win, (x, y): (f32, f32)) -> Option<Ctl> {
    let inside = |(left, top, width, height): Bx| x >= left && x < left + width && y >= top && y < top + height;
    let menu_open = win.menu.is_some();
    let can_be_hit = |hit: &Hit| if menu_open { hit.group == OPEN_MENU } else { hit.group != IN_THE_STEP || (y >= win.step_view.0 && y < win.step_view.1) };
    win.hits.iter().find(|hit| can_be_hit(hit) && inside(hit.at)).map(|hit| hit.ctl)
}

fn bring_to_front(window: HWND) {
    if is_minimized(window) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = ShowWindow(window, SW_RESTORE); }
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetForegroundWindow(window); }
}

fn register_class(program: HINSTANCE) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: program, lpszClassName: CLASS, hCursor: arrow, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let _fails_harmlessly_when_it_opens_again = unsafe { RegisterClassW(&class) };
}

fn set_icon(window: HWND) {
    if let Some(icon) = crate::tray::draw_icon() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize))) };
    }
}

fn tallest_client_h_that_fits(window: HWND, work: RECT, scale: f32) -> f32 {
    let (_, frame_h) = outer_size_for_client(window, CLIENT_W, 0.0);
    (((work.bottom - work.top) - frame_h) as f32 / scale).min(TALL_CLIENT_H)
}

fn place_so_the_tallest_step_fits_below_the_same_top(window: HWND, work: RECT, tallest_client_h: f32) {
    let (outer_w, outer_h) = outer_size_for_client(window, CLIENT_W, SHORT_CLIENT_H.min(tallest_client_h));
    let (_, tallest_outer_h) = outer_size_for_client(window, CLIENT_W, tallest_client_h);
    let (x, y) = ((work.left + work.right - outer_w) / 2, ((work.top + work.bottom - tallest_outer_h) / 2).max(work.top));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(window, None, x, y, outer_w, outer_h, SWP_NOZORDER | SWP_NOACTIVATE); }
}

pub fn show() {
    if let Some(window) = hwnd() {
        bring_to_front(window);
        return;
    }
    ui::canvas::gdiplus();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else { return };
    let program: HINSTANCE = module.into();
    register_class(program);
    let work = ui::work_area_under_the_mouse();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let window = match unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("des-k"), STYLE, work.left, work.top, 100, 100, None, None, Some(program), None) } {
        Ok(window) => window,
        Err(e) => return warn!("first run: no window: {e}"),
    };
    set_icon(window);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let scale = unsafe { GetDpiForWindow(window) } as f32 / 96.0;
    let theme = theme();
    dark_title(window, &theme);
    crate::ui::transitions(window, false);
    let tallest_client_h = tallest_client_h_that_fits(window, work, scale);
    FIRST.set(Some(Win::new(window, scale, theme, tallest_client_h)));
    place_so_the_tallest_step_fits_below_the_same_top(window, work, tallest_client_h);
    took_new_pictures();
    layout();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = ShowWindow(window, SW_SHOW); }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetForegroundWindow(window); }
}

fn outer_size_for_client(window: HWND, client_w: f32, client_h: f32) -> (i32, i32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let dpi = unsafe { GetDpiForWindow(window) };
    let scale = dpi as f32 / 96.0;
    let mut rect = RECT { left: 0, top: 0, right: (client_w * scale).round() as i32, bottom: (client_h * scale).round() as i32 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = AdjustWindowRectExForDpi(&mut rect, STYLE, false, WINDOW_EX_STYLE(0), dpi); }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn paint(window: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(window, &mut paint) };
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetClientRect(window, &mut client); }
    let _ = get(|win| {
        buffered(dc, 0, 0, client.right, client.bottom, |back| {
            let mut c = Canvas::new(back, true, win.scale, win.theme, &win.fonts);
            c.boxed((0.0, 0.0, client.right as f32 / win.scale + 1.0, client.bottom as f32 / win.scale + 1.0), 0.0, win.theme.b.bg, None);
            compose(&mut c, win);
        })
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = EndPaint(window, &paint); }
}

fn on_wheel(wp: WPARAM) {
    if menu_is_open() {
        return;
    }
    let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
    scroll_by(-delta / WHEEL_NOTCH * SCROLL_PER_NOTCH);
}

fn on_press(window: HWND, lp: LPARAM) {
    if is_recording() {
        stop_recording();
        return;
    }
    if get(|win| win.menu.is_some() && hit_at(win, client_point_dip(lp, win.scale)).is_none()) == Some(true) {
        close_menu();
        return;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetCapture(window) };
    let _ = set(|win| {
        win.last_input_was_a_key = false;
        win.press = hit_at(win, client_point_dip(lp, win.scale));
        if let Some(pressed) = win.press.filter(|pressed| !matches!(pressed, Ctl::Item(_))) {
            win.focus = Some(pressed.keyboard_stop());
        }
    });
    repaint();
}

fn on_mouse_move(window: HWND, lp: LPARAM) {
    let hover_changed = set(|win| {
        let hover = hit_at(win, client_point_dip(lp, win.scale));
        std::mem::replace(&mut win.hover, hover) != hover
    }) == Some(true);
    if !hover_changed {
        return;
    }
    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = TrackMouseEvent(&mut track); }
    layout();
}

fn on_release(lp: LPARAM) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { let _ = ReleaseCapture(); }
    let click = set(|win| {
        let pressed = win.press.take();
        let released = hit_at(win, client_point_dip(lp, win.scale));
        (pressed.is_some() && pressed == released).then_some(pressed).flatten()
    })
    .flatten();
    if let Some(ctl) = click {
        act(ctl);
    }
    repaint();
}

fn on_size(wp: WPARAM, lp: LPARAM) {
    if wp.0 as u32 != SIZE_MINIMIZED
        && set(|win| {
            win.client_w = (lp.0 & 0xFFFF) as f32 / win.scale;
            win.client_h = ((lp.0 >> 16) & 0xFFFF) as f32 / win.scale;
            win.menu = None;
        })
        .is_some()
    {
        layout();
    }
}

fn end_recording_and_close_the_menu_on_losing_focus() {
    if is_recording() {
        stop_recording();
    }
    if menu_is_open() {
        close_menu();
    }
}

fn on_activate(wp: WPARAM) {
    if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
        end_recording_and_close_the_menu_on_losing_focus();
    }
    refresh();
}

fn on_destroy(window: HWND) {
    crate::keys::record(window, false);
    stop_growing(window);
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { let _ = UiaReturnRawElementProvider(window, WPARAM(0), LPARAM(0), None); }
    drop(FIRST.with_borrow_mut(Option::take));
}

fn follow_the_dpi(window: HWND, dpi: usize, suggested: RECT) {
    let scale = dpi as f32 / 96.0;
    let client_h = set(|win| {
        win.scale = scale;
        win.fonts = Fonts::new(scale);
        win.client_h
    })
    .unwrap_or(SHORT_CLIENT_H);
    let (outer_w, outer_h) = outer_size_for_client(window, CLIENT_W, client_h);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetWindowPos(window, None, suggested.left, suggested.top, outer_w, outer_h, SWP_NOZORDER | SWP_NOACTIVATE); }
    layout();
}

fn follow_the_theme(window: HWND) {
    crate::ui::refresh();
    let theme = theme();
    if set(|win| std::mem::replace(&mut win.theme, theme) != theme) == Some(true) {
        dark_title(window, &theme);
        layout();
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(window: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::uia::let_go_when_gone(window, msg, wp);
    match msg {
        WM_PAINT => paint(window),
        WM_ERASEBKGND => return LRESULT(1),
        WM_KEYDOWN => keyboard::on_key(window, VIRTUAL_KEY(wp.0 as u16)),
        WM_TIMER if wp.0 == GROW_TIMER => grow_tick(window),
        WM_MOUSEWHEEL => on_wheel(wp),
        WM_LBUTTONDOWN => on_press(window, lp),
        WM_MOUSEMOVE => on_mouse_move(window, lp),
        WM_MOUSELEAVE => {
            let _ = set(|win| win.hover = None);
            layout();
        }
        WM_LBUTTONUP => on_release(lp),
        WM_SIZE => on_size(wp, lp),
        WM_ACTIVATE => on_activate(wp),
        WM_GETOBJECT => match get(|win| win.tree.clone()) {
            Some(tree) => return uia::answer_tree(window, wp, lp, &tree),
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            None => return unsafe { DefWindowProcW(window, msg, wp, lp) },
        },
        WM_DESTROY => on_destroy(window),
        WM_DPICHANGED => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
            let suggested = unsafe { *(lp.0 as *const RECT) };
            follow_the_dpi(window, wp.0 & 0xFFFF, suggested);
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(window);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            return unsafe { DefWindowProcW(window, msg, wp, lp) };
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(window, msg, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests;
