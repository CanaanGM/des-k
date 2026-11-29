use super::*;
use super::recording::{Rec, start_rec};
use super::rows::spelled;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Menu {
    pub(crate) row: usize,
    pub(crate) times: u8,
    pub(crate) digit_family: Option<usize>,
    pub(crate) picker_at: Bx,
    pub(crate) focus: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Does {
    Set(Option<Action>),
    RecordCombo,
    OpenFamily(usize),
    OpenTwiceMenu,
}

pub(crate) const DESK_COLUMN: u8 = 0;
pub(crate) const WINDOWS_AND_MEDIA_COLUMN: u8 = 1;
pub(crate) const FOOTER: u8 = 2;
pub(crate) const DONE_TWICE_LINE: u8 = 3;

pub(crate) struct Line {
    pub(crate) text: String,
    pub(crate) col: u8,
    pub(crate) does: Does,
    pub(crate) on: bool,
    pub(crate) default: bool,
}

type Family = fn(usize) -> Action;
pub(crate) const FAMILIES: [(&str, Family); 3] = [("Go to workspace", Action::Jump), ("Send window to", |i| Action::SendTo(i, true)), ("Send window to … and stay", |i| Action::SendTo(i, false))];

const NO_TWICE: &str = "No twice action";
const TWICE_NOTHING: &str = "Nothing (still waits)";

pub(crate) fn once_label(a: Action) -> String {
    match a {
        Action::Combo(c) => format!("Types {}", spelled(&crate::hints::rows::caps(&c))),
        a => crate::hints::rows::action_name(a),
    }
}

pub(crate) fn twice_label(a: Option<Action>) -> String {
    match a {
        None => NO_TWICE.into(),
        Some(Action::Nothing) => TWICE_NOTHING.into(),
        Some(a) => once_label(a),
    }
}

fn shorter_menu_name(a: Action) -> String {
    match a {
        Action::Send(d, follow) => format!("Send window to {}{}", if d < 0 { "previous" } else { "next" }, if follow { "" } else { " and stay" }),
        a => once_label(a),
    }
}

fn is_desk_action(a: Action) -> bool {
    matches!(a, Action::Switch(_) | Action::Back | Action::Send(..) | Action::Jump(_) | Action::SendTo(..) | Action::Finder | Action::Overview | Action::Pin)
}

pub(crate) fn menu_lines(m: &Menu, s: &Settings) -> Vec<Line> {
    let (fingers, motion) = settings::GESTURE_ROWS[m.row];
    let now = s.rule(fingers, motion, m.times);
    let default = DEFAULTS.rule(fingers, motion, m.times);
    let line = |text: String, col: u8, does: Does, a: Option<Action>| Line { text, col, does, on: now == a, default: default == a && a.is_some() };
    let mut out = vec![];
    if let Some(f) = m.digit_family {
        let (_, make) = FAMILIES[f];
        for i in 0..9 {
            let a = make(i);
            out.push(line(once_label(a), DESK_COLUMN, Does::Set(Some(a)), Some(a)));
        }
        return out;
    }
    let named: Vec<Action> = settings::actions().filter(|a| *a != Action::Nothing).collect();
    let moving_then_finder_and_overview_then_sending = [Action::Switch(1), Action::Switch(-1), Action::Back, Action::Overview, Action::Finder, Action::Send(1, true), Action::Send(-1, true), Action::Send(1, false), Action::Send(-1, false), Action::Pin];
    for a in moving_then_finder_and_overview_then_sending {
        out.push(line(shorter_menu_name(a), DESK_COLUMN, Does::Set(Some(a)), Some(a)));
    }
    for (i, (name, make)) in FAMILIES.iter().enumerate() {
        let on = (0..9).any(|k| now == Some(make(k)));
        out.push(Line { text: name.to_string(), col: DESK_COLUMN, does: Does::OpenFamily(i), on, default: (0..9).any(|k| default == Some(make(k))) });
    }
    for a in named.iter().filter(|a| !is_desk_action(**a)) {
        out.push(line(shorter_menu_name(*a), WINDOWS_AND_MEDIA_COLUMN, Does::Set(Some(*a)), Some(*a)));
    }
    let combo = match now {
        Some(Action::Combo(c)) => format!("Key combo… ({})", spelled(&crate::hints::rows::caps(&c))),
        _ => "Key combo…".into(),
    };
    out.push(Line { text: combo, col: FOOTER, does: Does::RecordCombo, on: matches!(now, Some(Action::Combo(_))), default: false });
    if m.times == 1 {
        let no_once_rule_shows_nothing = now.is_none() || now == Some(Action::Nothing);
        out.push(Line { text: "Nothing".into(), col: FOOTER, does: Does::Set(Some(Action::Nothing)), on: no_once_rule_shows_nothing, default: default == Some(Action::Nothing) });
        let twice = twice_label(s.rule(fingers, motion, 2));
        out.push(Line { text: format!("Done twice: {twice}"), col: DONE_TWICE_LINE, does: Does::OpenTwiceMenu, on: false, default: false });
    } else {
        out.push(line(NO_TWICE.into(), FOOTER, Does::Set(None), None));
        out.push(line(TWICE_NOTHING.into(), FOOTER, Does::Set(Some(Action::Nothing)), Some(Action::Nothing)));
    }
    out
}

struct MenuBox {
    mx: f32,
    my: f32,
    mw: f32,
    mh: f32,
    colw: f32,
    rows: f32,
    small: bool,
}

impl Ctx<'_, '_> {
    pub(super) fn draw_menu_card(&mut self, (mx, my, mw, mh): Bx, title: &str) {
        let t = self.cx.c.t;
        let b = t.b;
        self.cx.c.fill_rr((mx - 1.0, my - 1.0, mw + 2.0, mh + 2.0), 9.0, op(if t.hc { b.tx } else { mix(b.bg, b.tx, 0.10) }));
        if !t.hc {
            self.cx.c.fill_rr((mx, my + 4.0, mw, mh), 8.0, ui::color::alpha(0, 0.08));
        }
        self.cx.c.fill_rr((mx, my, mw, mh), 8.0, op(b.card));
        self.cx.c.text(mx + 14.0, my + 4.0, 24.0, title, F::SmallBold, b.tx2);
    }

    pub(super) fn draw_menu_line_back(&mut self, ctl: Ctl, (x, y, w): (f32, f32, f32), on: bool, focused: bool) -> u32 {
        let t = self.cx.c.t;
        let b = t.b;
        let hot = self.cx.hovered(ctl) || focused;
        let (fill, ink, check) = match () {
            _ if on && t.hc => (Some(b.hi), b.on_acc, b.on_acc),
            _ if on => (Some(b.track), b.tx, b.acc),
            _ if hot => (Some(mix(b.card, b.tx, 0.05)), b.tx, b.acc),
            _ => (None, b.tx, b.acc),
        };
        if let Some(f) = fill {
            self.cx.c.fill_rr((x, y, w, 28.0), 4.0, op(f));
        }
        if on {
            self.cx.icon(x + 10.0, y, 28.0, I_OK, F::IconSmall, check);
        }
        ink
    }

    pub(super) fn ring_and_hit_menu_line(&mut self, ctl: Ctl, (x, y, w): (f32, f32, f32), focused: bool) {
        if focused {
            self.cx.c.stroke_rr((x + 1.0, y + 1.0, w - 2.0, 26.0), 4.0, 2.0, op(self.cx.c.t.b.tx));
        }
        self.cx.hit(ctl, (x, y, w, 28.0), IN_OPEN_MENU);
    }

    fn menu_box(&self, m: &Menu, lines: &[Line]) -> MenuBox {
        let small = m.digit_family.is_some();
        let mw = if small { 272.0 } else { 480.0 };
        let colw = if small { mw - 8.0 } else { (mw - 8.0 - 4.0) / 2.0 };
        let n0 = lines.iter().filter(|l| l.col == DESK_COLUMN).count();
        let n1 = lines.iter().filter(|l| l.col == WINDOWS_AND_MEDIA_COLUMN).count();
        let rows = n0.max(n1) as f32;
        let feet = lines.iter().any(|l| l.col == FOOTER) as u8 as f32 + lines.iter().any(|l| l.col == DONE_TWICE_LINE) as u8 as f32;
        let mh = 4.0 + 24.0 + if small { 0.0 } else { 24.0 } + rows * 28.0 + feet * (9.0 + 28.0) + 4.0;
        let chosen = lines.iter().position(|l| l.on && l.col < FOOTER);
        let chosen_line_over_the_picker = chosen.map_or(0.0, |i| {
            let l = &lines[i];
            let k = lines.iter().take(i).filter(|x| x.col == l.col).count();
            4.0 + 24.0 + if small { 0.0 } else { 24.0 } + k as f32 * 28.0
        });
        let my = (m.picker_at.1 - chosen_line_over_the_picker).clamp(8.0, (self.w.client_h - mh - 8.0).max(8.0));
        let mx = m.picker_at.0.min(self.w.client_w - mw - 16.0).max(SIDE_LIST_W);
        MenuBox { mx, my, mw, mh, colw, rows, small }
    }

    fn draw_gesture_line(&mut self, i: usize, l: &Line, (x, y, w): (f32, f32, f32), focused: bool) {
        let ctl = Ctl::Item(i);
        let b = self.cx.c.t.b;
        let ink = self.draw_menu_line_back(ctl, (x, y, w), l.on, focused);
        let tx = x + 30.0;
        let more = matches!(l.does, Does::OpenFamily(_) | Does::OpenTwiceMenu);
        let room = w - 30.0 - 6.0 - if l.default { 52.0 } else { 0.0 } - if more { 16.0 } else { 0.0 };
        let shown = self.cx.c.fit(&l.text, F::Body, room);
        self.cx.c.text(tx, y, 28.0, &shown, F::Body, ink);
        let mut rx = x + w - 10.0;
        if more {
            let cw = self.cx.c.width(I_MORE, F::IconTiny);
            rx -= cw;
            self.cx.icon(rx, y, 28.0, I_MORE, F::IconTiny, b.tx2);
            rx -= 6.0;
        }
        if l.default {
            let dw = self.cx.c.width("Default", F::Small);
            self.cx.c.text(rx - dw, y, 28.0, "Default", F::Small, b.tx2);
        }
        self.ring_and_hit_menu_line(ctl, (x, y, w), focused);
    }

    pub(super) fn menu(&mut self) {
        let Some(m) = self.w.menu else { return };
        let b = self.cx.c.t.b;
        let lines = menu_lines(&m, self.s);
        let (fingers, motion) = settings::GESTURE_ROWS[m.row];
        let dir = if motion == Motion::Tap { "tap".to_string() } else { format!("swipe {}", motion.word()) };
        let head = match m.digit_family {
            Some(f) => FAMILIES[f].0.to_string(),
            None if m.times == 2 => format!("{fingers} fingers, {dir}, done twice"),
            None => format!("{fingers} fingers, {dir}"),
        };
        let MenuBox { mx, my, mw, mh, colw, rows, small } = self.menu_box(&m, &lines);
        self.draw_menu_card((mx, my, mw, mh), &head);
        let mut ys = [my + 28.0; 2];
        if !small {
            self.cx.c.text(mx + 14.0, my + 28.0, 24.0, "des-k", F::SmallBold, b.tx2);
            self.cx.c.text(mx + 4.0 + colw + 4.0 + 10.0, my + 28.0, 24.0, "Windows and media", F::SmallBold, b.tx2);
            ys = [my + 52.0; 2];
        }
        let foot_y = my + 4.0 + 24.0 + if small { 0.0 } else { 24.0 } + rows * 28.0;
        let mut fx = 0.0;
        let mut drew_rule = [false; 2];
        for (i, l) in lines.iter().enumerate() {
            let at = match l.col {
                DESK_COLUMN | WINDOWS_AND_MEDIA_COLUMN => {
                    let c = l.col as usize;
                    let y = ys[c];
                    ys[c] += 28.0;
                    (mx + 4.0 + c as f32 * (colw + 4.0), y, colw)
                }
                c => {
                    let row = (c - FOOTER) as usize;
                    let y = foot_y + row as f32 * 37.0 + 9.0;
                    if !drew_rule[row] {
                        self.cx.c.rule(mx + 4.0, y - 5.0, mw - 8.0, op(b.line));
                        drew_rule[row] = true;
                        fx = 0.0;
                    }
                    let per = lines.iter().filter(|x| x.col == c).count() as f32;
                    let w = (mw - 8.0 - 4.0 * (per - 1.0)) / per;
                    let x = mx + 4.0 + fx;
                    fx += w + 4.0;
                    (x, y, w)
                }
            };
            let focused = self.w.last_input_was_a_key && m.focus == i;
            self.draw_gesture_line(i, l, at, focused);
        }
        self.cx.hit(Ctl::Item(BETWEEN_MENU_LINES), (mx, my, mw, mh), IN_OPEN_MENU);
    }
}

pub(super) fn set_gesture(row: usize, times: u8, action: Option<Action>) {
    if let Some(edit) = gesture_edit(row, times, action) {
        commit(edit, "Gestures");
    }
}

pub(crate) fn gesture_edit(row: usize, times: u8, action: Option<Action>) -> Option<Edit> {
    let s = settings::get();
    let (fingers, motion) = settings::GESTURE_ROWS[row];
    let now = s.rule(fingers, motion, times);
    let already_written = times == 2 || now.is_some();
    if now == action && already_written {
        return None;
    }
    Some(Edit::Gestures(settings::full_map(|f, m, t| if (f, m, t) == (fingers, motion, times) { action } else { s.rule(f, m, t) })))
}

pub(super) fn open_menu(row: usize, times: u8, digit_family: Option<usize>) {
    let Some(picker_at) = get(|w| w.hits.iter().find(|h| h.ctl == Ctl::Picker(row)).map(|h| h.at)).flatten() else { return };
    let m = Menu { row, times, digit_family, picker_at, focus: 0 };
    let focus = menu_lines(&m, &settings::get()).iter().position(|l| l.on).unwrap_or(0);
    let _ = set(|w| w.menu = Some(Menu { focus, ..m }));
    layout();
}

pub(super) fn close_menu() {
    let _ = set(|w| {
        w.menu = None;
        w.chooser = None;
    });
    layout();
}

pub(super) fn menu_open(w: &Win) -> bool {
    w.menu.is_some() || w.chooser.is_some() || w.pick.is_some()
}

pub(super) fn choose(i: usize) {
    let Some(m) = get(|w| w.menu).flatten() else { return };
    let lines = menu_lines(&m, &settings::get());
    let Some(l) = lines.get(i) else { return };
    match l.does {
        Does::Set(a) => {
            close_menu();
            set_gesture(m.row, m.times, a);
        }
        Does::RecordCombo => start_rec(Rec::Gesture { row: m.row, times: m.times }),
        Does::OpenFamily(f) => open_menu(m.row, m.times, Some(f)),
        Does::OpenTwiceMenu => open_menu(m.row, 2, None),
    }
}

#[cfg(test)]
mod tests;
