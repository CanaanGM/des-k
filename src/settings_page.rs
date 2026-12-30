use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Gdi::*, GdiPlus::DashStyleDash},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::*,
        Controls::{EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETSEL, WM_MOUSELEAVE},
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, w};

use crate::controls::{self, Screen, Style, Tone, widgets::Cards};
use crate::settings::{self, Action, Combo, Motion, Owner, Pick, Settings, edit::Edit, parse::Problem};
use crate::setup::{self, GaveBack, Row as PadRow, State as PadState, Wrote};
use crate::ui::{self, Theme, canvas::{Bx, Canvas, buffered}, color::{mix, op}, dark_title, fonts::{F, Fonts}, theme};
use crate::uia::{self, Node, Tree};

mod cards;
mod choosers;
mod edit_box;
mod input;
pub(crate) mod menu;
mod picker;
pub(crate) mod recording;
pub(crate) mod rows;

use cards::attention::WORDS;
use cards::colors::Hex;
use cards::names::NameRow;
use cards::place::{SIZE, SPOT, screen_picture::{CornerDrag, ScreenPicture}};
use cards::wallpaper::{pictures_in_slideshow_folder, ask_for_untried_previews_and_paint_once_ready};
use cards::{NoteSpec, hand_edit_line};
use edit_box::{make_box, place_box};
use input::wndproc;
use menu::Menu;
use picker::draw::{Fit, pick_fit};
use picker::{ColorPick, Ease, Geo, How, must_close_quietly, pick_close, windows_words};
use recording::{Prompt, Rec};
use rows::{Card, SECTIONS, Section, file_value, find_row, plain_title, section_of_problem_key};

const CLASS: PCWSTR = w!("des-k-settings");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_THICKFRAME.0 | WS_CLIPCHILDREN.0);
const WHO: &str = "des-k settings";

const CLIENT_W: f32 = 1040.0;
const CLIENT_H: f32 = 648.0;
const CLIENT_MIN_H: f32 = 528.0;
const SIDE_LIST_W: f32 = 240.0;
const COLUMN_X: f32 = 248.0;
const COLUMN_PAD_RIGHT: f32 = 32.0;
const COLUMN_MAX_W: f32 = 1000.0;
const ROW_LEAST_HEIGHT: f32 = 52.0;

const IN_SIDE_LIST: u8 = 0;
const IN_COLUMN: u8 = 1;
const IN_BANNERS: u8 = 2;
const IN_OPEN_MENU: u8 = 3;
const BETWEEN_MENU_LINES: usize = usize::MAX;

const I_NOTES: &str = "\u{E7BA}";
const I_WARN: &str = "\u{E7BA}";
const I_INFO: &str = "\u{E946}";
const I_OK: &str = "\u{E73E}";
const I_KEY: &str = "\u{E765}";
const I_ADD: &str = "\u{E710}";
const I_X: &str = "\u{E711}";
const I_OUT: &str = "\u{E8A7}";
const I_CHEV: &str = "\u{E70D}";
const I_MORE: &str = "\u{E76C}";
const I_SETUP: &str = "\u{E713}";
const I_APPS: &str = "\u{E71D}";
const I_APP: &str = "\u{E737}";
const I_SCREEN: &str = "\u{E7F4}";
const I_PIC: &str = "\u{EB9F}";
const I_FOLDER: &str = "\u{E8B7}";

pub(crate) static DEFAULTS: LazyLock<Settings> = LazyLock::new(Settings::default);

use settings::{CTRL, SHIFT, WIN};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Link {
    Skip,
    Indicator,
    Overview,
    Workspaces,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pad {
    Windows,
    ReadOn,
    GiveBack,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Side(Option<Section>),
    Welcome,
    WhatsNew,
    Open,
    Toggle(&'static str),
    Minus(&'static str),
    Plus(&'static str),
    Stepper(&'static str),
    Choice(&'static str, usize),
    Pick(&'static str),
    Reset(&'static str),
    Link(Link),
    Tiles(usize),
    WsTile(usize, usize),
    TileAdd(usize),
    TileRemove(usize),
    Forget(usize),
    KeyRow(&'static str),
    Key(&'static str, usize),
    KeyX(&'static str, usize),
    AddKey(&'static str),
    WinSide(&'static str, bool),
    StopRec(&'static str),
    Move(&'static str),
    Cancel(&'static str),
    Picker(usize),
    Item(usize),
    Show,
    Chart,
    Pad(Pad),
    Dismiss,
    DismissEdit,
    Hex(&'static str),
    Words,
    Screens,
    ScreenItem(usize),
    SameAll,
    NameScreens,
    Name(NameRow),
    NameSame(usize),
    WallScreens,
    WallPick(usize),
    WallSame(usize),
    WallTick(usize),
    WallUse(usize),
    AppAdd,
    AppWs(usize),
    AppScreen(usize),
    AppX(usize),
    Picture,
    Corner,
    Spot(usize),
    ShowThere,
    ShowTile(usize, usize),
    Swatch(&'static str),
    Preset(usize),
    Ring,
    Square,
    PickDone,
    PickCancel,
    PickCard,
}

impl Ctl {
    fn key(self) -> Option<&'static str> {
        match self {
            Ctl::Toggle(k) | Ctl::Minus(k) | Ctl::Plus(k) | Ctl::Stepper(k) | Ctl::Choice(k, _) | Ctl::Pick(k) | Ctl::Reset(k) => Some(k),
            Ctl::KeyRow(k) | Ctl::Key(k, _) | Ctl::KeyX(k, _) | Ctl::AddKey(k) | Ctl::WinSide(k, _) | Ctl::StopRec(k) | Ctl::Move(k) | Ctl::Cancel(k) => Some(k),
            Ctl::Hex(k) => Some(k),
            Ctl::Words => Some(WORDS),
            Ctl::Picture | Ctl::Spot(_) => Some(SPOT),
            Ctl::Corner => Some(SIZE),
            _ => None,
        }
    }

    fn keyboard_stop(self) -> Ctl {
        match self {
            Ctl::Minus(k) | Ctl::Plus(k) => Ctl::Stepper(k),
            Ctl::Choice(k, _) => Ctl::Pick(k),
            Ctl::WsTile(r, _) | Ctl::TileAdd(r) | Ctl::TileRemove(r) => Ctl::Tiles(r),
            Ctl::Spot(_) => Ctl::Picture,
            Ctl::Key(k, _) | Ctl::KeyX(k, _) | Ctl::AddKey(k) | Ctl::WinSide(k, _) => Ctl::KeyRow(k),
            c => c,
        }
    }

    fn steps(key: &'static str) -> (Option<Ctl>, Ctl, Ctl) {
        (Some(Ctl::Stepper(key)), Ctl::Minus(key), Ctl::Plus(key))
    }

    fn in_side_list(self) -> bool {
        matches!(self, Ctl::Side(_) | Ctl::Welcome | Ctl::WhatsNew | Ctl::Open)
    }
}

impl controls::Id for Ctl {
    fn writes_settings(self) -> bool {
        matches!(
            self,
            Ctl::Toggle(_) | Ctl::Minus(_) | Ctl::Plus(_) | Ctl::Choice(..) | Ctl::Reset(_) | Ctl::WsTile(..) | Ctl::TileAdd(_) | Ctl::TileRemove(_) | Ctl::Forget(_)
                | Ctl::KeyRow(_) | Ctl::Key(..) | Ctl::KeyX(..) | Ctl::AddKey(_) | Ctl::WinSide(..) | Ctl::Move(_) | Ctl::Picker(_) | Ctl::Item(_) | Ctl::Pad(Pad::ReadOn | Pad::GiveBack)
                | Ctl::Hex(_) | Ctl::SameAll | Ctl::Picture | Ctl::Corner | Ctl::Spot(_) | Ctl::ShowTile(..) | Ctl::Swatch(_) | Ctl::Words | Ctl::Name(_) | Ctl::NameSame(_)
                | Ctl::AppAdd | Ctl::AppWs(_) | Ctl::AppScreen(_) | Ctl::AppX(_) | Ctl::WallPick(_) | Ctl::WallSame(_) | Ctl::WallTick(_) | Ctl::WallUse(_)
        )
    }
}

type Hit = controls::Hit<Ctl, u8>;

#[derive(Clone, PartialEq, Default)]
struct Pics {
    screens: Vec<crate::ws::views::ScreenInfo>,
    view: crate::ws::views::View,
    pad: Option<PadState>,
    back: Option<GaveBack>,
    page_device: Option<String>,
    open_apps: Vec<crate::apps::Seen>,
    wall_cant_draw: bool,
    wall_problems: Vec<(String, crate::wallpaper::Problem)>,
    wall_now: BTreeMap<(String, usize), String>,
    wall_folder_counts: Vec<(String, usize)>,
}

fn workspace_view() -> Option<crate::ws::views::View> {
    let set = settings::get();
    let shared_minus = |id: &str| set.follows_shared(id).then(|| set.shared_count.saturating_sub(1).max(2));
    let shared_reset = |id: &str| set.follows_shared(id).then_some(DEFAULTS.shared_count);
    let own_row_x = |id: &str| Some(set.count_for(id).saturating_sub(1).max(2));
    crate::ws::views::view(&[&shared_minus, &shared_reset, &own_row_x])
}

fn page_device(page: Option<HWND>) -> Option<String> {
    let page = page?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let monitor = unsafe { MonitorFromWindow(page, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() }.then(|| String::from_utf16_lossy(&info.szDevice).trim_end_matches('\0').trim_start_matches(r"\\.\").to_string())
}

fn open_apps(view: &crate::ws::views::View) -> Vec<crate::apps::Seen> {
    let left_alone = crate::ws::views::left_alone().into_iter().map(|raw| (raw, String::new(), 0));
    crate::apps::seen(&view.open.iter().cloned().chain(left_alone).collect::<Vec<_>>())
}

fn every_wallpaper_value(s: &Settings) -> impl Iterator<Item = &Pick> {
    s.wallpaper.iter().chain(s.wallpaper_screens.values().flat_map(|a| a.iter().flatten()))
}

fn wall_problems(s: &Settings) -> Vec<(String, crate::wallpaper::Problem)> {
    let mut keys: Vec<String> = every_wallpaper_value(s).map(Pick::key).filter(|f| !f.is_empty()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter().filter_map(|f| Some((f.clone(), crate::wallpaper::problem(&f)?))).collect()
}

fn wall_folder_counts(s: &Settings) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = every_wallpaper_value(s)
        .filter_map(|p| match p {
            Pick::Folder(f) => Some((f.clone(), pictures_in_slideshow_folder(f))),
            _ => None,
        })
        .collect();
    counts.sort();
    counts.dedup();
    counts
}

fn pictures_unless_ws_is_busy(page: Option<HWND>) -> Option<Pics> {
    let view = workspace_view()?;
    let screens = crate::ws::views::screen_info();
    let page_device = page_device(page);
    let open_apps = open_apps(&view);
    let s = settings::get();
    let wall_problems = wall_problems(&s);
    let wall_folder_counts = wall_folder_counts(&s);
    let wall_now = crate::backdrop::current_all();
    Some(Pics { screens, view, pad: Some(setup::state()), back: crate::welcome::gave_back(), page_device, open_apps, wall_cant_draw: crate::backdrop::failed(), wall_problems, wall_now, wall_folder_counts })
}

fn update_pictures(lay_out_even_if_same: bool) {
    let changed = pictures_unless_ws_is_busy(hwnd()).and_then(|new| {
        set(|w| {
            let changed = w.pics != new;
            w.pics = new;
            changed
        })
    });
    if changed == Some(true) || lay_out_even_if_same {
        layout();
    }
}

fn is_minimized(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsIconic(window) }.as_bool()
}

pub fn tick() {
    if let Some(h) = hwnd()
        && !is_minimized(h)
    {
        update_pictures(false);
        ask_for_untried_previews_and_paint_once_ready();
    }
}

fn now_hh_mm() -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

pub fn hand_edit(changes: &[settings::store::Change], _moves: &[String]) {
    if hwnd().is_none() {
        return;
    }
    let at = now_hh_mm();
    let lines: Vec<String> = changes.iter().map(|c| hand_edit_line(c.key, &c.was, &c.now)).collect();
    let note = Some((at, lines));
    let _ = set(|w| match w.pick.as_mut() {
        Some(p) => p.held_edit = note,
        None => w.hand_edit_banner = note,
    });
}

struct Win {
    hwnd: HWND,
    scale: f32,
    theme: Theme,
    fonts: Fonts,
    scroll: f32,
    column_h: f32,
    banners_h: f32,
    section_tops: Vec<(Option<Section>, f32)>,
    card_tops: Vec<(Card, f32)>,
    hits: Vec<Hit>,
    focus: Option<Ctl>,
    last_input_was_a_key: bool,
    hover: Option<Ctl>,
    press: Option<Ctl>,
    thumb_grabbed_at: Option<f32>,
    client_w: f32,
    client_h: f32,
    failed_save: Option<(String, String)>,
    rec: Option<Rec>,
    refused_key: Option<(String, String)>,
    prompt: Option<Prompt>,
    menu: Option<Menu>,
    pics: Pics,
    hand_edit_banner: Option<(String, Vec<String>)>,
    tree: Tree,
    unsaved_hexes: Vec<Hex>,
    own_accent: Option<u32>,
    place_screen: Option<String>,
    chooser: Option<(Ctl, Bx, usize)>,
    custom_drag_percent: Option<(f64, f64)>,
    screen_picture: Option<ScreenPicture>,
    corner_drag: Option<CornerDrag>,
    pick: Option<ColorPick>,
    picker_anchors: Geo,
    picker_scroll: Option<Ease>,
    last_press_px: (i32, i32),
    typed_words: Option<String>,
    names_screen: Option<String>,
    typed_name: Option<String>,
    unsaved_names: Vec<(Option<String>, NameRow, String)>,
    wall_screen: Option<String>,
    wall_files: Vec<String>,
    wall_dirs: Vec<(String, usize)>,
    wall_menu_top: usize,
    wall_still_decoding: bool,
}

fn fresh_win(hwnd: HWND, scale: f32, theme: Theme) -> Win {
    Win {
        hwnd,
        scale,
        theme,
        fonts: Fonts::new(scale),
        scroll: 0.0,
        column_h: 0.0,
        banners_h: 0.0,
        section_tops: vec![],
        card_tops: vec![],
        hits: vec![],
        focus: None,
        last_input_was_a_key: false,
        hover: None,
        press: None,
        thumb_grabbed_at: None,
        client_w: CLIENT_W,
        client_h: CLIENT_H,
        failed_save: None,
        rec: None,
        refused_key: None,
        prompt: None,
        menu: None,
        pics: Pics::default(),
        hand_edit_banner: None,
        tree: Arc::new(Mutex::new(Node::default())),
        unsaved_hexes: vec![],
        own_accent: None,
        place_screen: None,
        chooser: None,
        custom_drag_percent: None,
        screen_picture: None,
        corner_drag: None,
        pick: None,
        picker_anchors: Geo::default(),
        picker_scroll: None,
        last_press_px: (0, 0),
        typed_words: None,
        names_screen: None,
        typed_name: None,
        unsaved_names: vec![],
        wall_screen: None,
        wall_files: vec![],
        wall_dirs: vec![],
        wall_menu_top: 0,
        wall_still_decoding: false,
    }
}

thread_local! {
    static PAGE: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn get<R>(f: impl FnOnce(&Win) -> R) -> Option<R> {
    ui::get(&PAGE, "settings page get", f)
}

fn set<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    ui::set(&PAGE, "settings page set", f)
}

struct Out {
    hits: Vec<Hit>,
    column_h: f32,
    banners_h: f32,
    section_tops: Vec<(Option<Section>, f32)>,
    card_tops: Vec<(Card, f32)>,
    narrator_reads: Vec<(Ctl, Node)>,
    picker_anchors: Geo,
    screen_picture: Option<ScreenPicture>,
}

type P = controls::P<Ctl>;

fn t(s: impl Into<String>) -> P {
    P::T(s.into())
}

fn step_words(v: i64, unit: &str) -> (String, String) {
    match unit {
        rows::MINUTES_IN_WORDS => (rows::minutes(v), String::new()),
        "%" if v == 0 => ("Off".to_string(), String::new()),
        "" | "%" => (v.to_string(), unit.to_string()),
        u => (v.to_string(), format!(" {u}")),
    }
}

struct Ctx<'a, 'f> {
    cx: controls::Ctx<'a, 'f, Ctl, u8>,
    w: &'a Win,
    s: &'a Settings,
    column_w: f32,
    column_top: f32,
    out: Out,
}

impl<'a, 'f> Screen<'a, 'f> for Ctx<'a, 'f> {
    type C = Ctl;
    type E = u8;

    fn cx(&mut self) -> &mut controls::Ctx<'a, 'f, Ctl, u8> {
        &mut self.cx
    }

    fn column(&self) -> (f32, f32) {
        (COLUMN_X, self.column_w)
    }

    fn measured(&mut self, f: impl FnOnce(&mut Self) -> f32) -> f32 {
        let (tops, cards, anchors) = (self.out.section_tops.len(), self.out.card_tops.len(), self.out.picker_anchors.clone());
        let m = self.cx.start_measuring();
        let h = f(self);
        self.cx.stop_measuring(m);
        self.out.section_tops.truncate(tops);
        self.out.card_tops.truncate(cards);
        self.out.picker_anchors = anchors;
        h
    }
}

impl Ctx<'_, '_> {
    fn clicks_open_the_color_picker(&self) -> bool {
        !self.cx.c.t.hc && !self.cx.read_only
    }

    fn draw_column(&mut self) -> f32 {
        let (top, column_w) = (self.column_top, self.column_w);
        let b = self.cx.c.t.b;
        let mut y = top + 9.0;
        self.cx.c.text(COLUMN_X, y, 32.0, "Settings", F::Heading, b.tx);
        y += 36.0;
        y += self.cx.c.para(COLUMN_X, y, column_w, 20.0, &[("Every change saves to settings.toml and works at once. Restore waits for des-k's next start.", F::Body, b.tx2)]);
        let problems = settings::store::problems();
        let notes: Vec<&Problem> = problems.iter().filter(|p| section_of_problem_key(&p.key).is_none()).collect();
        if !notes.is_empty() {
            y += 32.0;
            y += self.heading(None, y);
            for p in notes {
                let n = NoteSpec { tone: Tone::Warn, icon: I_WARN, title: plain_title(p, self.s), lines: vec![P::Mono(p.message.clone())], buttons: vec![(Ctl::Open, "Open settings.toml")], group: IN_COLUMN };
                y += self.cx.note(COLUMN_X, y, column_w, &n) + 8.0;
            }
        }
        for sec in SECTIONS {
            y += 32.0;
            y += self.section(sec, y);
        }
        y + 32.0 - top
    }

    fn draw_cut_edges(&mut self, visible_h: f32) {
        let w = self.w;
        let line = op(self.cx.c.t.b.line);
        if w.scroll > 0.5 {
            self.cx.c.rule(SIDE_LIST_W - 1.0, self.out.banners_h, w.client_w - SIDE_LIST_W + 1.0, line);
        }
        if w.scroll < self.out.column_h - visible_h - 1.0 {
            self.cx.c.rule(SIDE_LIST_W - 1.0, w.client_h - 1.0, w.client_w - SIDE_LIST_W + 1.0, line);
        }
    }

    fn draw_scroll_thumb(&mut self, visible_h: f32) {
        let w = self.w;
        let b = self.cx.c.t.b;
        if let Some((top, h)) = scroll_thumb(w.scroll, self.out.column_h, visible_h, self.out.banners_h) {
            self.cx.c.fill_rr((w.client_w - 6.0, top, 2.0, h), 1.0, op(if w.thumb_grabbed_at.is_some() { b.tx2 } else { b.tx3 }));
        }
    }
}

fn side_item_in_view(scroll: f32, column_h: f32, visible_h: f32, tops: &[(Option<Section>, f32)]) -> Option<Option<Section>> {
    if scroll >= column_h - visible_h - 1.0 {
        return tops.last().map(|(s, _)| *s);
    }
    let pos = scroll + 60.0;
    tops.iter().take_while(|(_, top)| *top <= pos).last().or(tops.first()).map(|(s, _)| *s)
}

fn scroll_thumb(scroll: f32, column_h: f32, visible_h: f32, top: f32) -> Option<(f32, f32)> {
    (column_h > visible_h + 12.0).then(|| {
        let h = ((visible_h - 8.0) * visible_h / column_h).max(24.0);
        (top + 4.0 + (visible_h - 8.0 - h) * scroll / (column_h - visible_h).max(1.0), h)
    })
}

fn topmost_layer_first(hits: &mut [Hit]) {
    hits.sort_by_key(|h| std::cmp::Reverse(h.group));
}

fn compose(c: &mut Canvas, w: &Win) -> Out {
    let s = settings::get();
    let column_w = (w.client_w - COLUMN_X - COLUMN_PAD_RIGHT).min(COLUMN_MAX_W);
    let cx = controls::Ctx { c, hits: vec![], narrator_reads: vec![], read_only: settings::store::parse_error().is_some(), focus: w.focus, hover: w.hover, last_input_was_a_key: w.last_input_was_a_key, group: IN_COLUMN, style: Style::Settings };
    let mut x = Ctx { cx, w, s: &s, column_w, column_top: 0.0, out: Out { hits: vec![], column_h: 0.0, banners_h: 0.0, section_tops: vec![], card_tops: vec![], narrator_reads: vec![], picker_anchors: Geo::default(), screen_picture: None } };
    let banners_h = x.measured(|c| c.banners());
    x.out.banners_h = banners_h;
    x.column_top = banners_h - w.scroll;
    x.out.column_h = x.draw_column();
    x.banners();
    let visible_h = w.client_h - banners_h;
    x.draw_cut_edges(visible_h);
    x.side();
    x.draw_scroll_thumb(visible_h);
    x.menu();
    x.screens_menu();
    x.pick_card();
    topmost_layer_first(&mut x.cx.hits);
    Out { hits: x.cx.hits, narrator_reads: x.cx.narrator_reads, ..x.out }
}

fn hwnd() -> Option<HWND> {
    get(|w| w.hwnd)
}

pub fn owns(window: HWND) -> bool {
    hwnd() == Some(window)
}

fn painted_theme(w: &Win) -> Theme {
    w.pick.as_ref().and_then(|p| p.preview).unwrap_or(w.theme)
}

fn repaint() {
    if let Some(h) = hwnd() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(h), None, false); }
    }
}

fn layout() {
    lay();
    match pick_fit() {
        Some(Fit::Placed) => lay(),
        Some(Fit::Gone) => return pick_close(How::Quiet),
        _ => {}
    }
    place_box();
    repaint();
}

fn lay() {
    for _ in 0..2 {
        let Some(out) = get(compose_now) else { return };
        let moved = set(|w| take_layout(w, out));
        if moved != Some(true) {
            break;
        }
    }
}

fn compose_now(w: &Win) -> Out {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { GetDC(Some(w.hwnd)) };
    let out = compose(&mut Canvas::new(dc, false, w.scale, painted_theme(w), &w.fonts), w);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(Some(w.hwnd), dc) };
    out
}

fn take_layout(w: &mut Win, out: Out) -> bool {
    let max = (out.column_h - (w.client_h - out.banners_h)).max(0.0);
    let scroll = w.scroll.clamp(0.0, max);
    let moved = scroll != w.scroll;
    w.scroll = scroll;
    w.column_h = out.column_h;
    w.banners_h = out.banners_h;
    w.section_tops = out.section_tops;
    w.card_tops = out.card_tops;
    w.hits = out.hits;
    w.picker_anchors = out.picker_anchors;
    w.screen_picture = out.screen_picture;
    if let Some(f) = w.focus
        && !w.hits.iter().any(|h| h.ctl.keyboard_stop() == f)
    {
        w.focus = focus_after_its_stop_went(f, &w.hits);
    }
    let root = narrator_tree(w, out.narrator_reads);
    if let Ok(mut t) = w.tree.lock() {
        *t = root;
    }
    moved
}

fn focus_after_its_stop_went(gone: Ctl, hits: &[Hit]) -> Option<Ctl> {
    match gone {
        Ctl::NameSame(k) => Some(Ctl::Name(NameRow::Ws(k))).filter(|c| hits.iter().any(|h| h.ctl == *c)),
        Ctl::WallUse(k) => Some(Ctl::WallPick(k)).filter(|c| hits.iter().any(|h| h.ctl == *c)),
        _ => gone.key().and_then(|k| hits.iter().find(|h| h.ctl.key() == Some(k) && h.ctl.keyboard_stop() != Ctl::Reset(k)).map(|h| h.ctl.keyboard_stop())),
    }
}

fn narrator_tree(w: &Win, reads: Vec<(Ctl, Node)>) -> Node {
    let s = w.scale;
    let px = |b: Bx| RECT { left: (b.0 * s) as i32, top: (b.1 * s) as i32, right: ((b.0 + b.2) * s) as i32, bottom: ((b.1 + b.3) * s) as i32 };
    let kids: Vec<Node> = reads
        .into_iter()
        .map(|(ctl, mut n)| {
            let bx = w.hits.iter().filter(|h| h.ctl.keyboard_stop() == ctl).map(|h| h.at).reduce(|a, b| {
                let (l, t) = (a.0.min(b.0), a.1.min(b.1));
                (l, t, (a.0 + a.2).max(b.0 + b.2) - l, (a.1 + a.3).max(b.1 + b.3) - t)
            });
            n.rect = bx.map(px).unwrap_or(n.rect);
            n.focused = w.focus == Some(ctl) && n.focusable;
            n
        })
        .collect();
    Node { role: UIA_PaneControlTypeId, name: WHO.into(), rect: px((0.0, 0.0, w.client_w, w.client_h)), kids, ..Node::default() }
}

pub fn refresh() {
    if hwnd().is_some() {
        if get(must_close_quietly) == Some(true) {
            pick_close(How::Quiet);
        }
        update_pictures(true);
    }
}

fn scroll_to(y: f32) {
    let _ = set(|w| w.scroll = y);
    layout();
}

fn scroll_by(dy: f32) {
    if let Some(y) = get(|w| w.scroll + dy) {
        scroll_to(y);
    }
}

fn scroll_focus_into_view() {
    let dy = get(|w| {
        let h = w.hits.iter().filter(|h| Some(h.ctl.keyboard_stop()) == w.focus && h.group == IN_COLUMN).map(|h| h.at).next()?;
        let (top, bottom) = (h.1 - 12.0, h.1 + h.3 + 12.0);
        if top < w.banners_h {
            Some(top - w.banners_h)
        } else if bottom > w.client_h {
            Some(bottom - w.client_h)
        } else {
            None
        }
    })
    .flatten();
    match dy {
        Some(dy) => scroll_by(dy),
        None => layout(),
    }
    if let Some((h, tree)) = get(|w| (w.hwnd, w.tree.clone())) {
        uia::focus_moved(h, &tree, WHO);
    }
}

fn jump(sec: Option<Section>) {
    if let Some(top) = get(|w| w.section_tops.iter().find(|(s, _)| *s == sec).map(|(_, t)| *t)).flatten() {
        scroll_to(top - 8.0);
    }
}

fn jump_card(card: Card) {
    if let Some(top) = get(|w| w.card_tops.iter().find(|(c, _)| *c == card).map(|(_, t)| *t)).flatten() {
        scroll_to(top - 8.0);
    }
}

fn assert_the_color_picker_is_closed() {
    debug_assert!(get(|w| w.pick.is_none()) != Some(false), "the page wrote while the color picker was open");
}

fn save(key: &'static str, v: i64) {
    assert_the_color_picker_is_closed();
    let Some(row) = find_row(key) else { return };
    match settings::edit::write(Edit::Value(key, file_value(row, v))) {
        Ok(()) => {
            let _ = set(|w| w.failed_save = None);
            refresh();
        }
        Err(why) => show_failed_save(row.title, why),
    }
}

fn show_failed_save(what: &str, why: String) {
    assert_the_color_picker_is_closed();
    let said = windows_words(&why);
    let _ = set(|w| w.failed_save = Some((what.to_string(), said)));
    refresh();
}

fn commit(edit: Edit, title: &str) {
    let _ = wrote(edit, title);
}

fn wrote(edit: Edit, title: &str) -> bool {
    assert_the_color_picker_is_closed();
    match settings::edit::write(edit) {
        Ok(()) => {
            let _ = set(|w| w.failed_save = None);
            refresh();
            true
        }
        Err(why) => {
            show_failed_save(title, why);
            false
        }
    }
}

pub fn open(section: Option<Section>) {
    open_at(section, None);
}

fn bring_to_front(window: HWND) {
    if is_minimized(window) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { ShowWindow(window, SW_RESTORE) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(window) };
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

pub fn open_at(section: Option<Section>, card: Option<Card>) {
    let go = || match card {
        Some(c) => jump_card(c),
        None if section.is_some() => jump(section),
        None => {}
    };
    if let Some(h) = hwnd() {
        bring_to_front(h);
        go();
        return;
    }
    ui::canvas::gdiplus();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else { return };
    let program: HINSTANCE = module.into();
    register_class(program);
    let (screen_under_mouse, _) = crate::ws::switch::under_mouse();
    let (work, _) = work_and_screen_rects(screen_under_mouse);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let h = match unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!("des-k settings"), STYLE, work.left, work.top, 100, 100, None, None, Some(program), None) } {
        Ok(h) => h,
        Err(e) => return warn!("settings page: no window: {e}"),
    };
    set_icon(h);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let scale = unsafe { GetDpiForWindow(h) } as f32 / 96.0;
    let t = theme();
    dark_title(h, &t);
    crate::ui::transitions(h, false);
    PAGE.set(Some(fresh_win(h, scale, t)));
    make_box(h, program);
    let (ww, wh) = outer_size_for_client(h, CLIENT_W, CLIENT_H);
    let fits_the_work_area = wh.min(work.bottom - work.top);
    let (x, y) = ((work.left + work.right - ww) / 2, ((work.top + work.bottom - fits_the_work_area) / 2).max(work.top));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(h, None, x, y, ww, fits_the_work_area, SWP_NOZORDER | SWP_NOACTIVATE) };
    update_pictures(true);
    go();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetForegroundWindow(h);
    }
}

fn outer_size_for_client(h: HWND, client_w: f32, client_h: f32) -> (i32, i32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let dpi = unsafe { GetDpiForWindow(h) };
    let s = dpi as f32 / 96.0;
    let mut r = RECT { left: 0, top: 0, right: (client_w * s).round() as i32, bottom: (client_h * s).round() as i32 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), dpi) };
    (r.right - r.left, r.bottom - r.top)
}

fn work_and_screen_rects(monitor: HMONITOR) -> (RECT, RECT) {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    (info.rcWork, info.rcMonitor)
}

#[cfg(test)]
pub(crate) mod tests;
