use std::cell::RefCell;
use std::path::Path;
use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::WM_MOUSELEAVE,
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, w};

use crate::controls::{self, Style};
use crate::settings::{self, Settings, edit::Edit};
use crate::settings_page::{self as sp, rows::Section};
use crate::ui::{self, Theme, canvas::{Bx, Canvas, buffered}, color::{mix, op}, dark_title, fonts::{F, Fonts}, theme};
use crate::update::{self, Version};

const CLASS: PCWSTR = w!("des-k-whats-new");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0);

const CLIENT_W: f32 = 700.0;
const SIDE_PADDING: f32 = 32.0;
const FOOTER_H: f32 = 68.0;
const DRAWING_SIZE: (f32, f32) = (112.0, 68.0);
const TALLEST_BEFORE_THE_CARDS_SCROLL: f32 = 680.0;
const WHEEL_NOTCH: f32 = 120.0;
const SCROLL_PER_NOTCH: f32 = 48.0;

const ICON_OPENS_OUTSIDE: &str = "\u{E8A7}";
const ICON_ARROW: &str = "\u{E72A}";
const ICON_UNDO: &str = "\u{E7A7}";
const DRAWN_SCREEN_NUMBER_INK: u32 = 0x14141A;
const DUNES_STANDING_IN_FOR_YOUR_PICTURE: (u32, u32) = (0xFBE0BE, 0xE59C66);
const FOREST_STANDING_IN_FOR_YOUR_PICTURE: (u32, u32) = (0xCDE6D8, 0x6FAE90);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drawing {
    Screens,
    Lands,
    Names,
    Back,
    Note,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum CardWords {
    Plain(&'static str),
    WithYourBackKey,
    WithYourAttentionWords,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Card {
    drawing: Drawing,
    title: &'static str,
    words: CardWords,
    button: &'static str,
    to: (Section, Option<sp::rows::Card>),
}

const V0_9_0: [Card; 5] = [
    Card {
        drawing: Drawing::Screens,
        title: "A picture for each workspace",
        words: CardWords::Plain("Give each workspace its own picture, or a slideshow from a folder. Your Windows wallpaper is never changed."),
        button: "Pick pictures",
        to: (Section::Workspaces, Some(sp::rows::Card::Wallpaper)),
    },
    Card {
        drawing: Drawing::Lands,
        title: "Open apps in their place",
        words: CardWords::Plain("Give an app a workspace, and its new windows open there without switching your screens."),
        button: "Add an app",
        to: (Section::Apps, None),
    },
    Card {
        drawing: Drawing::Names,
        title: "Name your workspaces",
        words: CardWords::Plain("Call a workspace Mail or Code, and rename a screen. The names show on the indicator, the overview and the finder."),
        button: "Name them",
        to: (Section::Workspaces, Some(sp::rows::Card::Names)),
    },
    Card { drawing: Drawing::Back, title: "Go back", words: CardWords::WithYourBackKey, button: "Change the key", to: (Section::Shortcuts, Some(sp::rows::Card::Back)) },
    Card { drawing: Drawing::Note, title: "A hidden window that wants you", words: CardWords::WithYourAttentionWords, button: "Change the words", to: (Section::Attention, None) },
];

const V0_10_0: [Card; 4] = [
    Card {
        drawing: Drawing::Screens,
        title: "Keys can follow your focus",
        words: CardWords::Plain("Shortcuts can act on the focused window's screen instead of the one under the mouse. And when a window comes forward on another workspace, the indicator names its app."),
        button: "Choose",
        to: (Section::Workspaces, None),
    },
    Card {
        drawing: Drawing::Screens,
        title: "Pause des-k",
        words: CardWords::Plain("Pick Pause des-k in the tray for a game or to try Windows on its own: every window comes back and Windows gets its keys back. Resume puts each window back on its workspace."),
        button: "Set a key",
        to: (Section::Shortcuts, None),
    },
    Card {
        drawing: Drawing::Screens,
        title: "Workspaces per screen",
        words: CardWords::Plain("Each screen can have its own number of workspaces, say two on the laptop and six on the big screen. Each screen's row has its own + and ×."),
        button: "Choose",
        to: (Section::Workspaces, None),
    },
    Card {
        drawing: Drawing::Lands,
        title: "Apps des-k leaves alone",
        words: CardWords::Plain("Pick Leave alone for an app that breaks when hidden or keeps grabbing focus. Its windows then stay in view on every workspace, and des-k never moves them."),
        button: "Pick an app",
        to: (Section::Apps, None),
    },
];

const NEWS_OLDEST_FIRST: &[(Version, &[Card])] = &[(Version(0, 9, 0), &V0_9_0), (Version(0, 10, 0), &V0_10_0)];

pub(crate) fn releases_to_show(seen: Option<Version>, ours: Version) -> Vec<(Version, &'static [Card])> {
    let seen = seen.unwrap_or(Version(0, 0, 0));
    NEWS_OLDEST_FIRST.iter().rev().filter(|(release, _)| *release > seen && *release <= ours).copied().collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ctl {
    Card(usize),
    Link,
    Got,
}

impl controls::Id for Ctl {
    fn writes_settings(self) -> bool {
        false
    }
}

type InsideTheScrolledCards = bool;
type Hit = controls::Hit<Ctl, InsideTheScrolledCards>;

struct Win {
    hwnd: HWND,
    scale: f32,
    theme: Theme,
    fonts: Fonts,
    news: Vec<(Version, &'static [Card])>,
    ours: Version,
    opened_by_an_update: bool,
    scroll: f32,
    content: f32,
    card_area: (f32, f32),
    hits: Vec<Hit>,
    focus: Ctl,
    last_input_was_a_key: bool,
    hover: Option<Ctl>,
    press: Option<Ctl>,
    client_h: f32,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
    static DUE_WHILE_YOU_WERE_BUSY: RefCell<Vec<(Version, &'static [Card])>> = const { RefCell::new(Vec::new()) };
}

fn get<R>(f: impl FnOnce(&Win) -> R) -> Option<R> {
    ui::get(&WIN, "what's new get", f)
}

fn set<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    ui::set(&WIN, "what's new set", f)
}

fn window() -> Option<HWND> {
    get(|win| win.hwnd)
}

pub fn at_start(first_run: bool) {
    let Some(ours) = update::ours() else { return };
    let settings = settings::get();
    if first_run {
        if settings.whats_new_seen != Some(ours) {
            remember_as_seen(ours);
        }
        return;
    }
    let news = releases_to_show(settings.whats_new_seen, ours);
    if news.is_empty() {
        return;
    }
    let (monitor, _) = crate::ws::switch::under_mouse();
    if crate::indicator::busy(monitor) {
        info!("what's new: waiting until you're not busy (a full screen app or a presentation)");
        DUE_WHILE_YOU_WERE_BUSY.set(news);
        return;
    }
    remember_then_open(news, ours);
}

pub fn tick() {
    if DUE_WHILE_YOU_WERE_BUSY.with_borrow(Vec::is_empty) {
        return;
    }
    let (monitor, _) = crate::ws::switch::under_mouse();
    if crate::indicator::busy(monitor) {
        return;
    }
    let news = DUE_WHILE_YOU_WERE_BUSY.take();
    if let Some(ours) = update::ours() {
        remember_then_open(news, ours);
    }
}

fn remember_then_open(news: Vec<(Version, &'static [Card])>, ours: Version) {
    remember_as_seen(ours);
    let card_count: usize = news.iter().map(|(_, cards)| cards.len()).sum();
    info!("what's new: shown for {ours}, {card_count} cards");
    show(news, ours, true);
}

fn remember_as_seen(ours: Version) {
    if let Err(why) = settings::edit::write(Edit::Value("whats_new_seen", ours.to_string().into())) {
        error!("what's new: could not write whats_new_seen = \"{ours}\", so What's new opens again at the next start ({why})");
    }
}

pub fn show_current() {
    let Some(ours) = update::ours() else { return };
    let news: Vec<_> = releases_to_show(None, ours).into_iter().take(1).collect();
    if !news.is_empty() {
        show(news, ours, false);
    }
}

pub fn refresh() {
    if window().is_some() {
        layout();
    }
}

struct Composed {
    hits: Vec<Hit>,
    content: f32,
    card_area: (f32, f32),
}

struct Pass<'a, 'f> {
    controls: controls::Ctx<'a, 'f, Ctl, InsideTheScrolledCards>,
    win: &'a Win,
    settings: &'a Settings,
    content_w: f32,
    composed: Composed,
}

fn controls_in_the_first_run_look<'a, 'f>(c: &'a mut Canvas<'f>, win: &Win, scrolled: InsideTheScrolledCards) -> controls::Ctx<'a, 'f, Ctl, InsideTheScrolledCards> {
    controls::Ctx { c, hits: vec![], narrator_reads: vec![], read_only: false, focus: Some(win.focus), hover: win.hover, last_input_was_a_key: win.last_input_was_a_key, group: scrolled, style: Style::FirstRun }
}

impl Pass<'_, '_> {
    fn hit(&mut self, ctl: Ctl, at: Bx) {
        let group = self.controls.group;
        self.controls.hit(ctl, at, group);
    }

    fn chip(&self, x: f32, y: f32, ws_index: usize) {
        let c = &self.controls.c;
        let b = c.t.b;
        let (fill, ink) = if c.t.hc { (b.acc, b.on_acc) } else { (b.ws[ws_index], b.on_ws[ws_index]) };
        c.fill_rr((x, y, 18.0, 18.0), 3.0, op(fill));
        let number = (ws_index + 1).to_string();
        c.text(x + (18.0 - c.width(&number, F::SmallBold)) / 2.0, y, 18.0, &number, F::SmallBold, ink);
    }

    fn tag(&self, x: f32, y: f32, ws_index: usize, name: &str) {
        let c = &self.controls.c;
        let b = c.t.b;
        let name_w = if name.is_empty() { 0.0 } else { 4.0 + c.width(name, F::SmallBold) };
        c.boxed((x, y, 3.0 + 18.0 + name_w + 5.0, 24.0), 4.0, b.card, Some(b.line));
        self.chip(x + 3.0, y + 3.0, ws_index);
        if !name.is_empty() {
            c.text(x + 25.0, y, 24.0, name, F::SmallBold, b.tx);
        }
    }

    fn screen(&self, (x, y, w, h): Bx, picture: (u32, u32), number: usize) {
        let c = &self.controls.c;
        let (b, hc) = (c.t.b, c.t.hc);
        c.fill_rr((x, y, w, h), 4.0, op(if hc { b.tx } else { b.bezel }));
        if hc {
            c.fill_rr((x + 1.5, y + 1.5, w - 3.0, h - 3.0), 2.5, op(b.card));
        } else {
            c.gradient(x + 1.5, y + 1.5, w - 3.0, h - 3.0, picture.0, picture.1);
        }
        c.text(x + 5.0, y + h - 17.0, 16.0, &number.to_string(), F::SmallBold, if hc { b.tx } else { DRAWN_SCREEN_NUMBER_INK });
    }

    fn laptop_beside_a_monitor(&self, x: f32, y: f32, stand: u32) {
        let c = &self.controls.c;
        let (left, top) = (x + 8.0, y + 12.0);
        c.fill_rr((left, top + 34.0, 46.0, 2.0), 1.0, stand);
        self.screen((left + 6.0, top + 10.0, 34.0, 24.0), DUNES_STANDING_IN_FOR_YOUR_PICTURE, 1);
        let monitor_x = left + 52.0;
        c.fill_rr((monitor_x + 25.0 - 4.0, top + 34.0, 8.0, 4.5), 0.0, stand);
        c.fill_rr((monitor_x + 25.0 - 11.0, top + 38.5, 22.0, 1.5), 0.75, stand);
        self.screen((monitor_x, top, 50.0, 34.0), FOREST_STANDING_IN_FOR_YOUR_PICTURE, 3);
    }

    fn attention_note(&self, x: f32, y: f32) {
        let c = &self.controls.c;
        let b = c.t.b;
        let (note_x, note_y, note_w, note_h) = (x + 10.0, y + 14.0, DRAWING_SIZE.0 - 20.0, 40.0);
        c.boxed((note_x, note_y, note_w, note_h), 6.0, b.card, Some(b.line));
        self.chip(note_x + 7.0, note_y + 11.0, 3);
        let line = settings::fill(&self.settings.attention_text, "Slack");
        let line_w = note_w - 7.0 - 18.0 - 6.0 - 6.0;
        let runs = [(line.as_str(), F::SmallBold, b.tx)];
        let line_h = c.measuring().para(0.0, 0.0, line_w, 14.0, &runs);
        if line_h <= 28.0 {
            c.para(note_x + 31.0, note_y + (note_h - line_h) / 2.0, line_w, 14.0, &runs);
        } else {
            c.text(note_x + 31.0, note_y, note_h, &c.fit(&line, F::SmallBold, line_w), F::SmallBold, b.tx);
        }
        c.circle(x + DRAWING_SIZE.0 - 10.0, y + 10.0, 3.0, Some(op(b.acc)), None);
    }

    fn drawing(&self, x: f32, y: f32, drawing: Drawing) {
        let c = &self.controls.c;
        let (b, hc) = (c.t.b, c.t.hc);
        if hc {
            c.boxed((x, y, DRAWING_SIZE.0, DRAWING_SIZE.1), 6.0, b.card, Some(b.tx));
        } else {
            c.fill_rr((x, y, DRAWING_SIZE.0, DRAWING_SIZE.1), 6.0, op(mix(b.card, b.acc_a, 0.09)));
        }
        let stand = op(if hc { b.tx } else { b.stand });
        match drawing {
            Drawing::Screens => self.laptop_beside_a_monitor(x, y, stand),
            Drawing::Lands => {
                let (window_x, window_y) = (x + 12.0, y + 19.0);
                c.boxed((window_x, window_y, 38.0, 30.0), 3.0, b.card, Some(b.line));
                c.fill_rr((window_x + 1.0, window_y + 1.0, 36.0, 5.0), 2.0, op(b.line));
                c.text(x + 56.0, y + 26.0, 16.0, ICON_ARROW, F::IconSmall, b.link);
                self.tag(x + 76.0, y + 22.0, 2, "");
            }
            Drawing::Names => {
                self.tag(x + 10.0, y + 9.0, 0, "Mail");
                self.tag(x + 30.0, y + 36.0, 1, "Code");
            }
            Drawing::Back => {
                self.tag(x + 10.0, y + 22.0, 1, "");
                c.text(x + 46.0, y + 26.0, 16.0, ICON_UNDO, F::IconSmall, b.link);
                self.tag(x + 76.0, y + 22.0, 0, "");
            }
            Drawing::Note => self.attention_note(x, y),
        }
    }

    fn back_key_caps(&self) -> Option<Vec<String>> {
        self.settings.back.first().map(|combo| combo.to_string().split('+').map(str::to_string).collect())
    }

    fn row(&mut self, y: f32, i: usize, card: &Card) -> f32 {
        let b = self.controls.c.t.b;
        let caps = if card.words == CardWords::WithYourBackKey { self.back_key_caps() } else { None };
        let button = if card.words == CardWords::WithYourBackKey && caps.is_none() { "Set a key" } else { card.button };
        let button_w = self.controls.btn_w(button, None);
        let words_x = SIDE_PADDING + 16.0 + DRAWING_SIZE.0 + 16.0;
        let words_w = SIDE_PADDING + self.content_w - 16.0 - button_w - 16.0 - words_x;
        let attention = settings::fill(&self.settings.attention_text, "Slack");
        let back = if caps.is_some() {
            let again = if self.settings.jump_back && self.settings.jump.is_some() { " Pressing the number of the workspace you're on does too." } else { "" };
            format!("Takes the screen back to the workspace it showed before. Again returns you.{again}")
        } else {
            "Take a screen back to the workspace it showed before. No key is set for it yet.".to_string()
        };
        let runs: Vec<(&str, F, u32)> = match card.words {
            CardWords::Plain(text) => vec![(text, F::Small, b.tx2)],
            CardWords::WithYourBackKey => vec![(back.as_str(), F::Small, b.tx2)],
            CardWords::WithYourAttentionWords => vec![
                ("When an app on another workspace asks for you, a note says ", F::Small, b.tx2),
                (attention.as_str(), F::SmallBold, b.tx),
                (" and its workspace keeps a dot.", F::Small, b.tx2),
            ],
        };
        let words_h = 20.0 + 2.0 + self.controls.c.measuring().para(0.0, 0.0, words_w, 16.0, &runs);
        let top = words_h.max(DRAWING_SIZE.1);
        let h = 14.0 + top + 14.0;
        self.drawing(SIDE_PADDING + 16.0, y + 14.0 + (top - DRAWING_SIZE.1) / 2.0, card.drawing);
        let title_y = y + 14.0 + (top - words_h) / 2.0;
        self.controls.c.text(words_x, title_y, 20.0, card.title, F::Bold, b.tx);
        if let Some(caps) = &caps {
            let mut cap_x = words_x + self.controls.c.width(card.title, F::Bold) + 10.0;
            for key in caps {
                cap_x += self.controls.c.key_cap(cap_x, title_y - 1.0, 22.0, key, false) + 4.0;
            }
        }
        self.controls.c.para(words_x, title_y + 22.0, words_w, 16.0, &runs);
        let _ = self.controls.button(Ctl::Card(i), SIDE_PADDING + self.content_w - 16.0 - button_w, y + (h - 32.0) / 2.0, button, None, false, self.controls.group);
        h
    }

    fn head(&mut self) -> f32 {
        let c = &self.controls.c;
        let b = c.t.b;
        let mut x = SIDE_PADDING;
        if self.win.opened_by_an_update {
            let pill_w = c.width("Updated", F::SmallBold) + 16.0;
            c.fill_rr((x, 18.0, pill_w, 18.0), 9.0, op(b.acc));
            c.text(x + 8.0, 18.0, 18.0, "Updated", F::SmallBold, b.on_acc);
            x += pill_w + 8.0;
        }
        c.text(x, 18.0, 18.0, &format!("des-k {}", self.win.ours), F::Small, b.tx2);
        c.text(SIDE_PADDING, 37.0, 32.0, "What's new", F::Heading, b.tx);
        let sub = "A few things you can do now. Each button opens its setting.";
        73.0 + c.para(SIDE_PADDING, 73.0, self.content_w, 20.0, &[(sub, F::Body, b.tx2)])
    }

    fn release_heading(&self, y: f32, first: bool, release: Version) {
        let c = &self.controls.c;
        let b = c.t.b;
        let name = release.to_string();
        c.text(SIDE_PADDING, y, 20.0, &name, F::Bold, b.tx);
        if first {
            c.text(SIDE_PADDING + c.width(&name, F::Bold) + 8.0, y, 20.0, "newest", F::Small, b.tx2);
        }
    }

    fn measured_cards_h(&self, cards: &[Card]) -> f32 {
        let mut canvas = self.controls.c.measuring();
        let mut measuring = Pass { controls: controls_in_the_first_run_look(&mut canvas, self.win, true), win: self.win, settings: self.settings, content_w: self.content_w, composed: Composed { hits: vec![], content: 0.0, card_area: (0.0, 0.0) } };
        cards.iter().enumerate().map(|(j, card)| measuring.row(0.0, j, card)).sum()
    }

    fn cards(&mut self, first_y: f32) -> f32 {
        let b = self.controls.c.t.b;
        let headed = self.win.news.len() > 1;
        let mut y = first_y;
        let mut card_index = 0;
        for (k, (release, cards)) in self.win.news.iter().enumerate() {
            if headed {
                if k > 0 {
                    y += 20.0;
                }
                self.release_heading(y, k == 0, *release);
                y += 28.0;
            }
            let h = self.measured_cards_h(cards);
            self.controls.c.boxed((SIDE_PADDING, y, self.content_w, h), 8.0, b.card, Some(b.line));
            let mut row_y = y;
            for (j, card) in cards.iter().enumerate() {
                if j > 0 {
                    self.controls.c.rule(SIDE_PADDING + 1.0, row_y, self.content_w - 2.0, op(b.line));
                }
                row_y += self.row(row_y, card_index, card);
                card_index += 1;
            }
            y += h;
        }
        y - first_y
    }

    fn footer(&mut self) {
        let b = self.controls.c.t.b;
        let y = self.win.client_h - FOOTER_H;
        self.controls.c.fill_rr((0.0, y, CLIENT_W, FOOTER_H), 0.0, op(b.band));
        self.controls.c.rule(0.0, y, CLIENT_W, op(b.line));
        let link = format!("Everything in {}", self.win.ours);
        let link_w = self.controls.c.width(&link, F::Body);
        let at = (SIDE_PADDING, y + 22.0, link_w + 6.0 + self.controls.c.width(ICON_OPENS_OUTSIDE, F::IconSmall), 24.0);
        let ink = if self.controls.hovered(Ctl::Link) && !self.controls.c.t.hc { mix(b.link, b.tx, 0.25) } else { b.link };
        self.controls.c.text(SIDE_PADDING, at.1, 24.0, &link, F::Body, ink);
        self.controls.c.text(SIDE_PADDING + link_w + 6.0, at.1, 24.0, ICON_OPENS_OUTSIDE, F::IconSmall, ink);
        self.controls.ring(at, 3.0, Ctl::Link);
        self.hit(Ctl::Link, at);
        let got_w = self.controls.btn_w("Got it", None);
        let _ = self.controls.primary(Ctl::Got, CLIENT_W - SIDE_PADDING - got_w, y + 18.0, "Got it", self.controls.group);
    }

    fn measured_head_h(&mut self) -> f32 {
        let draw = std::mem::replace(&mut self.controls.c.draw, false);
        let h = self.head();
        self.controls.c.draw = draw;
        h
    }

    fn cover_the_cards_scrolled_under_head_and_footer(&mut self, (top, bottom): (f32, f32)) {
        let b = self.controls.c.t.b;
        let (client_h, scroll, content_w) = (self.win.client_h, self.win.scroll, self.content_w);
        self.controls.c.fill_rr((0.0, 0.0, CLIENT_W, top), 0.0, op(b.bg));
        self.controls.c.fill_rr((0.0, bottom, CLIENT_W, client_h - bottom), 0.0, op(b.bg));
        self.head();
        let view = bottom - top;
        if scroll > 0.5 {
            self.controls.c.rule(SIDE_PADDING - 1.0, top, content_w + 2.0, op(b.line));
        }
        if scroll < self.composed.content - view - 1.0 {
            self.controls.c.rule(SIDE_PADDING - 1.0, bottom - 1.0, content_w + 2.0, op(b.line));
        }
        if self.composed.content - view > 1.0 {
            let thumb_h = ((view - 8.0) * view / self.composed.content).max(24.0);
            let thumb_y = top + 4.0 + (view - 8.0 - thumb_h) * (scroll / (self.composed.content - view).max(1.0));
            self.controls.c.fill_rr((CLIENT_W - 5.0, thumb_y, 2.0, thumb_h), 1.0, op(b.tx3));
        }
    }
}

fn compose(c: &mut Canvas, win: &Win, settings: &Settings) -> Composed {
    let content_w = CLIENT_W - 2.0 * SIDE_PADDING;
    let mut pass = Pass { controls: controls_in_the_first_run_look(c, win, false), win, settings, content_w, composed: Composed { hits: vec![], content: 0.0, card_area: (0.0, 0.0) } };
    let head = pass.measured_head_h();
    let card_area = (head + 20.0, win.client_h - FOOTER_H - 8.0);
    pass.composed.card_area = card_area;
    pass.controls.group = true;
    pass.composed.content = pass.cards(card_area.0 - win.scroll);
    pass.controls.group = false;
    pass.cover_the_cards_scrolled_under_head_and_footer(card_area);
    pass.footer();
    Composed { hits: pass.controls.hits, ..pass.composed }
}

fn repaint() {
    if let Some(window) = window() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = InvalidateRect(Some(window), None, false); }
    }
}

fn compose_on_the_screen_dc(window: Option<HWND>, win: &Win, fonts: &Fonts) -> Composed {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { GetDC(window) };
    let composed = compose(&mut Canvas::new(dc, false, win.scale, win.theme, fonts), win, &settings::get());
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(window, dc) };
    composed
}

fn layout() {
    let Some(composed) = get(|win| compose_on_the_screen_dc(Some(win.hwnd), win, &win.fonts)) else { return };
    let _ = set(|win| {
        let most = (composed.content - (composed.card_area.1 - composed.card_area.0)).max(0.0);
        win.scroll = win.scroll.clamp(0.0, most);
        win.content = composed.content;
        win.card_area = composed.card_area;
        win.hits = composed.hits;
    });
    repaint();
}

fn wanted_h(win: &Win, fits: f32) -> f32 {
    let probe = Win { client_h: 10_000.0, hits: vec![], news: win.news.clone(), fonts: Fonts::new(win.scale), ..*win };
    let composed = compose_on_the_screen_dc(None, &probe, &probe.fonts);
    (composed.card_area.0 + composed.content + 8.0 + FOOTER_H).min(TALLEST_BEFORE_THE_CARDS_SCROLL).min(fits)
}

fn scroll_by(dy: f32) {
    let _ = set(|win| {
        let most = (win.content - (win.card_area.1 - win.card_area.0)).max(0.0);
        win.scroll = (win.scroll + dy).clamp(0.0, most);
    });
    layout();
}

fn scroll_the_focused_button_into_view() {
    let dy = get(|win| {
        let hit = win.hits.iter().find(|hit| hit.ctl == win.focus && hit.group)?;
        let (top, bottom) = (hit.at.1 - 12.0, hit.at.1 + hit.at.3 + 12.0);
        if top < win.card_area.0 {
            Some(top - win.card_area.0)
        } else if bottom > win.card_area.1 {
            Some(bottom - win.card_area.1)
        } else {
            None
        }
    })
    .flatten();
    match dy {
        Some(dy) => scroll_by(dy),
        None => repaint(),
    }
}

fn tab_stops(win: &Win) -> Vec<Ctl> {
    let card_count: usize = win.news.iter().map(|(_, cards)| cards.len()).sum();
    (0..card_count).map(Ctl::Card).chain([Ctl::Link, Ctl::Got]).collect()
}

fn close(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(window); }
}

fn act(ctl: Ctl) {
    match ctl {
        Ctl::Card(i) => {
            if let Some(to) = get(|win| win.news.iter().flat_map(|(_, cards)| cards.iter()).nth(i).map(|card| card.to)).flatten() {
                sp::open_at(Some(to.0), to.1);
            }
        }
        Ctl::Link => {
            if let Some(ours) = get(|win| win.ours) {
                crate::tray::open(Path::new(&update::release_page(ours)));
            }
        }
        Ctl::Got => {
            if let Some(window) = window() {
                close(window);
            }
        }
    }
}

fn on_key(window: HWND, vk: VIRTUAL_KEY) {
    let _ = set(|win| win.last_input_was_a_key = true);
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match vk {
        VK_ESCAPE => close(window),
        VK_TAB => {
            let _ = set(|win| {
                let stops = tab_stops(win);
                let count = stops.len();
                let at = stops.iter().position(|stop| *stop == win.focus).unwrap_or(count - 1);
                win.focus = stops[if shift { (at + count - 1) % count } else { (at + 1) % count }];
            });
            scroll_the_focused_button_into_view();
        }
        VK_RETURN | VK_SPACE => {
            if let Some(focus) = get(|win| win.focus) {
                act(focus);
            }
        }
        VK_PRIOR | VK_NEXT => {
            let page = get(|win| win.card_area.1 - win.card_area.0 - 40.0).unwrap_or(0.0);
            scroll_by(if vk == VK_PRIOR { -page } else { page });
        }
        _ => repaint(),
    }
}

fn point(lp: LPARAM, scale: f32) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32 / scale, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / scale)
}

fn hit_at(win: &Win, (x, y): (f32, f32)) -> Option<Ctl> {
    let inside = |(hit_x, hit_y, hit_w, hit_h): Bx| x >= hit_x && x < hit_x + hit_w && y >= hit_y && y < hit_y + hit_h;
    let in_card_area_view = y >= win.card_area.0 && y < win.card_area.1;
    win.hits.iter().find(|hit| (!hit.group || in_card_area_view) && inside(hit.at)).map(|hit| hit.ctl)
}

fn bring_to_front(window: HWND, news: Vec<(Version, &'static [Card])>, opened_by_an_update: bool) {
    let _ = set(|win| {
        win.opened_by_an_update |= opened_by_an_update;
        if news.len() > win.news.len() {
            win.news = news;
        }
    });
    layout();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

fn register_class(program: HINSTANCE) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: program, lpszClassName: CLASS, hCursor: arrow, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let _fails_harmlessly_when_it_opens_again = unsafe { RegisterClassW(&class) };
}

fn show(news: Vec<(Version, &'static [Card])>, ours: Version, opened_by_an_update: bool) {
    if let Some(window) = window() {
        return bring_to_front(window, news, opened_by_an_update);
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
        Err(e) => return warn!("what's new: no window: {e}"),
    };
    if let Some(icon) = crate::tray::draw_icon() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize))) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let scale = unsafe { GetDpiForWindow(window) } as f32 / 96.0;
    let theme = theme();
    dark_title(window, &theme);
    ui::transitions(window, false);
    let (_, frame_h) = outer_size(window, CLIENT_W, 0.0);
    let fits = ((work.bottom - work.top) - frame_h) as f32 / scale;
    let mut win = Win {
        hwnd: window,
        scale,
        theme,
        fonts: Fonts::new(scale),
        news,
        ours,
        opened_by_an_update,
        scroll: 0.0,
        content: 0.0,
        card_area: (0.0, 0.0),
        hits: vec![],
        focus: Ctl::Got,
        last_input_was_a_key: false,
        hover: None,
        press: None,
        client_h: 0.0,
    };
    win.client_h = wanted_h(&win, fits);
    let client_h = win.client_h;
    WIN.set(Some(win));
    let (outer_w, outer_h) = outer_size(window, CLIENT_W, client_h);
    let (x, y) = ((work.left + work.right - outer_w) / 2, ((work.top + work.bottom - outer_h) / 2).max(work.top));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(window, None, x, y, outer_w, outer_h, SWP_NOZORDER | SWP_NOACTIVATE) };
    layout();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
    }
}

fn outer_size(window: HWND, client_w: f32, client_h: f32) -> (i32, i32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let dpi = unsafe { GetDpiForWindow(window) };
    let scale = dpi as f32 / 96.0;
    let mut rect = RECT { left: 0, top: 0, right: (client_w * scale).round() as i32, bottom: (client_h * scale).round() as i32 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { AdjustWindowRectExForDpi(&mut rect, STYLE, false, WINDOW_EX_STYLE(0), dpi) };
    (rect.right - rect.left, rect.bottom - rect.top)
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
        buffered(dc, 0, 0, client.right, client.bottom, |back| {
            let mut c = Canvas::new(back, true, win.scale, win.theme, &win.fonts);
            c.boxed((0.0, 0.0, client.right as f32 / win.scale + 1.0, client.bottom as f32 / win.scale + 1.0), 0.0, win.theme.b.bg, None);
            compose(&mut c, win, &settings::get());
        })
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let _ = unsafe { EndPaint(window, &paint) };
}

fn on_press(window: HWND, lp: LPARAM) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetCapture(window) };
    let _ = set(|win| {
        win.last_input_was_a_key = false;
        win.press = hit_at(win, point(lp, win.scale));
        if let Some(pressed) = win.press {
            win.focus = pressed;
        }
    });
    repaint();
}

fn on_mouse_move(window: HWND, lp: LPARAM) {
    let hover_changed = set(|win| {
        let hover = hit_at(win, point(lp, win.scale));
        std::mem::replace(&mut win.hover, hover) != hover
    }) == Some(true);
    if hover_changed {
        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let _ = unsafe { TrackMouseEvent(&mut track) };
        repaint();
    }
}

fn on_release(lp: LPARAM) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let _ = unsafe { ReleaseCapture() };
    let click = set(|win| {
        let pressed = win.press.take();
        let now = hit_at(win, point(lp, win.scale));
        (pressed.is_some() && pressed == now).then_some(pressed).flatten()
    })
    .flatten();
    if let Some(clicked) = click {
        act(clicked);
    }
    repaint();
}

fn follow_the_dpi(window: HWND, dpi: usize, suggested: RECT) {
    let scale = dpi as f32 / 96.0;
    let client_h = set(|win| {
        win.scale = scale;
        win.fonts = Fonts::new(scale);
        win.client_h
    })
    .unwrap_or(TALLEST_BEFORE_THE_CARDS_SCROLL);
    let (outer_w, outer_h) = outer_size(window, CLIENT_W, client_h);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(window, None, suggested.left, suggested.top, outer_w, outer_h, SWP_NOZORDER | SWP_NOACTIVATE) };
    layout();
}

fn follow_the_theme(window: HWND) {
    ui::refresh();
    let theme = theme();
    if set(|win| std::mem::replace(&mut win.theme, theme) != theme) == Some(true) {
        dark_title(window, &theme);
        layout();
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return LRESULT(1),
        WM_KEYDOWN => on_key(hwnd, VIRTUAL_KEY(wp.0 as u16)),
        WM_MOUSEWHEEL => scroll_by(-(((wp.0 >> 16) & 0xFFFF) as i16 as f32) / WHEEL_NOTCH * SCROLL_PER_NOTCH),
        WM_LBUTTONDOWN => on_press(hwnd, lp),
        WM_MOUSEMOVE => on_mouse_move(hwnd, lp),
        WM_MOUSELEAVE => {
            let _ = set(|win| win.hover = None);
            repaint();
        }
        WM_LBUTTONUP => on_release(lp),
        WM_SIZE => {
            if wp.0 as u32 != SIZE_MINIMIZED && set(|win| win.client_h = ((lp.0 >> 16) & 0xFFFF) as f32 / win.scale).is_some() {
                layout();
            }
        }
        WM_DESTROY => drop(WIN.with_borrow_mut(Option::take)),
        WM_DPICHANGED => {
            // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
            let suggested = unsafe { *(lp.0 as *const RECT) };
            follow_the_dpi(hwnd, wp.0 & 0xFFFF, suggested);
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            follow_the_theme(hwnd);
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(major: u16, minor: u16, patch: u16) -> Version {
        Version(major, minor, patch)
    }

    #[test]
    fn releases_to_show_lists_each_release_once_and_never_after_a_downgrade() {
        let ours = version(0, 9, 0);
        assert_eq!(releases_to_show(None, ours).len(), 1);
        assert_eq!(releases_to_show(Some(version(0, 8, 0)), ours)[0].0, ours);
        assert!(releases_to_show(Some(ours), ours).is_empty(), "seen: never again");
        assert!(releases_to_show(Some(version(9, 9, 9)), ours).is_empty(), "a downgrade opens nothing");
        assert!(releases_to_show(None, version(0, 8, 5)).is_empty(), "a des-k older than every release with cards");
        assert!(releases_to_show(Some(ours), version(0, 9, 1)).is_empty());
        assert_eq!(releases_to_show(Some(version(0, 8, 0)), version(0, 9, 1))[0].0, ours);
    }

    #[test]
    fn releases_to_show_come_newest_first_so_someone_two_releases_behind_reads_the_latest_at_the_top() {
        assert!(NEWS_OLDEST_FIRST.windows(2).all(|p| p[0].0 < p[1].0), "NEWS must stay oldest first");
        let all = releases_to_show(None, version(99, 0, 0));
        assert!(all.windows(2).all(|p| p[0].0 > p[1].0));
        assert_eq!(V0_9_0.len(), 5);
    }

    fn compose_measuring(win: &Win, settings: &Settings) -> Composed {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { GetDC(None) };
        let composed = compose(&mut Canvas::new(dc, false, win.scale, win.theme, &win.fonts), win, settings);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { ReleaseDC(None, dc) };
        composed
    }

    fn each_state(theme: Theme, scale: f32, f: &mut dyn FnMut(&str, &Win, &Settings)) {
        const NEXT: [Card; 1] = [Card { drawing: Drawing::Lands, title: "A card for 0.10.0", words: CardWords::Plain("Made up for this picture only, to show two releases at once."), button: "Open it", to: (Section::Apps, None) }];
        let plain = Settings::default();
        let no_key = Settings { back: vec![], ..Settings::default() };
        type Setup = fn(&mut Win);
        let states: Vec<(&str, &Settings, Setup)> = vec![
            ("updated", &plain, |_| {}),
            ("no-key-tab", &no_key, |win| {
                win.last_input_was_a_key = true;
                win.focus = Ctl::Card(3);
            }),
            ("two-releases", &plain, |win| win.news.insert(0, (Version(0, 10, 0), &NEXT as &[Card]))),
            ("sidebar", &plain, |win| win.opened_by_an_update = false),
            ("0.10.0", &plain, |win| {
                (win.news, win.ours) = (releases_to_show(Some(version(0, 9, 0)), version(0, 10, 0)), version(0, 10, 0));
            }),
        ];
        for (state_name, settings, setup) in &states {
            let mut win = Win {
                hwnd: HWND::default(), scale, theme, fonts: Fonts::new(scale), news: releases_to_show(None, version(0, 9, 0)), ours: version(0, 9, 0), opened_by_an_update: true,
                scroll: 0.0, content: 0.0, card_area: (0.0, 0.0), hits: vec![], focus: Ctl::Got, last_input_was_a_key: false, hover: None, press: None, client_h: 10_000.0,
            };
            setup(&mut win);
            let composed = compose_measuring(&win, settings);
            win.client_h = (composed.card_area.0 + composed.content + 8.0 + FOOTER_H).min(TALLEST_BEFORE_THE_CARDS_SCROLL);
            f(state_name, &win, settings);
        }
    }

    #[test]
    #[ignore]
    fn render_whats_new() {
        assert!(ui::canvas::gdiplus());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("whatsnew");
        std::fs::create_dir_all(&dir).unwrap();
        let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
        let runs: Vec<(&str, Theme, f32)> = vec![("light", ui::LIGHT, 1.0), ("dark", ui::DARK, 1.0), ("hc", night_sky, 1.0), ("light-150", ui::LIGHT, 1.5)];
        for (theme_name, theme, scale) in &runs {
            each_state(*theme, *scale, &mut |state_name, win, settings| {
                let (w_px, h_px) = ((CLIENT_W * scale).round() as i32, (win.client_h * scale).round() as i32);
                ui::tests::save_png(w_px, h_px, &dir.join(format!("{state_name}-{theme_name}.png")), |dc| {
                    let mut c = Canvas::new(dc, true, *scale, *theme, &win.fonts);
                    c.boxed((0.0, 0.0, CLIENT_W + 1.0, win.client_h + 1.0), 0.0, theme.b.bg, None);
                    compose(&mut c, win, settings);
                });
            });
        }
    }

    #[test]
    #[ignore]
    fn snapshot_whats_new() {
        use std::fmt::Write;
        assert!(ui::canvas::gdiplus());
        let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
        let mut got = String::new();
        for (theme_name, theme) in [("light", ui::LIGHT), ("hc", night_sky)] {
            each_state(theme, 1.0, &mut |state_name, win, settings| {
                let composed = compose_measuring(win, settings);
                let _ = writeln!(got, "== {state_name} {theme_name}");
                for hit in &composed.hits {
                    let _ = writeln!(got, "hit {:?} {} {}", hit.ctl, hit.group, crate::snapshot::dip_box_to_a_tenth(hit.at));
                }
            });
        }
        crate::snapshot::check("whats_new", &got);
    }
}
