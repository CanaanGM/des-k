use std::cell::{Cell, RefCell};
use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};
use windows::core::w;

use crate::settings::{self, Pos, Spot, Style};
use crate::ui::{self, Theme, canvas::Canvas, color::{mix, op}, fonts::F};

pub const CLASS: windows::core::PCWSTR = w!("des-k-indicator");
pub const WM_DISPLAY_CHANGED: u32 = WM_APP + 1;
pub const WM_ATTENTION: u32 = WM_APP + 16;
const HSHELL_FLASH: usize = (HSHELL_REDRAW | HSHELL_HIGHBIT) as usize;

const FADE_TIMER: usize = 1;
const FADE_STEP_MS: u32 = 16;
const A_CARD_WITH_A_LINE_STAYS_MS: u32 = 1500;
const A_NOTE_STAYS_MS: u32 = 3000;
const THE_PAUSED_NOTE_STAYS_MS: u32 = 6000;

const NEVER_FOCUSED_NEVER_CLICKED: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0);

#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub active: usize,
    pub count: usize,
    pub screen: Option<String>,
    pub screen_id: String,
    pub lines: Vec<Line>,
    pub wants: Vec<usize>,
    pub names: Vec<String>,
}

impl Card {
    pub fn new(active: usize, count: usize, screen: Option<String>) -> Card {
        Card { active, count, screen, screen_id: String::new(), lines: vec![], wants: vec![], names: vec![] }
    }

    pub fn with(mut self, line: Line) -> Card {
        self.lines.push(line);
        self
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    Sent { to: usize, unpinned: bool },
    SentBack,
    Already,
    Pinned,
    Unpinned,
    NoWorkspace { n: usize },
    ScreenGone { name: String, moved: usize, to: Option<String> },
    ScreenBack { name: String, moved: usize, left: usize, here: bool },
    Wants { text: String, ws: usize },
    Opened { app: String, to: usize },
    NotSaved,
    Followed { app: String },
    Paused,
    LeftAlone { app: String },
}

impl Line {
    fn stays_like_a_note(&self) -> bool {
        matches!(self, Line::ScreenGone { .. } | Line::ScreenBack { .. } | Line::Wants { .. } | Line::NotSaved)
    }

    fn shows_when_off(&self) -> bool {
        matches!(self, Line::Wants { .. } | Line::Paused)
    }
}

struct Shown {
    card: Card,
    style: Style,
    scale: f32,
    theme: Theme,
}

thread_local! {
    static INDICATOR_WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    static NARRATOR_TEXT: RefCell<String> = const { RefCell::new(String::new()) };
    static ALPHA: Cell<u8> = const { Cell::new(0) };
    static ALPHA_LOST_PER_TICK: Cell<u8> = const { Cell::new(255) };
    static SHELLHOOK_MESSAGE: Cell<u32> = const { Cell::new(0) };
}

const LONGEST_APP_NAME: usize = 40;

fn came_forward(app: &str) -> String {
    let app = app.trim();
    if app.is_empty() {
        return "A window came forward".into();
    }
    let mut name: String = app.chars().take(LONGEST_APP_NAME).collect();
    if app.chars().count() > LONGEST_APP_NAME {
        name.push('…');
    }
    format!("{name} came forward")
}

fn count_of_windows(n: usize) -> String {
    if n == 1 { "1 window".into() } else { format!("{n} windows") }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ink {
    Plain,
    Warn,
    Accent,
}

struct Words {
    icon: char,
    ink: Ink,
    title: String,
    chip: Option<usize>,
    sub: String,
    sub_chip: Option<usize>,
}

fn words(card: &Card, line: &Line, named: bool) -> Words {
    let on = card.active + 1;
    let plain = |icon: char, title: String, sub: String| Words { icon, ink: Ink::Plain, title, chip: None, sub, sub_chip: None };
    match line {
        Line::Sent { to, unpinned } => Words {
            icon: '\u{E724}',
            ink: Ink::Plain,
            title: "Window sent to ".into(),
            chip: Some(*to),
            sub: if *unpinned { format!("Unpinned, you stay on {on}") } else { format!("You stay on {on}") },
            sub_chip: None,
        },
        Line::SentBack => plain('\u{E7A7}', format!("Window back on {on}"), String::new()),
        Line::Already => plain('\u{E73E}', format!("Window already on {on}"), String::new()),
        Line::Pinned => plain('\u{E718}', "Pinned".into(), "On every workspace of this screen".into()),
        Line::Unpinned => plain('\u{E77A}', "Unpinned".into(), format!("Only on {on} now")),
        Line::NoWorkspace { n } => plain('\u{E711}', format!("No workspace {n}"), format!("You have {}", card.count)),
        Line::ScreenGone { name, moved, to } => {
            let sub = match to {
                Some(to) => format!("{} moved to {to}", count_of_windows(*moved)),
                None => format!("{} moved here", count_of_windows(*moved)),
            };
            plain('\u{E7F4}', format!("{name} unplugged"), sub)
        }
        Line::ScreenBack { name, moved, left, here } => {
            let title = if *here && named { "Back".to_string() } else { format!("{name} is back") };
            let sub = match (moved, left) {
                (0, l) if *l > 0 => format!("{} could not be moved", count_of_windows(*l)),
                (m, 0) => format!("{} returned", count_of_windows(*m)),
                (m, l) => format!("{} returned, {l} could not be moved", count_of_windows(*m)),
            };
            let ink = if *left > 0 { Ink::Warn } else { Ink::Plain };
            Words { icon: if *left > 0 { '\u{E7BA}' } else { '\u{E7F4}' }, ink, title, chip: None, sub, sub_chip: None }
        }
        Line::Wants { text, ws } => Words { icon: '\u{EA8F}', ink: Ink::Accent, title: text.clone(), chip: None, sub: "On workspace ".into(), sub_chip: Some(*ws) },
        Line::Opened { app, to } => Words {
            icon: '\u{E8A7}',
            ink: Ink::Plain,
            title: format!("{app} opened on "),
            chip: Some(*to),
            sub: format!("You stay on {on}"),
            sub_chip: None,
        },
        Line::NotSaved => Words { icon: '\u{E7BA}', ink: Ink::Warn, title: "Layout can't be saved".into(), chip: None, sub: "Nothing hidden".into(), sub_chip: None },
        Line::Followed { app } => plain('\u{E8AB}', came_forward(app), String::new()),
        Line::Paused => Words { icon: '\u{E769}', ink: Ink::Accent, title: "des-k is paused".into(), chip: None, sub: "Resume from the tray icon".into(), sub_chip: None },
        Line::LeftAlone { app } => plain('\u{E946}', format!("des-k leaves {app} alone"), String::new()),
    }
}

fn spoken(card: &Card, style: Style) -> String {
    let named = style == Style::Card && card.screen.is_some();
    let ws_name = |ws: usize| card.names.get(ws).filter(|n| style == Style::Card && !n.is_empty()).map_or(String::new(), |n| format!(", {n}"));
    let chip = |c: Option<usize>| c.map_or(String::new(), |n| format!("{}{}", n + 1, ws_name(n)));
    let mut text = format!("Workspace {} of {}{}", card.active + 1, card.count, ws_name(card.active));
    if let (true, Some(name)) = (named, &card.screen) {
        text += &format!(", {name}");
    }
    for line in &card.lines {
        let w = words(card, line, named);
        text += &format!(", {}{}", w.title, chip(w.chip));
        if !w.sub.is_empty() {
            text += &format!(", {}{}", w.sub, chip(w.sub_chip));
        }
    }
    text
}

const PADDING: f32 = 8.0;
const EXTRA_RIGHT_PADDING: f32 = 12.0;
const BLOCK: f32 = 60.0;
const BLOCK_TO_SIDE: f32 = 14.0;
const MAX_WIDTH: f32 = 380.0;
const MARK_DOT: f32 = 5.0;
const MARK_BELOW_BARS_TOP: f32 = 14.0;
const MARK_BELOW_DOTS_TOP: f32 = 13.0;
const CHIP_GAP: f32 = 6.0;
const ROUNDING_SLACK: f32 = 0.01;

fn chip_w(c: &Canvas, n: usize) -> f32 {
    (c.width(&(n + 1).to_string(), F::Bold) + 10.0).max(20.0)
}

fn chip(c: &Canvas, x: f32, y: f32, n: usize) {
    let t = &c.t.b;
    let (color, w) = (t.ws[n % 9], chip_w(c, n));
    let edge = (t.ws_edge > 0.0).then(|| mix(color, 0, t.ws_edge));
    c.boxed((x, y, w, 18.0), 4.0, color, edge);
    let digits = (n + 1).to_string();
    c.text(x + (w - c.width(&digits, F::Bold)) / 2.0, y, 18.0, &digits, F::Bold, t.on_ws[n % 9]);
}

fn chip_x(c: &Canvas, words: &str, f: F) -> f32 {
    c.width(words.trim_end(), f) + CHIP_GAP
}

fn chip_name(names: &[String], n: usize) -> &str {
    names.get(n).map_or("", String::as_str)
}

fn chipped(c: &Canvas, words: &str, f: F, n: usize, names: &[String]) -> f32 {
    let name = chip_name(names, n);
    chip_x(c, words, f) + chip_w(c, n) + if name.is_empty() { 0.0 } else { CHIP_GAP + c.width(name, f) }
}

fn natural(c: &Canvas, w: &Words, names: &[String]) -> f32 {
    let title = w.chip.map_or_else(|| c.width(&w.title, F::Bold), |n| chipped(c, &w.title, F::Bold, n, names));
    title.max(w.sub_chip.map_or_else(|| c.width(&w.sub, F::Small), |n| chipped(c, &w.sub, F::Small, n, names)))
}

#[allow(clippy::too_many_arguments)]
fn chip_and_name(c: &Canvas, text_x: f32, top: f32, h: f32, text_w: f32, words: &str, f: F, n: usize, names: &[String]) {
    let x = text_x + chip_x(c, words, f);
    chip(c, x, top + (h - 18.0) / 2.0, n);
    let name = line_name(c, text_w, words, f, n, names);
    if !name.is_empty() {
        c.text(x + chip_w(c, n) + CHIP_GAP, top, h, &name, f, c.t.b.tx);
    }
}

fn line_name(c: &Canvas, text_w: f32, words: &str, f: F, n: usize, names: &[String]) -> String {
    let room = text_w - chip_x(c, words, f) - chip_w(c, n) - CHIP_GAP + ROUNDING_SLACK;
    c.fit_name(chip_name(names, n), f, room)
}

fn wants_mark(c: &Canvas, card: &Card, i: usize, center_x: f32, top: f32) {
    if card.wants.contains(&i) {
        c.fill_rr((center_x - MARK_DOT / 2.0, top, MARK_DOT, MARK_DOT), MARK_DOT / 2.0, op(c.t.b.acc));
    }
}

#[allow(clippy::too_many_arguments)]
fn lines(c: &Canvas, x: f32, y: f32, icon_w: f32, gap: f32, text_w: f32, all: &[Words], names: &[String]) -> f32 {
    let t = &c.t.b;
    let mut h = 0.0;
    for (i, w) in all.iter().enumerate() {
        if i > 0 {
            h += 8.0;
        }
        let (top, text_x) = (y + h, x + icon_w + gap);
        let glyph = w.icon.to_string();
        let ink = match w.ink {
            Ink::Plain => t.tx2,
            Ink::Warn => t.warn,
            Ink::Accent => t.acc,
        };
        c.text(x + (icon_w - c.width(&glyph, F::Icon)) / 2.0, top, 20.0, &glyph, F::Icon, ink);
        let title_h = match w.chip {
            Some(n) => {
                c.text(text_x, top, 20.0, &w.title, F::Bold, t.tx);
                chip_and_name(c, text_x, top, 20.0, text_w, &w.title, F::Bold, n, names);
                20.0
            }
            None => c.para(text_x, top, text_w, 20.0, &[(&w.title, F::Bold, t.tx)]),
        };
        let sub_h = match w.sub_chip {
            _ if w.sub.is_empty() => 0.0,
            Some(n) => {
                c.text(text_x, top + title_h + 2.0, 16.0, &w.sub, F::Small, t.tx2);
                chip_and_name(c, text_x, top + title_h + 2.0, 16.0, text_w, &w.sub, F::Small, n, names);
                20.0
            }
            None => c.para(text_x, top + title_h, text_w, 16.0, &[(&w.sub, F::Small, t.tx2)]),
        };
        h += (title_h + sub_h).max(20.0);
    }
    h
}

fn bar_or_dot(c: &Canvas, at: (f32, f32, f32, f32), r: f32, i: usize, lit: bool, sent_here: bool) {
    let t = &c.t.b;
    let color = if lit { t.ws[i % 9] } else { t.bar_unlit };
    let edge = (lit && t.bar_edge > 0.0).then(|| mix(color, 0, t.bar_edge));
    c.boxed(at, r, color, edge);
    if sent_here {
        let (x, y, w, h) = at;
        c.stroke_rr((x - 1.5, y - 1.5, w + 3.0, h + 3.0), r + 1.5, 1.0, op(t.tx2));
    }
}

struct Lit {
    active: usize,
    pinned: bool,
    sent_to: Option<usize>,
}

impl Lit {
    fn of(card: &Card) -> Lit {
        let sent_to = card.lines.iter().find_map(|l| match l {
            Line::Sent { to, .. } | Line::Opened { to, .. } => Some(*to),
            _ => None,
        });
        Lit { active: card.active, pinned: card.lines.contains(&Line::Pinned), sent_to }
    }

    fn lit(&self, i: usize) -> bool {
        i == self.active || self.pinned || self.sent_to == Some(i)
    }
}

struct Side<'a> {
    title: Option<&'a str>,
    title_is_ws_name: bool,
    screen_line: Option<&'a str>,
    marked: bool,
    text_w: f32,
}

fn draw_block_name_and_bars(c: &Canvas, x: f32, y: f32, card: &Card, lit: &Lit, side: &Side) {
    let t = &c.t.b;
    let color = t.ws[card.active % 9];
    let ring = (t.ws_edge > 0.0).then(|| mix(color, 0, t.ws_edge));
    c.boxed((x + PADDING, y + PADDING, BLOCK, BLOCK), 4.0, color, ring);
    let digits = (card.active + 1).to_string();
    c.text(x + PADDING + (BLOCK - c.width(&digits, F::Number)) / 2.0, y + PADDING, BLOCK, &digits, F::Number, t.on_ws[card.active % 9]);
    let side_x = x + PADDING + BLOCK + BLOCK_TO_SIDE;
    let under_title = if side.screen_line.is_none() { 10.0 } else if side.marked { 4.0 } else { 6.0 };
    let side_h = side.title.map_or(0.0, |_| 20.0 + side.screen_line.map_or(0.0, |_| 16.0) + under_title) + 12.0 + if side.marked { MARK_BELOW_BARS_TOP + MARK_DOT - 12.0 } else { 0.0 };
    let mut row = y + PADDING + (BLOCK - side_h) / 2.0;
    if let Some(title) = side.title {
        let shown = if side.title_is_ws_name { c.fit_name(title, F::Bold, side.text_w) } else { c.fit(title, F::Bold, side.text_w) };
        c.text(side_x, row, 20.0, &shown, F::Bold, t.tx);
        row += 20.0;
        if let Some(screen) = side.screen_line {
            c.text(side_x, row, 16.0, &c.fit(screen, F::Small, side.text_w), F::Small, t.tx2);
            row += 16.0;
        }
        row += under_title;
    }
    let mut bar_x = side_x;
    for i in 0..card.count {
        let (bar_w, bar_h) = if i == card.active { (28.0, 8.0) } else if lit.lit(i) { (14.0, 6.0) } else { (14.0, 4.0) };
        bar_or_dot(c, (bar_x, row + (12.0 - bar_h) / 2.0, bar_w, bar_h), bar_h / 2.0, i, lit.lit(i), lit.sent_to == Some(i));
        wants_mark(c, card, i, bar_x + bar_w / 2.0, row + MARK_BELOW_BARS_TOP);
        bar_x += bar_w + 6.0;
    }
}

fn draw_dots(c: &Canvas, x: f32, y: f32, card: &Card, lit: &Lit) {
    let mut dot_x = x;
    for i in 0..card.count {
        let dot_w = if i == card.active { 24.0 } else { 8.0 };
        bar_or_dot(c, (dot_x, y, dot_w, 8.0), 4.0, i, lit.lit(i), lit.sent_to == Some(i));
        wants_mark(c, card, i, dot_x + dot_w / 2.0, y + MARK_BELOW_DOTS_TOP);
        dot_x += dot_w + 8.0;
    }
}

fn draw(c: &Canvas, x: f32, y: f32, style: Style, card: &Card, edge: bool) -> (f32, f32) {
    let t = &c.t.b;
    let named = style == Style::Card && card.screen.is_some();
    let all: Vec<Words> = card.lines.iter().map(|l| words(card, l, named)).collect();
    let lit = Lit::of(card);
    let names: &[String] = if style == Style::Card { &card.names } else { &[] };
    let text_natural_w = all.iter().map(|w| natural(c, w, names)).fold(0.0, f32::max);
    let ws_name = chip_name(names, card.active);
    let screen = card.screen.as_deref().filter(|_| named);
    let title = Some(ws_name).filter(|n| !n.is_empty()).or(screen);
    let screen_line = screen.filter(|_| !ws_name.is_empty());
    let rule_px = c.s.floor().max(1.0) / c.s;
    let marked = card.wants.iter().any(|&i| i < card.count);

    let (w, pad_x, icon_w, gap, rows_top) = match style {
        Style::Card => {
            let bars: f32 = (0..card.count).map(|i| if i == card.active { 28.0 } else { 14.0 }).sum::<f32>() + 6.0 * card.count.saturating_sub(1) as f32;
            let title_w = title.map_or(0.0, |n| c.width(n, F::Bold)).max(screen_line.map_or(0.0, |n| c.width(n, F::Small)));
            (((PADDING + BLOCK + BLOCK_TO_SIDE + bars.max(title_w).max(text_natural_w) + EXTRA_RIGHT_PADDING + PADDING).ceil()).min(MAX_WIDTH), PADDING, BLOCK, BLOCK_TO_SIDE, PADDING + BLOCK)
        }
        Style::Dots => {
            let dots: f32 = (0..card.count).map(|i| if i == card.active { 24.0 } else { 8.0 }).sum::<f32>() + 8.0 * card.count.saturating_sub(1) as f32;
            let pad = if all.is_empty() { 16.0 } else { 12.0 };
            let marks_reach = if marked { MARK_BELOW_DOTS_TOP + MARK_DOT - 8.0 } else { 0.0 };
            ((pad + dots.max(if all.is_empty() { 0.0 } else { 26.0 + text_natural_w }) + pad).ceil().min(MAX_WIDTH), pad, 16.0, 10.0, 12.0 + 8.0 + marks_reach)
        }
    };
    let text_w = match style {
        Style::Card => w - PADDING - BLOCK - BLOCK_TO_SIDE - EXTRA_RIGHT_PADDING - PADDING,
        Style::Dots => w - 2.0 * pad_x - icon_w - gap,
    };
    let (rule_gap, after_rule) = match style {
        Style::Card => (8.0, 8.0),
        Style::Dots => (12.0, 8.0),
    };
    let lines_h = if all.is_empty() { 0.0 } else { rule_gap + rule_px + after_rule + lines(&c.measuring(), 0.0, 0.0, icon_w, gap, text_w, &all, names) };
    let bottom = match (style, all.is_empty()) {
        (Style::Card, _) => PADDING,
        (Style::Dots, true) => 12.0,
        (Style::Dots, false) => 10.0,
    };
    let h = rows_top + lines_h + bottom;
    if !c.draw {
        return (w, h);
    }

    let radius = if style == Style::Dots && all.is_empty() { h / 2.0 } else { 8.0 };
    c.boxed((x, y, w, h), radius, t.card, edge.then_some(t.popup_edge));
    match style {
        Style::Card => draw_block_name_and_bars(c, x, y, card, &lit, &Side { title, title_is_ws_name: !ws_name.is_empty(), screen_line, marked, text_w }),
        Style::Dots => draw_dots(c, x + pad_x, y + 12.0, card, &lit),
    }
    if !all.is_empty() {
        let rule_y = y + rows_top + rule_gap;
        c.fill_rr((x + pad_x, rule_y, w - 2.0 * pad_x, rule_px), 0.0, op(t.line));
        lines(c, x + pad_x, rule_y + rule_px + after_rule, icon_w, gap, text_w, &all, names);
    }
    (w, h)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn draw_preview(c: &Canvas, x: f32, y: f32, style: Style, card: &Card) -> (f32, f32) {
    draw(c, x, y, style, card, true)
}

fn fill(dc: HDC, rect: &RECT, color: u32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let brush = CreateSolidBrush(ui::color::cref(color));
        FillRect(dc, rect, brush);
        let _ = DeleteObject(brush.into());
    }
}

fn paint(hwnd: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    ui::get(&SHOWN, "indicator paint", |shown| {
        ui::canvas::buffered(dc, 0, 0, client.right, client.bottom, |back| {
            fill(back, &client, shown.theme.b.card);
            let fonts = ui::fonts::fonts(shown.scale);
            draw(&Canvas::new(back, true, shown.scale, shown.theme, &fonts), 0.0, 0.0, shown.style, &shown.card, false);
        });
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let _ = unsafe { EndPaint(hwnd, &paint) };
}

fn end_the_hold_or_fade_one_step(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(hwnd), FADE_TIMER, FADE_STEP_MS, None) };
    let alpha = ALPHA.get().saturating_sub(ALPHA_LOST_PER_TICK.get());
    ALPHA.set(alpha);
    if alpha == 0 {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe {
            let _ = KillTimer(Some(hwnd), FADE_TIMER);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    } else {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA); }
    }
}

fn follow_the_theme(hwnd: HWND) {
    ui::refresh();
    let theme = ui::system_theme();
    if ui::set(&SHOWN, "indicator theme", |shown| std::mem::replace(&mut shown.theme, theme) != theme) == Some(true) {
        ui::border(hwnd, theme.b.popup_edge);
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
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
        WM_TIMER if wp.0 == FADE_TIMER => {
            end_the_hold_or_fade_one_step(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(hwnd);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_GETOBJECT => {
            let text = NARRATOR_TEXT.with(|text| text.try_borrow().map(|text| text.clone()).unwrap_or_default());
            crate::uia::answer(hwnd, wp, lp, text)
        }
        WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            crate::ws::screens::woke();
            LRESULT(1)
        }
        WM_DISPLAYCHANGE => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { let _ = PostMessageW(Some(hwnd), WM_DISPLAY_CHANGED, WPARAM(0), LPARAM(0)); }
            LRESULT(0)
        }
        m if m != 0 && m == SHELLHOOK_MESSAGE.get() => {
            if wp.0 == HSHELL_FLASH {
                // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
                unsafe { let _ = PostMessageW(Some(hwnd), WM_ATTENTION, WPARAM(lp.0 as usize), LPARAM(0)); }
            }
            LRESULT(0)
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

pub fn init() {
    let _ = window();
}

fn window() -> Option<HWND> {
    if let Some(h) = INDICATOR_WINDOW.get() {
        return Some(h);
    }
    ui::canvas::gdiplus();
    let h = ui::popup(CLASS, Some(wndproc), NEVER_FOCUSED_NEVER_CLICKED, true)?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if let Err(e) = unsafe { ChangeWindowMessageFilterEx(h, WM_CLOSE, MSGFLT_ALLOW, None) } {
        warn!("indicator: WM_CLOSE not let in from normal programs: {e}");
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    let shellhook_message = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if shellhook_message != 0 && unsafe { RegisterShellHookWindow(h) }.as_bool() {
        SHELLHOOK_MESSAGE.set(shellhook_message);
    } else {
        error!("indicator: no shell hook, so a window flashing on a hidden workspace will show nothing");
    }
    INDICATOR_WINDOW.set(Some(h));
    Some(h)
}

pub fn busy(mon: HMONITOR) -> bool {
    use windows::Win32::UI::Shell::{QUNS_APP, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(state) = (unsafe { SHQueryUserNotificationState() }) else { return false };
    if state == QUNS_PRESENTATION_MODE {
        return true;
    }
    let full_screen = [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_APP].contains(&state);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    full_screen && unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST) } == mon
}

fn hold_for(lines: &[Line], hold_ms: u32) -> u32 {
    if lines.contains(&Line::Paused) {
        THE_PAUSED_NOTE_STAYS_MS
    } else if lines.iter().any(Line::stays_like_a_note) {
        A_NOTE_STAYS_MS
    } else if !lines.is_empty() {
        hold_ms.max(A_CARD_WITH_A_LINE_STAYS_MS)
    } else {
        hold_ms
    }
}

fn alpha_lost_per_tick(full: u8, fade_ms: u32) -> u8 {
    let ticks = (ui::motion_ms(fade_ms) / FADE_STEP_MS).max(1);
    (full as u32).div_ceil(ticks) as u8
}

fn scale_of(mon: HMONITOR) -> f32 {
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y); }
    dpi_x as f32 / 96.0
}

fn measured(style: Style, card: &Card, scale: f32, theme: Theme) -> (f32, f32) {
    let fonts = ui::fonts::fonts(scale);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let screen = unsafe { GetDC(None) };
    let size = draw(&Canvas::new(screen, false, scale, theme, &fonts), 0.0, 0.0, style, card, false);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(None, screen) };
    size
}

fn work_area(mon: HMONITOR) -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetMonitorInfoW(mon, &mut info) };
    info.rcWork
}

pub fn show(mon: HMONITOR, card: Card) {
    let settings = settings::get();
    if !settings.indicator_enabled && !card.lines.iter().any(Line::shows_when_off) {
        return;
    }
    let Some(h) = window() else { return };
    let style = settings.indicator_style;
    let card = styled(card, style);
    let theme = ui::system_theme();
    let scale = scale_of(mon);
    let (w, ht) = measured(style, &card, scale, theme);
    let (w, ht) = ((w * scale).ceil() as i32, (ht * scale).ceil() as i32);

    let hold = hold_for(&card.lines, settings.hold_ms);
    let full = (theme.b.popup_opacity * 255.0).round() as u8;
    ALPHA_LOST_PER_TICK.set(alpha_lost_per_tick(full, settings.fade_ms));
    ALPHA.set(full);
    let text = spoken(&card, style);
    let pos = settings.indicator_pos_for(&card.screen_id);
    let stored = SHOWN.with(|shown| shown.try_borrow_mut().map(|mut shown| *shown = Some(Shown { card, style, scale, theme })).is_ok());
    if !stored {
        return warn!("indicator: skipped, a message came back in while the card was painted");
    }
    let _ = NARRATOR_TEXT.with(|narrator| narrator.try_borrow_mut().map(|mut narrator| *narrator = text.clone()));
    crate::uia::let_go(h);
    let (x, y) = place(work_area(mon), w, ht, pos, scale);
    ui::border(h, theme.b.popup_edge);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), full, LWA_ALPHA);
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, w, ht, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_UPDATENOW); }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(h), FADE_TIMER, hold, None) };
    crate::uia::notify(h, &text, "des-k indicator", false);
}

fn styled(mut card: Card, style: Style) -> Card {
    if style == Style::Dots {
        card.lines.retain(|l| !matches!(l, Line::Followed { .. }));
    }
    card
}

pub(crate) fn place(work: RECT, w: i32, h: i32, pos: Pos, scale: f32) -> (i32, i32) {
    let RECT { left: l, top: t, right: r, bottom: b } = work;
    let gap = (pos.gap as f32 * scale).round() as i32;
    let (x0, xc, x1) = (l + gap, (l + r - w) / 2, r - gap - w);
    let (y0, yc, y1) = (t + gap, (t + b - h) / 2, b - gap - h);
    let (x, y) = match pos.spot {
        Spot::TopLeft => (x0, y0),
        Spot::Top => (xc, y0),
        Spot::TopRight => (x1, y0),
        Spot::Left => (x0, yc),
        Spot::Center => (xc, yc),
        Spot::Right => (x1, yc),
        Spot::BottomLeft => (x0, y1),
        Spot::Bottom => (xc, y1),
        Spot::BottomRight => (x1, y1),
        Spot::Custom => {
            let at = |lo: i32, hi: i32, pct: f64, size: i32| (lo as f64 + pct / 100.0 * (hi - lo) as f64 - size as f64 / 2.0).round() as i32;
            (at(l, r, pos.x, w), at(t, b, pos.y, h))
        }
    };
    (x.min(r - w).max(l), y.min(b - h).max(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{DARK, LIGHT, Theme, fonts::Fonts};

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };

    fn at(spot: Spot, w: i32, h: i32) -> (i32, i32) {
        place(WORK, w, h, Pos { spot, ..Pos::default() }, 1.5)
    }

    #[test]
    fn spots_sit_a_scaled_gap_from_their_edges_and_center_keeps_the_place_from_before_spots() {
        let (w, h) = (300, 120);
        assert_eq!(at(Spot::TopLeft, w, h), (36, 36));
        assert_eq!(at(Spot::Top, w, h), (810, 36));
        assert_eq!(at(Spot::TopRight, w, h), (1920 - 36 - 300, 36));
        assert_eq!(at(Spot::Left, w, h), (36, 460));
        assert_eq!(at(Spot::Center, w, h), (810, 460));
        assert_eq!(at(Spot::Right, w, h), (1584, 460));
        assert_eq!(at(Spot::BottomLeft, w, h), (36, 1040 - 36 - 120));
        assert_eq!(at(Spot::Bottom, w, h), (810, 884));
        assert_eq!(at(Spot::BottomRight, w, h), (1584, 884));
        let left_of_main = RECT { left: -2560, top: 0, right: 0, bottom: 1392 };
        assert_eq!(place(left_of_main, w, h, Pos { spot: Spot::TopRight, gap: 0, ..Pos::default() }, 1.0), (-300, 0));
    }

    #[test]
    fn custom_is_a_center_in_percent_kept_inside_the_screen_and_a_card_too_big_keeps_its_top_left() {
        let custom = |x, y| Pos { spot: Spot::Custom, x, y, ..Pos::default() };
        assert_eq!(place(WORK, 300, 120, custom(100.0, 100.0), 1.0), (1620, 920));
        assert_eq!(place(WORK, 300, 120, custom(0.0, 0.0), 1.0), (0, 0));
        assert_eq!(place(WORK, 300, 120, custom(25.0, 50.0), 1.0), (330, 460));
        assert_eq!(place(WORK, 300, 160, custom(25.0, 50.0), 1.0), (330, 440));
        assert_eq!(place(WORK, 300, 120, custom(33.3, 50.0), 1.0), (489, 460));
        assert_eq!(place(WORK, 2400, 1200, custom(50.0, 50.0), 1.0), (0, 0));
        assert_eq!(place(WORK, 2400, 1200, Pos { spot: Spot::BottomRight, ..Pos::default() }, 1.0), (0, 0));
    }

    #[test]
    fn a_growing_card_keeps_its_corner() {
        let (a, b) = (at(Spot::BottomRight, 300, 120), at(Spot::BottomRight, 300, 180));
        assert_eq!((a.0 + 300, a.1 + 120), (b.0 + 300, b.1 + 180));
    }

    fn card(active: usize, screen: bool) -> Card {
        Card::new(active, 4, screen.then(|| "DELL U2720Q".to_string()))
    }

    #[test]
    fn lines_say_what_happened_in_the_designs_words_and_back_only_on_the_screen_the_card_names() {
        let c = card(1, true);
        let w = words(&c, &Line::Sent { to: 2, unpinned: false }, true);
        assert_eq!((w.title.as_str(), w.chip, w.sub.as_str()), ("Window sent to ", Some(2), "You stay on 2"));
        assert_eq!(words(&c, &Line::Sent { to: 0, unpinned: true }, true).sub, "Unpinned, you stay on 2");
        assert_eq!(words(&c, &Line::NoWorkspace { n: 7 }, true).sub, "You have 4");
        let back = Line::ScreenBack { name: "DELL U2720Q".into(), moved: 3, left: 2, here: true };
        assert_eq!(words(&c, &back, true).title, "Back");
        assert_eq!(words(&c, &back, false).title, "DELL U2720Q is back");
        assert_eq!(words(&c, &back, true).sub, "3 windows returned, 2 could not be moved");
        assert_eq!(words(&c, &back, true).ink, Ink::Warn);
        let none = Line::ScreenBack { name: "X".into(), moved: 0, left: 2, here: true };
        assert_eq!(words(&c, &none, true).sub, "2 windows could not be moved");
        let gone = Line::ScreenGone { name: "LG HDR 4K".into(), moved: 1, to: Some("Built-in display".into()) };
        assert_eq!(words(&c, &gone, true).sub, "1 window moved to Built-in display");
        let opened = words(&c, &Line::Opened { app: "Notepad".into(), to: 2 }, true);
        assert_eq!((opened.title.as_str(), opened.chip, opened.sub.as_str()), ("Notepad opened on ", Some(2), "You stay on 2"));
    }

    #[test]
    fn a_follow_names_the_app_that_came_forward_never_a_blank_and_the_dots_show_the_switch_alone() {
        let said = |app: &str| words(&card(1, true), &Line::Followed { app: app.into() }, true).title;
        assert_eq!(said("Slack"), "Slack came forward");
        assert_eq!(said(""), "A window came forward");
        assert_eq!(said("  "), "A window came forward");
        let long = "Microsoft Teams (work or school) Preview Edition";
        assert_eq!(said(long), "Microsoft Teams (work or school) Preview… came forward");
        assert_eq!(said(&long[..40]), format!("{} came forward", &long[..40]), "40 fit whole");
        let followed = card(1, true).with(Line::Followed { app: "Slack".into() });
        assert_eq!(styled(followed.clone(), Style::Dots).lines, []);
        assert_eq!(styled(followed.clone(), Style::Card), followed);
    }

    #[test]
    fn narrator_reads_the_painted_words() {
        let c = card(2, true).with(Line::Sent { to: 1, unpinned: false });
        assert_eq!(spoken(&c, Style::Card), "Workspace 3 of 4, DELL U2720Q, Window sent to 2, You stay on 3");
        assert_eq!(spoken(&card(0, true), Style::Dots), "Workspace 1 of 4");
    }

    #[test]
    fn narrator_reads_a_name_only_where_the_card_paints_one() {
        let names = |c: Card| Card { names: vec!["Mail".into(), String::new(), "Code".into(), String::new()], ..c };
        let sent = names(card(2, true)).with(Line::Sent { to: 0, unpinned: false });
        assert_eq!(spoken(&sent, Style::Card), "Workspace 3 of 4, Code, DELL U2720Q, Window sent to 1, Mail, You stay on 3");
        assert_eq!(spoken(&sent, Style::Dots), "Workspace 3 of 4, Window sent to 1, You stay on 3");
        let wants = names(card(1, false)).with(Line::Wants { text: "Slack misses you".into(), ws: 3 });
        assert_eq!(spoken(&wants, Style::Card), "Workspace 2 of 4, Slack misses you, On workspace 4");
        let wants = names(card(1, false)).with(Line::Wants { text: "Slack misses you".into(), ws: 2 });
        assert_eq!(spoken(&wants, Style::Card), "Workspace 2 of 4, Slack misses you, On workspace 3, Code");
    }

    #[test]
    fn naming_a_workspace_never_makes_the_card_jump_in_height_with_or_without_marks() {
        let fonts = Fonts::new(1.0);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { GetDC(None) };
        let c = Canvas::new(dc, false, 1.0, LIGHT, &fonts);
        let named = |c: Card| Card { names: vec!["Mail".into(), "Code".into(), "Research".into(), String::new()], ..c };
        let marked = |c: Card| Card { wants: vec![2], ..c };
        let sent = |c: Card| c.with(Line::Sent { to: 2, unpinned: false });
        let cards = [card(1, true), card(1, false), marked(card(1, true)), sent(card(1, true)), marked(sent(card(1, true)))];
        for plain in cards {
            let (_, h) = draw(&c, 0.0, 0.0, Style::Card, &plain, true);
            assert_eq!(draw(&c, 0.0, 0.0, Style::Card, &named(plain.clone()), true).1, h, "{plain:?}");
            let dots = draw(&c, 0.0, 0.0, Style::Dots, &plain, true);
            assert_eq!(draw(&c, 0.0, 0.0, Style::Dots, &named(plain.clone()), true), dots, "{plain:?}");
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { ReleaseDC(None, dc) };
    }

    #[test]
    fn a_card_grows_so_a_lines_name_shows_whole_at_every_scale_and_only_a_name_past_380_dip_is_cut() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { GetDC(None) };
        let names: Vec<String> = vec!["Mail".into(), "Code".into(), "Research".into(), "Quarterly planning and budget review for the board".into()];
        for s in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let fonts = Fonts::new(s);
            let c = Canvas::new(dc, false, s, LIGHT, &fonts);
            for (to, whole) in [(2, true), (3, false)] {
                let card = Card { names: names.clone(), ..card(1, true) }.with(Line::Sent { to, unpinned: false });
                let text_w = draw(&c, 0.0, 0.0, Style::Card, &card, true).0 - PADDING - BLOCK - BLOCK_TO_SIDE - EXTRA_RIGHT_PADDING - PADDING;
                let shown = line_name(&c, text_w, "Window sent to ", F::Bold, to, &names);
                assert_eq!(shown == names[to], whole, "{s}: {shown}");
                assert!(shown.ends_with('…') != whole && !shown.is_empty(), "{s}: {shown}");
            }
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { ReleaseDC(None, dc) };
    }

    #[test]
    fn the_paused_note_shows_with_the_indicator_off_and_stays_6_s_since_it_is_the_one_reminder_at_logon() {
        assert!(Line::Paused.shows_when_off());
        assert!(!Line::NotSaved.shows_when_off(), "only attention and the paused note pass the switch");
        let paused = card(1, true).with(Line::Paused);
        assert_eq!(hold_for(&paused.lines, 200), 6000);
        assert_eq!(hold_for(&card(1, true).with(Line::NotSaved).lines, 200), 3000);
        assert_eq!(hold_for(&card(1, true).lines, 200), 200);
        assert_eq!(spoken(&paused, Style::Card), "Workspace 2 of 4, DELL U2720Q, des-k is paused, Resume from the tray icon");
    }

    #[test]
    #[ignore]
    fn render() {
        ui::canvas::gdiplus();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("indicator");
        std::fs::create_dir_all(&dir).unwrap();
        let dell = || Some("DELL U2720Q".to_string());
        let wants = |c: Card, ws: &[usize]| Card { wants: ws.to_vec(), ..c };
        let sent = |stay| Line::Sent { to: 2, unpinned: stay };
        let gone = |to: Option<&str>| Line::ScreenGone { name: "DELL U2720Q".into(), moved: 5, to: to.map(Into::into) };
        let named = |c: Card| Card { names: vec!["Mail".into(), "Code".into(), "Research".into(), String::new()], ..c };
        let states: Vec<(&str, Card)> = vec![
            ("switch", Card::new(1, 4, dell())),
            ("one-screen", Card::new(0, 4, None)),
            ("last", Card::new(3, 4, dell())),
            ("nine", Card::new(6, 9, dell())),
            ("sent", Card::new(1, 4, dell()).with(sent(false))),
            ("sent-wrap", Card::new(3, 4, dell()).with(Line::Sent { to: 0, unpinned: false })),
            ("sent-pinned", Card::new(1, 4, dell()).with(sent(true))),
            ("sent-back", Card::new(1, 4, dell()).with(Line::SentBack)),
            ("already", Card::new(1, 4, dell()).with(Line::Already)),
            ("pinned", Card::new(1, 4, dell()).with(Line::Pinned)),
            ("unpinned", Card::new(1, 4, dell()).with(Line::Unpinned)),
            ("past-count", Card::new(1, 4, dell()).with(Line::NoWorkspace { n: 7 })),
            ("not-saved", Card::new(1, 4, dell()).with(Line::NotSaved)),
            ("paused", Card::new(1, 4, dell()).with(Line::Paused)),
            ("left-alone", Card::new(1, 4, dell()).with(Line::LeftAlone { app: "Microsoft Teams".into() })),
            ("unplugged", Card::new(0, 4, None).with(gone(None))),
            ("back", Card::new(1, 4, dell()).with(Line::ScreenBack { name: "DELL U2720Q".into(), moved: 5, left: 0, here: true })),
            ("back-some-left", Card::new(1, 4, dell()).with(Line::ScreenBack { name: "DELL U2720Q".into(), moved: 3, left: 2, here: true })),
            (
                "two-unplugged",
                Card::new(0, 4, None).with(gone(None)).with(Line::ScreenGone { name: "LG HDR 4K".into(), moved: 1, to: None }),
            ),
            (
                "mixed",
                Card::new(1, 4, dell())
                    .with(Line::ScreenGone { name: "LG HDR 4K".into(), moved: 1, to: Some("Built-in display".into()) })
                    .with(Line::ScreenBack { name: "DELL U2720Q".into(), moved: 5, left: 0, here: true }),
            ),
            ("long-name", Card::new(2, 6, Some("LG ULTRAGEAR 27GR95QE OLED Gaming Monitor".into())).with(Line::ScreenBack { name: "LG".into(), moved: 1, left: 0, here: true })),
            (
                "long-line",
                Card::new(0, 4, Some("Built-in display".into())).with(Line::ScreenGone { name: "LG ULTRAGEAR 27GR95QE OLED Gaming Monitor".into(), moved: 2, to: None }),
            ),
            ("wants", wants(Card::new(0, 4, dell()), &[2]).with(Line::Wants { text: "Slack misses you".into(), ws: 2 })),
            ("wants-one-screen", wants(Card::new(0, 4, None), &[2]).with(Line::Wants { text: "Slack misses you".into(), ws: 2 })),
            ("wants-two", wants(Card::new(0, 4, dell()), &[1, 3]).with(Line::Wants { text: "Outlook misses you".into(), ws: 3 })),
            (
                "wants-long",
                wants(Card::new(1, 6, dell()), &[4]).with(Line::Wants { text: "Microsoft Teams (work or school) wants you back on that call right now".into(), ws: 4 }),
            ),
            ("marked-switch", wants(Card::new(1, 4, dell()), &[2])),
            ("followed", Card::new(2, 4, dell()).with(Line::Followed { app: "Slack".into() })),
            ("marked-one-screen", wants(Card::new(0, 4, None), &[2, 3])),
            ("marked-sent", wants(Card::new(1, 4, dell()), &[2]).with(sent(false))),
            ("marked-nine", wants(Card::new(6, 9, dell()), &[0, 4, 8])),
            ("names", named(Card::new(1, 4, dell()))),
            ("names-one-screen", named(Card::new(0, 4, None))),
            ("names-unnamed", named(Card::new(3, 4, dell()))),
            ("names-sent", named(Card::new(1, 4, dell())).with(sent(false))),
            ("names-sent-unnamed", named(Card::new(1, 4, dell())).with(Line::Sent { to: 3, unpinned: false })),
            ("names-wants", wants(named(Card::new(0, 4, dell())), &[2]).with(Line::Wants { text: "Slack misses you".into(), ws: 2 })),
            ("names-wants-unnamed", wants(named(Card::new(0, 4, dell())), &[3]).with(Line::Wants { text: "Slack misses you".into(), ws: 3 })),
            (
                "names-wants-long",
                Card { names: vec!["Mail".into(), String::new(), String::new(), "Quarterly planning and budget review for the board".into()], ..wants(Card::new(0, 4, dell()), &[3]) }
                    .with(Line::Wants { text: "Outlook misses you".into(), ws: 3 }),
            ),
            (
                "names-long",
                Card {
                    names: vec![String::new(), "Quarterly planning and budget 26".into(), String::new(), "Reading list and papers to file".into()],
                    ..Card::new(1, 4, Some("Studio monitor above the desk 32".into()))
                }
                .with(Line::Sent { to: 3, unpinned: false }),
            ),
            ("names-renamed", named(Card::new(1, 4, Some("Left".into())))),
            ("names-marked-tight", wants(Card { names: vec!["Mail".into(), "Code".into()], ..Card::new(1, 6, dell()) }, &[0, 4])),
            (
                "names-overflow",
                Card { names: vec![String::new(), String::new(), "第三四半期の計画と予算レビュー会議資料まとめ".into()], ..Card::new(2, 4, Some("左側の壁掛けモニター（会議室用の大型ディスプレイ）".into())) },
            ),
            ("names-note-renamed", named(Card::new(0, 4, Some("Built-in display".into()))).with(Line::ScreenGone { name: "Left".into(), moved: 3, to: None })),
            (
                "names-rtl",
                Card { names: vec!["מסמכים".into(), String::new(), String::new(), "البريد الوارد".into()], ..Card::new(3, 4, dell()) }.with(Line::Sent { to: 0, unpinned: false }),
            ),
            ("opened", Card::new(1, 4, dell()).with(Line::Opened { app: "Notepad".into(), to: 2 })),
            ("names-opened", named(Card::new(1, 4, dell())).with(Line::Opened { app: "Slack".into(), to: 0 })),
            ("opened-long", named(Card::new(1, 4, dell())).with(Line::Opened { app: "Microsoft Teams (work or school)".into(), to: 2 })),
        ];
        let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
        let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
        let (rose, rose_dark) = (ui::tests::rose(true), ui::tests::rose(false));
        let themes: [(&str, Theme, f32); 7] = [("light", LIGHT, 1.0), ("dark", DARK, 1.0), ("hc", aquatic, 1.0), ("desert", desert, 1.0), ("light-150", LIGHT, 1.5), ("rose", rose, 1.0), ("rose-dark", rose_dark, 1.0)];
        let backdrop = |t: &Theme| if t.hc { t.b.bg } else if t.dark { 0x171C28 } else { 0xDDE5F3 };
        for (tname, t, s) in themes {
            let fonts = Fonts::new(s);
            for style in [Style::Card, Style::Dots] {
                let sname = if style == Style::Card { "card" } else { "dots" };
                for (name, card) in &states {
                    let card = &styled(card.clone(), style);
                    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
                    let (w, h) = unsafe {
                        let dc = GetDC(None);
                        let size = draw(&Canvas::new(dc, false, s, t, &fonts), 0.0, 0.0, style, card, true);
                        ReleaseDC(None, dc);
                        size
                    };
                    let (pw, ph) = (((w + 48.0) * s).ceil() as i32, ((h + 48.0) * s).ceil() as i32);
                    let path = dir.join(format!("{sname}-{name}-{tname}.png"));
                    ui::tests::save_png(pw, ph, &path, |dc| {
                        fill(dc, &RECT { left: 0, top: 0, right: pw, bottom: ph }, backdrop(&t));
                        draw_preview(&Canvas::new(dc, true, s, t, &fonts), 24.0, 24.0, style, card);
                    });
                }
            }
        }
    }
}
