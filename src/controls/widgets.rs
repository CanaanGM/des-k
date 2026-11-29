use super::{Ctx, Id, NoteSpec, P, Screen, Style, Tone};
use crate::ui::{self, canvas::Bx, color::{mix, op}, fonts::F};
use windows::Win32::Graphics::GdiPlus::DashStyleDash;
use windows::Win32::UI::Accessibility::{UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_HyperlinkControlTypeId};

const ICON_WARNING: &str = "\u{E7BA}";
const ICON_ADD: &str = "\u{E710}";
const ICON_MINUS: &str = "\u{E738}";
const ROW_LEAST_HEIGHT: f32 = 52.0;

impl<C: Id, E: Copy> Ctx<'_, '_, C, E> {
    pub(crate) fn cue(&self, (x, y, w, h): Bx, ink: u32) {
        self.c.stroke_rr((x + 0.75, y + 0.75, w - 1.5, h - 1.5), 3.25, 1.5, ui::color::alpha(ink, 0.6));
    }

    pub(crate) fn ring(&self, (x, y, w, h): Bx, r: f32, ctl: C) {
        if self.focused(ctl) {
            self.c.stroke_rr((x - 3.0, y - 3.0, w + 6.0, h + 6.0), r + 3.0, 2.0, op(self.c.t.b.tx));
        }
    }

    pub(crate) fn icon(&self, x: f32, y: f32, lh: f32, icon: &str, f: F, color: u32) {
        self.c.text(x, y, lh, icon, f, color);
    }

    pub(crate) fn field(&self, (x, y, w, h): Bx, fill: u32, ring: Option<u32>) {
        let b = self.c.t.b;
        match ring {
            Some(ring) => {
                self.c.fill_rr((x, y, w, h), 6.0, op(ring));
                self.c.fill_rr((x + 2.0, y + 2.0, w - 4.0, h - 4.0), 4.0, op(fill));
            }
            None if self.c.t.hc => self.c.boxed((x, y, w, h), 6.0, fill, Some(b.line)),
            None => {
                self.c.fill_rr((x, y, w, h), 6.0, op(b.tx3));
                self.c.fill_rr((x, y, w, h - 1.0), 6.0, op(b.line));
                self.c.fill_rr((x + 1.0, y + 1.0, w - 2.0, h - 3.0), 5.0, op(fill));
            }
        }
    }

    fn label_inset(&self) -> f32 {
        if self.style == Style::FirstRun { 15.0 } else { 14.0 }
    }

    pub(crate) fn btn_w(&self, label: &str, icon: Option<&str>) -> f32 {
        self.c.width(label, F::Body) + 2.0 * self.label_inset() + icon.map_or(0.0, |_| 18.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn button(&mut self, ctl: C, x: f32, y: f32, label: &str, icon: Option<&str>, not_in_use: bool, group: E) -> f32 {
        let b = self.c.t.b;
        let w = self.btn_w(label, icon);
        let greyed = not_in_use || (self.read_only && ctl.writes_settings());
        let fill = if self.hovered(ctl) && !greyed { mix(b.card, b.tx, 0.05) } else { b.card };
        match self.style {
            Style::Settings => self.field((x, y, w, 32.0), fill, None),
            Style::FirstRun => self.c.boxed((x, y, w, 32.0), 6.0, fill, Some(b.line)),
        }
        let ink = if greyed { b.tx3 } else { b.tx };
        let mut label_x = x + self.label_inset();
        if let Some(icon) = icon {
            self.icon(label_x, y, 32.0, icon, F::IconSmall, ink);
            label_x += 18.0;
        }
        self.c.text(label_x, y, 32.0, label, F::Body, ink);
        self.ring((x, y, w, 32.0), 6.0, ctl);
        self.hit(ctl, (x, y, w, 32.0), group);
        self.say(ctl, UIA_ButtonControlTypeId, label, "", greyed, (None, None));
        w
    }

    pub(crate) fn primary(&mut self, ctl: C, x: f32, y: f32, label: &str, group: E) -> f32 {
        let b = self.c.t.b;
        let w = self.btn_w(label, None);
        let hot = self.hovered(ctl);
        self.c.fill_rr((x, y, w, 32.0), 6.0, op(if hot && !self.c.t.hc { mix(b.acc, b.tx, 0.12) } else { b.acc }));
        self.c.text(x + self.label_inset(), y, 32.0, label, F::Body, b.on_acc);
        self.ring((x, y, w, 32.0), 6.0, ctl);
        self.hit(ctl, (x, y, w, 32.0), group);
        self.say(ctl, UIA_ButtonControlTypeId, label, "", false, (None, None));
        w
    }

    pub(crate) fn switch_w(&self, on: bool) -> f32 {
        self.c.width(if on { "On" } else { "Off" }, F::Body) + 10.0 + 40.0
    }

    pub(crate) fn switch(&mut self, ctl: C, x: f32, y: f32, on: bool, not_in_use: bool, say: Option<(&str, &str)>) {
        let b = self.c.t.b;
        let label = if on { "On" } else { "Off" };
        let label_w = self.c.width(label, F::Body);
        self.c.text(x, y, 20.0, label, F::Body, b.tx2);
        let (track_x, greyed) = (x + label_w + 10.0, self.read_only || not_in_use);
        let track = (track_x, y, 40.0, 20.0);
        if on {
            self.c.fill_rr(track, 10.0, op(if greyed { b.tx3 } else { b.acc }));
            self.c.circle(track_x + 30.0, y + 10.0, 6.0, Some(op(b.on_acc)), None);
        } else {
            let fill = if self.hovered(ctl) && !greyed { mix(b.card, b.tx, 0.06) } else { b.card };
            self.c.boxed(track, 10.0, fill, Some(if greyed { b.tx3 } else { b.tx2 }));
            self.c.circle(track_x + 10.0, y + 10.0, 6.0, Some(op(if greyed { b.tx3 } else { b.tx2 })), None);
        }
        self.ring(track, 10.0, ctl);
        self.hit(ctl, (x, y - 6.0, label_w + 50.0, 32.0), self.group);
        if let Some((name, help)) = say {
            self.say(ctl, UIA_CheckBoxControlTypeId, name, help, greyed, (Some(on), None));
        }
    }

    pub(crate) fn stepper_w(&self, text: &str) -> f32 {
        64.0 + (self.c.width(text, F::Body) + 16.0).max(56.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stepper(&mut self, (stop, minus, plus): (Option<C>, C, C), x: f32, y: f32, (num, unit): (String, String), (down, up): (bool, bool), not_in_use: bool, follows_a_default: bool, say: Option<(&str, &str)>) {
        let b = self.c.t.b;
        let (num_w, unit_w) = (self.c.width(&num, F::Body), self.c.width(&unit, F::Small));
        let first_run = self.style == Style::FirstRun;
        let w = 64.0 + (num_w + unit_w + if first_run { 8.0 } else { 16.0 }).max(56.0);
        if first_run {
            self.c.boxed((x, y, w, 32.0), 6.0, b.card, Some(if not_in_use && self.c.t.hc { b.tx3 } else { b.line }));
        } else {
            self.field((x, y, w, 32.0), b.card, None);
        }
        let middle = w - 64.0;
        let num_x = x + 32.0 + (middle - num_w - unit_w) / 2.0;
        let greyed = not_in_use || self.read_only;
        self.c.text(num_x, y, 32.0, &num, F::Body, if greyed { b.tx3 } else if follows_a_default { b.tx2 } else { b.tx });
        self.c.text(num_x + num_w, y, 32.0, &unit, F::Small, if greyed { b.tx3 } else { b.tx2 });
        for (ctl, button_x, icon, can_step, what) in [(minus, x, ICON_MINUS, down, "Less"), (plus, x + w - 32.0, ICON_ADD, up, "More")] {
            let live = can_step && !greyed;
            if self.hovered(ctl) && live {
                self.c.fill_rr((button_x + 4.0, y + 4.0, 24.0, 24.0), 4.0, op(mix(b.card, b.tx, 0.08)));
            }
            let icon_w = self.c.width(icon, F::IconTiny);
            self.icon(button_x + (32.0 - icon_w) / 2.0, y, 32.0, icon, F::IconTiny, if live { b.tx } else { b.tx3 });
            if stop.is_none() && self.focused(ctl) {
                self.c.stroke_rr((button_x + 1.0, y + 1.0, 30.0, 30.0), 5.0, 2.0, op(b.tx));
            }
            self.hit(ctl, (button_x, y, 32.0, 32.0), self.group);
            if let Some((title, help)) = say {
                self.say(ctl, UIA_ButtonControlTypeId, &format!("{what}: {title}"), help, greyed, (None, Some(format!("{num}{unit}"))));
            }
        }
        if let Some(stop) = stop {
            self.ring((x, y, w, 32.0), 6.0, stop);
        }
    }

    pub(crate) fn seg_w(&self, words: &[&str]) -> f32 {
        4.0 + words.iter().map(|l| self.c.width(l, F::Small) + 20.0).sum::<f32>() + 2.0 * (words.len() as f32 - 1.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn seg(&mut self, x: f32, y: f32, words: &[&str], chosen: Option<usize>, not_in_use: bool, ctl: impl Fn(usize) -> C, stop: C, say: Option<(&str, &str)>) {
        let b = self.c.t.b;
        let w = self.seg_w(words);
        self.c.boxed((x, y, w, 28.0), 6.0, b.track, Some(b.line));
        let greyed = not_in_use || self.read_only;
        let mut word_x = x + 2.0;
        for (i, label) in words.iter().enumerate() {
            let word_w = self.c.width(label, F::Small) + 20.0;
            let bx = (word_x, y + 2.0, word_w, 24.0);
            let is_chosen = chosen == Some(i) && !not_in_use;
            let ink = if is_chosen {
                if self.c.t.hc {
                    self.c.fill_rr(bx, 4.0, op(if self.read_only { b.tx3 } else { b.hi }));
                    b.on_acc
                } else {
                    let edge = if self.style == Style::FirstRun { b.line } else { b.tx3 };
                    self.c.fill_rr((bx.0 - 1.0, bx.1 - 1.0, bx.2 + 2.0, bx.3 + 2.0), 5.0, op(edge));
                    self.c.fill_rr(bx, 4.0, op(b.hi));
                    if self.read_only { b.tx3 } else { b.tx }
                }
            } else {
                if self.hovered(ctl(i)) && !greyed {
                    self.c.fill_rr(bx, 4.0, op(mix(b.track, b.tx, 0.06)));
                }
                if greyed { b.tx3 } else { b.tx2 }
            };
            self.c.text(word_x + 10.0, y + 2.0, 24.0, label, if is_chosen { F::SmallBold } else { F::Small }, ink);
            self.hit(ctl(i), bx, self.group);
            word_x += word_w + 2.0;
        }
        self.ring((x, y, w, 28.0), 6.0, stop);
        if let Some((name, help)) = say {
            let shown = chosen.and_then(|i| words.get(i)).copied().unwrap_or("");
            self.say(stop, UIA_ComboBoxControlTypeId, name, help, greyed, (None, Some(shown.to_string())));
        }
    }

    pub(crate) fn caption(&mut self, x: f32, y: f32, w: f32, pieces: &[P<C>]) -> f32 {
        let b = self.c.t.b;
        let (mut runs, mut first_run_of_piece): (Vec<(&str, F, u32)>, Vec<usize>) = (vec![], vec![]);
        for piece in pieces {
            first_run_of_piece.push(runs.len());
            match piece {
                P::T(s) => runs.push((s.as_str(), F::Small, b.tx2)),
                P::Why(s) => runs.push((s.as_str(), F::Small, b.tx)),
                P::Link(s, _) => runs.push((s.as_str(), F::SmallBold, b.link)),
                P::Mono(s) => runs.push((s.as_str(), F::Mono, b.tx2)),
                P::Warn(s) => {
                    runs.push((ICON_WARNING, F::IconTiny, b.warn));
                    runs.push((s.as_str(), F::Small, b.warn));
                }
                P::Icon(s, color) => runs.push((*s, F::IconSmall, *color)),
            }
        }
        let (h, boxes) = self.c.para_boxes(x, y, w, 16.0, &runs);
        for (piece, &run) in pieces.iter().zip(&first_run_of_piece) {
            let P::Link(text, ctl) = piece else { continue };
            let link_boxes = &boxes[run];
            for &(bx, by, bw, bh) in link_boxes {
                if self.hovered(*ctl) || self.c.t.hc {
                    self.c.rule(bx, by + bh - 2.0, bw, op(b.link));
                }
                self.hit(*ctl, (bx - 2.0, by, bw + 4.0, bh), self.group);
            }
            if let Some(&first) = link_boxes.first() {
                self.ring((first.0 - 1.0, first.1, first.2 + 2.0, first.3), 2.0, *ctl);
            }
            self.say(*ctl, UIA_HyperlinkControlTypeId, text.trim(), "", false, (None, None));
        }
        h
    }

    pub(crate) fn label_h(&mut self, w: f32, title: &str, cap: &[P<C>]) -> f32 {
        self.measured(|c| c.label(0.0, 0.0, w, title, cap))
    }

    pub(crate) fn label(&mut self, x: f32, y: f32, w: f32, title: &str, cap: &[P<C>]) -> f32 {
        let b = self.c.t.b;
        let mut h = 0.0;
        if !title.is_empty() {
            h += self.c.para(x, y, w, 20.0, &[(title, F::Bold, b.tx)]);
        }
        if !cap.is_empty() {
            h += self.caption(x, y + h, w, cap);
        }
        h
    }

    pub(crate) fn chip(&mut self, x: f32, y: f32, icon: &str, text: &str) {
        let b = self.c.t.b;
        let w = 10.0 + 12.0 + 6.0 + self.c.width(text, F::Small) + 10.0;
        let (fill, edge, icon_ink) = if self.c.t.hc { (b.card, b.tx, b.tx) } else { (mix(b.card, b.acc_b, 0.10), mix(b.card, b.acc_b, 0.30), b.acc_b) };
        self.c.boxed((x, y, w, 24.0), 12.0, fill, Some(edge));
        self.icon(x + 10.0, y, 24.0, icon, F::IconSmall, icon_ink);
        self.c.text(x + 28.0, y, 24.0, text, F::Small, b.tx);
    }

    fn tone_color(&self, tone: Tone) -> u32 {
        let b = self.c.t.b;
        match tone {
            Tone::Info => b.tx2,
            Tone::Warn => b.warn,
            Tone::Good => b.good,
            Tone::Rec => b.acc,
        }
    }

    pub(crate) fn note_body(&mut self, x: f32, y: f32, w: f32, n: &NoteSpec<C, E>) -> f32 {
        let tone = self.tone_color(n.tone);
        let b = self.c.t.b;
        self.icon(x, y + 2.0, 16.0, n.icon, F::Icon, tone);
        let buttons_w: f32 = n.buttons.iter().map(|(_, l)| self.btn_w(l, None) + 8.0).sum();
        let beside = buttons_w > 0.0 && buttons_w < w * if self.style == Style::FirstRun { 0.42 } else { 0.4 };
        let text_x = x + 28.0;
        let text_w = if beside { w - 28.0 - buttons_w - 4.0 } else { w - 28.0 };
        let mut h = if n.title.is_empty() { 2.0 } else { self.c.para(text_x, y, text_w, 20.0, &[(&n.title, F::Bold, b.tx)]) };
        if !n.lines.is_empty() {
            h += self.caption(text_x, y + h, text_w, &n.lines);
        }
        if buttons_w > 0.0 {
            let buttons_y = if beside { y + ((h - 32.0) / 2.0).max(0.0) } else { y + h + 8.0 };
            let mut button_x = if beside { x + w - buttons_w + 8.0 } else { text_x };
            for (ctl, label) in &n.buttons {
                button_x += self.button(*ctl, button_x, buttons_y, label, None, false, n.group) + 8.0;
            }
            h = if beside { h.max(32.0) } else { h + 8.0 + 32.0 };
        }
        h
    }

    pub(crate) fn note(&mut self, x: f32, y: f32, w: f32, n: &NoteSpec<C, E>) -> f32 {
        let h = self.measured(|c| c.note_body(x + 12.0, y + 10.0, w - 24.0, n)) + 20.0;
        let b = self.c.t.b;
        self.c.boxed((x, y, w, h), 6.0, b.card, Some(b.line));
        self.note_body(x + 12.0, y + 10.0, w - 24.0, n);
        h
    }

    pub(crate) fn in_note(&mut self, x: f32, y: f32, w: f32, n: &NoteSpec<C, E>) -> f32 {
        let b = self.c.t.b;
        if self.style == Style::FirstRun {
            let mut dx = 0.0;
            while dx < w {
                self.c.fill_rr((x + dx, y, 3.0f32.min(w - dx), 1.0), 0.0, op(b.line));
                dx += 6.0;
            }
        } else if self.c.draw {
            self.c.stroke_dash((x, y, w, 0.0), 0.0, 1.0, op(b.line), DashStyleDash);
        }
        10.0 + self.note_body(x, y + 10.0, w, n) + 2.0
    }
}

pub(crate) trait Cards<'a, 'f: 'a>: Screen<'a, 'f> {
    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, y: f32, title: &str, cap: &[P<Self::C>], (control_w, control_h): (f32, f32), control: impl FnOnce(&mut Self, f32, f32), note: Option<&NoteSpec<Self::C, Self::E>>) -> f32 {
        let (x0, column_w) = self.column();
        let (x, w) = (x0 + 16.0, column_w - 32.0);
        let label_w = if control_w > 0.0 { w - control_w - 16.0 } else { w };
        let label_h = self.cx().label_h(label_w, title, cap);
        let top = label_h.max(control_h).max(ROW_LEAST_HEIGHT - 16.0);
        control(self, x + w - control_w, y + 8.0 + (top - control_h) / 2.0);
        self.cx().label(x, y + 8.0 + (top - label_h) / 2.0, label_w, title, cap);
        let mut h = 8.0 + top;
        if let Some(n) = note {
            h += 6.0 + self.cx().in_note(x, y + h + 6.0, w, n);
        }
        h + 8.0
    }

    fn sep(&mut self, y: f32) {
        let (x0, column_w) = self.column();
        let c = &self.cx().c;
        c.rule(x0 + 1.0, y, column_w - 2.0, op(c.t.b.line));
    }

    fn card(&mut self, y: f32, body: impl Fn(&mut Self, f32) -> f32) -> f32 {
        let h = self.measured(|c| body(c, y));
        let (x0, column_w) = self.column();
        let c = &self.cx().c;
        let b = c.t.b;
        c.boxed((x0, y, column_w, h), 8.0, b.card, Some(b.line));
        body(self, y);
        if self.cx().style == Style::FirstRun {
            self.cx().c.stroke_rr((x0 + 0.5, y + 0.5, column_w - 1.0, h - 1.0), 8.0, 1.0, op(b.line));
        }
        h
    }

    fn header(&mut self, y: f32, title: &str, fingers: Option<u8>, cap: &str) -> f32 {
        let (x0, column_w) = self.column();
        let c = &self.cx().c;
        let b = c.t.b;
        let tint = if c.t.hc { b.card } else { mix(b.card, b.acc_a, 0.09) };
        c.fill_rr((x0 + 1.0, y + 1.0, column_w - 2.0, 36.0), 7.0, op(tint));
        c.fill_rr((x0 + 1.0, y + 20.0, column_w - 2.0, 17.0), 0.0, op(tint));
        c.rule(x0 + 1.0, y + 37.0, column_w - 2.0, op(b.line));
        let mut x = x0 + 16.0;
        if let Some(fingers) = fingers {
            c.circle(x + 11.0, y + 19.0, 11.0, Some(op(b.acc_b)), None);
            let digit = fingers.to_string();
            let digit_w = c.width(&digit, F::SmallBold);
            c.text(x + 11.0 - digit_w / 2.0, y + 8.0, 22.0, &digit, F::SmallBold, b.on_acc_b);
            x += 32.0;
        }
        c.text(x, y + 8.0, 22.0, title, F::Bold, b.tx);
        if !cap.is_empty() {
            let cap_w = c.width(cap, F::Small);
            c.text(x0 + column_w - 16.0 - cap_w, y + 8.0, 22.0, cap, F::Small, b.tx2);
        }
        38.0
    }
}

impl<'a, 'f: 'a, S: Screen<'a, 'f>> Cards<'a, 'f> for S {}
