use super::*;
use super::pad::{PadView, pad_view};
use super::steps::{Field, Held, MORE_KEYS_ONLY_DES_K_HAS, Rec, Step, TAKES, TRIES, Take, TryRow, field_of_key, field_of_recording, field_title, held, how_to_try, keys_in_words, shown_key_caps, steps_shown, take_caption, what_to_press};

pub(super) type P = controls::P<Ctl>;
pub(super) type NoteSpec = controls::NoteSpec<Ctl, u8>;

const KEY_CAP_H: f32 = 22.0;
const KEY_FIELD_H: f32 = 32.0;

pub(super) struct Out {
    pub(super) hits: Vec<Hit>,
    pub(super) content: f32,
    pub(super) step_view: (f32, f32),
    pub(super) narrator_reads: Vec<(Ctl, Node)>,
    pub(super) words_around_stops: Vec<Node>,
}

pub(super) struct Ctx<'a, 'f> {
    pub(super) cx: controls::Ctx<'a, 'f, Ctl, u8>,
    pub(super) win: &'a Win,
    pub(super) settings: &'a Settings,
    pub(super) column_w: f32,
    out: Out,
}

impl<'a, 'f> Screen<'a, 'f> for Ctx<'a, 'f> {
    type C = Ctl;
    type E = u8;

    fn cx(&mut self) -> &mut controls::Ctx<'a, 'f, Ctl, u8> {
        &mut self.cx
    }

    fn column(&self) -> (f32, f32) {
        (STEP_LEFT, self.column_w)
    }

    fn measured(&mut self, f: impl FnOnce(&mut Self) -> f32) -> f32 {
        let words = self.out.words_around_stops.len();
        let from = self.cx.start_measuring();
        let h = f(self);
        self.cx.stop_measuring(from);
        self.out.words_around_stops.truncate(words);
        h
    }
}

impl Ctx<'_, '_> {
    pub(super) fn hit(&mut self, ctl: Ctl, at: Bx) {
        let group = self.cx.group;
        self.cx.hit(ctl, at, group);
    }

    pub(super) fn text_node(&mut self, role: UIA_CONTROLTYPE_ID, name: &str, value: Option<String>) {
        if self.cx.c.draw || self.out.words_around_stops.iter().any(|node| node.name == name) {
            return;
        }
        self.out.words_around_stops.push(Node { role, name: name.to_string(), value, ..Node::default() });
    }

    pub(super) fn button(&mut self, ctl: Ctl, x: f32, y: f32, label: &str) -> f32 {
        let group = self.cx.group;
        self.cx.button(ctl, x, y, label, None, false, group)
    }

    fn stepper_w(&self, value: i64, unit: &str) -> f32 {
        let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
        64.0 + (self.cx.c.width(&value.to_string(), F::Body) + self.cx.c.width(&unit, F::Small) + 8.0).max(56.0)
    }

    fn tint_row(&self, y: f32, h: f32) {
        let b = self.cx.c.t.b;
        if !self.cx.c.t.hc {
            self.cx.c.fill_rr((STEP_LEFT + 1.0, y, self.column_w - 2.0, h), 0.0, op(mix(b.card, b.acc_a, 0.06)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tinted_row(&mut self, y: f32, title: &str, cap: &[P], size: (f32, f32), ctl: impl Fn(&mut Self, f32, f32), note: Option<&NoteSpec>, tinted: bool) -> f32 {
        if tinted {
            let h = self.measured(|c| c.row(y, title, cap, size, &ctl, note));
            self.tint_row(y, h);
        }
        self.row(y, title, cap, size, ctl, note)
    }

    pub(super) fn more_row(&mut self, y: f32, what_it_opens: &str) -> f32 {
        let b = self.cx.c.t.b;
        let open = self.win.more_open[self.win.step.index()];
        let icon = if open { ICON_CHEVRON_UP } else { ICON_CHEVRON_DOWN };
        let icon_w = self.cx.c.width(icon, F::IconSmall);
        let h = self.row(y, "More", &[P::T(what_it_opens.into())], (icon_w, 20.0), |c, x, y| c.cx.icon(x, y, 20.0, icon, F::IconSmall, b.tx2), None);
        if self.cx.hovered(Ctl::More) {
            self.cx.c.fill_rr((STEP_LEFT + 1.0, y, self.column_w - 2.0, h - 1.0), 0.0, ui::color::alpha(b.tx, 0.04));
        }
        let at = (STEP_LEFT + 4.0, y + 2.0, self.column_w - 8.0, h - 4.0);
        self.cx.ring(at, 6.0, Ctl::More);
        self.hit(Ctl::More, (STEP_LEFT, y, self.column_w, h));
        self.cx.say(Ctl::More, UIA_ButtonControlTypeId, &format!("More: {what_it_opens}"), "", false, (None, Some(if open { "open" } else { "closed" }.into())));
        h
    }

    fn draw_caps(&self, x: f32, y: f32, caps: &[String], held: bool) -> f32 {
        let mut cap_x = x;
        for (at, cap) in caps.iter().enumerate() {
            if at > 0 {
                cap_x += 4.0;
            }
            cap_x += self.cx.c.key_cap(cap_x, y, KEY_CAP_H, cap, held);
        }
        cap_x - x
    }

    fn caps_width(&self, caps: &[String]) -> f32 {
        caps.iter()
            .enumerate()
            .map(|(at, cap)| {
                let (label, face) = match cap.as_str() {
                    "Left" | "Right" | "Up" | "Down" => ("\u{E72B}", F::IconTiny),
                    cap => (cap, F::Small),
                };
                (self.cx.c.width(label, face) + 2.0 * (KEY_CAP_H / 2.0 - 5.0) + 2.0).max(KEY_CAP_H) + if at > 0 { 4.0 } else { 0.0 }
            })
            .sum()
    }

    #[allow(clippy::too_many_arguments)]
    fn key_field(&mut self, field: Field, x: f32, y: f32, fill_w: Option<f32>, caps: Option<&[String]>, recording: Option<(&[String], &str)>, help: &str) -> f32 {
        let b = self.cx.c.t.b;
        let ctl = Ctl::Field(field);
        let edit_w = self.cx.c.width(ICON_EDIT, F::IconSmall);
        let set_w = self.cx.c.width("Set key", F::Body);
        let w = fill_w.unwrap_or_else(|| match (recording, caps) {
            (Some((held, ghost)), _) => 10.0 + if held.is_empty() { self.cx.c.width(ghost, F::Small) + 12.0 } else { self.caps_width(held) },
            (None, Some(caps)) => 5.0 + self.caps_width(caps) + 6.0 + edit_w + 4.0,
            (None, None) => 10.0 + 10.0 + 6.0 + set_w + 12.0,
        });
        let hot = self.cx.hovered(ctl);
        match recording {
            Some((held, ghost)) => {
                self.cx.c.fill_rr((x, y, w, KEY_FIELD_H), 6.0, op(b.acc));
                self.cx.c.fill_rr((x + 2.0, y + 2.0, w - 4.0, 28.0), 4.0, op(b.card));
                if held.is_empty() {
                    let ghost_w = self.cx.c.width(ghost, F::Small) + 12.0;
                    self.cx.c.stroke_dash((x + 5.0, y + 5.0, ghost_w, KEY_CAP_H), 4.0, 1.0, op(b.tx3), DashStyleDash);
                    self.cx.c.text(x + 11.0, y + 5.0, KEY_CAP_H, ghost, F::Small, b.tx3);
                } else {
                    self.draw_caps(x + 5.0, y + 5.0, held, true);
                }
            }
            None => {
                self.cx.c.boxed((x, y, w, KEY_FIELD_H), 6.0, if hot { mix(b.track, b.tx, 0.05) } else { b.track }, Some(b.line));
                match caps {
                    Some(caps) => {
                        self.draw_caps(x + 5.0, y + 5.0, caps, false);
                        self.cx.icon(x + w - 4.0 - edit_w, y, KEY_FIELD_H, ICON_EDIT, F::IconSmall, b.tx3);
                    }
                    None => {
                        self.cx.icon(x + 10.0, y, KEY_FIELD_H, ICON_ADD, F::IconTiny, b.tx2);
                        self.cx.c.text(x + 26.0, y, KEY_FIELD_H, "Set key", F::Body, b.tx);
                    }
                }
            }
        }
        self.cx.ring((x, y, w, KEY_FIELD_H), 6.0, ctl);
        self.hit(ctl, (x, y, w, KEY_FIELD_H));
        let value = if recording.is_some() { "recording".to_string() } else { caps.map_or("no key".into(), keys_in_words) };
        self.cx.say(ctl, UIA_ButtonControlTypeId, &format!("{}: key", field_title(field)), help, false, (None, Some(value)));
        w
    }

    fn progress_line(&mut self) {
        let t = self.cx.c.t;
        let b = t.b;
        let list = steps_shown(self.win);
        let count = list.len();
        let at = list.iter().position(|step| *step == self.win.step).unwrap_or(0);
        let done = (at + 1) as f32 / count as f32;
        let line_w = self.win.client_w - 2.0 * STEP_LEFT;
        if t.hc {
            self.cx.c.boxed((STEP_LEFT, 0.0, line_w, 6.0), 3.0, b.bg, Some(b.tx));
            self.cx.c.fill_rr((STEP_LEFT + 1.0, 1.0, (line_w - 2.0) * done, 4.0), 2.0, op(b.acc_a));
        } else {
            self.cx.c.fill_rr((STEP_LEFT, 0.0, line_w, 3.0), 1.5, op(b.line));
            self.cx.c.fill_rr((STEP_LEFT, 0.0, line_w * done, 3.0), 1.5, op(b.acc_a));
        }
        let eyebrow = format!("Step {} of {count}", at + 1);
        self.text_node(UIA_ProgressBarControlTypeId, &eyebrow, Some(format!("{} of {count}", at + 1)));
        self.cx.c.text(STEP_LEFT, 19.0, 16.0, &eyebrow, F::Small, b.tx2);
    }

    fn above_the_step(&mut self) -> f32 {
        let b = self.cx.c.t.b;
        self.progress_line();
        let title = self.win.step.title();
        self.text_node(UIA_HeaderControlTypeId, title, None);
        self.cx.c.text(STEP_LEFT, 37.0, 32.0, title, F::Heading, b.tx);
        let mut bottom = 69.0;
        let subtitle = self.step_subtitle();
        if !subtitle.is_empty() {
            self.text_node(UIA_TextControlTypeId, &subtitle, None);
            bottom += 4.0 + self.cx.c.para(STEP_LEFT, 73.0, self.column_w, 20.0, &[(&subtitle, F::Body, b.tx2)]);
        }
        if let Some(note) = self.note_that_never_scrolls() {
            bottom += 12.0;
            bottom += self.cx.note(STEP_LEFT, bottom, self.column_w, &note);
        }
        bottom
    }

    fn step_subtitle(&self) -> String {
        let win = self.win;
        match win.step {
            Step::Try if win.pics.screens.len() > 1 => "Switch the screen under your mouse. Your other screens stay as they are.".into(),
            Step::Try => "Switch workspaces on your screen. Plug in another, and it gets its own.".into(),
            Step::Keys => "des-k's default shortcuts. Each one overrides a Windows shortcut. Turn any off, or click a key to change it.".into(),
            Step::Behavior => "des-k's defaults. Change any now or later.".into(),
            Step::Pad => self.pad_view_now().sub,
            Step::Done => "Everything is saved. Open this again any time: des-k settings › Welcome.".into(),
        }
    }

    pub(super) fn pad_view_now(&self) -> PadView {
        let pad = self.win.pics.pad.unwrap_or(PadState { touchpad_present: true, reading_enabled: self.settings.touchpad_enabled, rows: [PadRow::StillOn; 4], windows_gestures_off: false, values_saved: false });
        pad_view(&pad, LAST_GIVE_BACK.get())
    }

    fn failed_save_note(&self) -> Option<NoteSpec> {
        let (what, why) = self.win.failed_save.as_ref()?;
        Some(NoteSpec {
            tone: Tone::Warn,
            icon: ICON_WARNING,
            title: format!("Couldn't save “{what}”"),
            lines: vec![P::T(format!("Your change isn't saved or in use. Close settings.toml in any program that has it open, then try again. Windows said: {why}"))],
            buttons: vec![],
            group: ABOVE_THE_STEP,
        })
    }

    fn gesture_recording_note(&self) -> Option<NoteSpec> {
        let (title, line) = what_to_press(self.win.rec?);
        let lines = match &self.win.refused {
            Some((refused, why)) => return Some(NoteSpec { tone: Tone::Warn, icon: ICON_WARNING, title: refused.clone(), lines: vec![P::T(why.clone())], buttons: vec![(Ctl::Cancel, "Cancel")], group: ABOVE_THE_STEP }),
            None => vec![P::T(line)],
        };
        Some(NoteSpec { tone: Tone::Rec, icon: ICON_KEYBOARD, title, lines, buttons: vec![(Ctl::Cancel, "Cancel")], group: ABOVE_THE_STEP })
    }

    fn note_that_never_scrolls(&self) -> Option<NoteSpec> {
        if let Some(note) = self.failed_save_note() {
            return Some(note);
        }
        if self.win.step != Step::Pad {
            return None;
        }
        if let Some(Rec::Gesture { .. }) = self.win.rec {
            return self.gesture_recording_note();
        }
        self.pad_view_now().note
    }

    fn try_it(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let mut h = self.screens(y) + 12.0;
        h += self.card(y + h, |c, y| c.tries(y));
        if self.win.tried.iter().all(|tried| *tried) {
            h += 12.0;
            h += self.cx.c.para(STEP_LEFT, y + h, self.column_w, 16.0, &[("That's des-k. Next: your keys.", F::Small, b.tx2)]);
        }
        h
    }

    fn has_a_screen_below(screen: &crate::ws::views::ScreenInfo, list: &[crate::ws::views::ScreenInfo]) -> bool {
        list.iter().any(|other| other.device != screen.device && (other.rect.top - screen.rect.bottom).abs() < 2 && other.rect.left < screen.rect.right && other.rect.right > screen.rect.left)
    }

    fn stand(&self, laptop: bool, (x, y, w, h): Bx) {
        let b = self.cx.c.t.b;
        if laptop {
            self.cx.c.polygon(&[(x - 6.0, y + h), (x + w + 6.0, y + h), (x + w + 3.0, y + h + 4.0), (x - 3.0, y + h + 4.0)], op(b.stand), (op(b.stand), 0.5));
        } else {
            let middle = x + w / 2.0;
            self.cx.c.polygon(&[(middle - 8.0, y + h), (middle + 8.0, y + h), (middle + 11.0, y + h + 9.0), (middle - 11.0, y + h + 9.0)], op(b.stand), (op(b.stand), 0.5));
            self.cx.c.fill_rr((middle - 22.0, y + h + 9.0, 44.0, 3.0), 1.5, op(b.stand));
        }
    }

    fn name_in_lines_that_fit(&self, name: &str, face_w: f32) -> Vec<String> {
        let mut lines: Vec<String> = vec![];
        for word in name.split(' ') {
            match lines.last_mut() {
                Some(line) if self.cx.c.width(&format!("{line} {word}"), F::Small) <= face_w - 16.0 => *line = format!("{line} {word}"),
                _ => lines.push(word.to_string()),
            }
        }
        lines
    }

    fn pointer(&self, x: f32, y: f32) {
        let points = [(0.0, 0.0), (0.0, 17.0), (4.2, 13.2), (7.0, 19.8), (9.8, 18.5), (7.0, 12.1), (12.6, 12.1)].map(|(dx, dy)| (x + dx, y + dy));
        self.cx.c.polygon(&points, op(0xFFFFFF), (op(0x111111), 1.1));
    }

    fn screen_face(&mut self, screen: &crate::ws::views::ScreenInfo, (x, y, w, h): Bx) -> String {
        let b = self.cx.c.t.b;
        let view = &self.win.pics.view;
        let active = view.active.iter().find(|(device, _)| *device == screen.device).map_or(0, |(_, active)| *active);
        let color = active.min(8);
        self.cx.c.fill_rr((x, y, w, h), 6.0, op(b.bezel));
        self.cx.c.fill_rr((x + 2.0, y + 2.0, w - 4.0, h - 4.0), 4.0, op(b.ws[color]));
        let name = view.names.iter().find(|(device, _)| *device == screen.device).map_or_else(|| screen.name.clone(), |(_, name)| name.clone());
        let said = format!("{name} on workspace {}", active + 1);
        let lines = self.name_in_lines_that_fit(&name, w);
        let roomy = lines.len() as f32 * 15.0 + 30.0 <= h && lines.iter().all(|line| self.cx.c.width(line, F::Small) <= w - 16.0);
        if roomy {
            for (at, line) in lines.iter().enumerate() {
                self.cx.c.text(x + 9.0, y + 7.0 + at as f32 * 15.0, 15.0, line, F::Small, b.on_ws[color]);
            }
        }
        let window_y = y + 12.0 + if roomy { lines.len() as f32 * 15.0 } else { 0.0 } + 8.0;
        let window_h = h - (window_y - y) - 30.0;
        let has_a_window = view.windows.iter().any(|(device, ws, _)| *device == screen.device && *ws == active);
        if has_a_window && w > 100.0 && window_h >= 18.0 {
            self.cx.c.fill_rr((x + w * 0.42, window_y, w * 0.48, window_h), 3.0, ui::color::alpha(b.marks_on_ws[color], 0.85));
        }
        let number = (active + 1).to_string();
        if roomy {
            self.cx.c.text(x + 9.0, y + h - 34.0, 28.0, &number, F::Title, b.on_ws[color]);
        } else {
            let number_w = self.cx.c.width(&number, F::Title);
            self.cx.c.text(x + (w - number_w) / 2.0, y + (h - 28.0) / 2.0, 28.0, &number, F::Title, b.on_ws[color]);
        }
        if screen.device == self.win.pics.screen_under_mouse {
            self.pointer(x + w - 28.0, y + h - 30.0);
        }
        said
    }

    fn screens(&mut self, y: f32) -> f32 {
        let list = self.win.pics.screens.clone();
        let (picture_w, picture_h) = (576.0, 176.0);
        if list.is_empty() {
            return picture_h;
        }
        let left = list.iter().map(|screen| screen.rect.left).min().unwrap_or(0) as f32;
        let top = list.iter().map(|screen| screen.rect.top).min().unwrap_or(0) as f32;
        let width = list.iter().map(|screen| screen.rect.right).max().unwrap_or(1) as f32 - left;
        let height = list.iter().map(|screen| screen.rect.bottom).max().unwrap_or(1) as f32 - top;
        let fit = ((picture_w - 4.0) / width).min((picture_h - 18.0) / height).min(0.09);
        let origin_x = STEP_LEFT + (self.column_w - picture_w) / 2.0 + (picture_w - width * fit) / 2.0;
        let origin_y = y + (picture_h - (height * fit + 16.0)) / 2.0;
        let mut said = vec![];
        for screen in &list {
            let face_x = origin_x + (screen.rect.left as f32 - left) * fit + 3.0;
            let face_y = origin_y + (screen.rect.top as f32 - top) * fit + 3.0;
            let face = (face_x, face_y, (screen.rect.right - screen.rect.left) as f32 * fit - 6.0, (screen.rect.bottom - screen.rect.top) as f32 * fit - 6.0);
            if !Self::has_a_screen_below(screen, &list) {
                self.stand(screen.name == "Built-in display", face);
            }
            said.push(self.screen_face(screen, face));
        }
        self.text_node(UIA_ImageControlTypeId, &said.join(", "), None);
        picture_h
    }

    fn tries(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let settings = self.settings;
        let tried = self.win.tried;
        let now = tried.iter().position(|tried| !*tried);
        let mut h = 0.0;
        for (row, TryRow { title, shortcut, how }) in TRIES.iter().enumerate() {
            if row > 0 {
                self.sep(y + h);
            }
            let done = tried[row];
            let cap = if now == Some(row) {
                how_to_try(row, how, settings).to_string()
            } else if done && row == 0 {
                self.switch_result()
            } else {
                String::new()
            };
            let caps = sp::rows::shortcut(shortcut).and_then(|short| sp::rows::file_indexes_in_drawn_order(settings, short).first().and_then(|&first| sp::rows::keys_of(settings, shortcut).get(first).cloned()));
            let caps_w = caps.as_ref().map_or_else(|| self.cx.c.width("No key", F::Small), |caps| self.caps_width(caps));
            let label_x = STEP_LEFT + 16.0 + 20.0 + 12.0;
            let label_w = self.column_w - 32.0 - 32.0 - caps_w - 12.0;
            let cap_pieces: Vec<P> = if cap.is_empty() { vec![] } else { vec![P::T(cap.clone())] };
            let label_h = self.measured(|c| c.try_label(label_x, 0.0, label_w, title, &cap_pieces, false));
            let top = label_h.max(20.0).max(ROW_LEAST_HEIGHT - 16.0);
            let two_lines = !cap.is_empty();
            let row_y = y + h + 8.0;
            let circle_y = if two_lines { row_y } else { row_y + (top - 20.0) / 2.0 };
            let circle_x = STEP_LEFT + 16.0;
            if done {
                self.cx.c.circle(circle_x + 10.0, circle_y + 10.0, 10.0, Some(op(b.acc)), None);
                let icon_w = self.cx.c.width(ICON_CHECK, F::IconTiny);
                self.cx.icon(circle_x + 10.0 - icon_w / 2.0, circle_y, 20.0, ICON_CHECK, F::IconTiny, b.on_acc);
            } else {
                let now = now == Some(row);
                self.cx.c.circle(circle_x + 10.0, circle_y + 10.0, if now { 9.25 } else { 9.5 }, None, Some((op(if now { b.acc } else { b.tx3 }), if now { 1.5 } else { 1.0 })));
                let digit = (row + 1).to_string();
                let digit_w = self.cx.c.width(&digit, F::SmallBold);
                self.cx.c.text(circle_x + 10.0 - digit_w / 2.0, circle_y, 20.0, &digit, F::SmallBold, if now { b.tx } else { b.tx2 });
            }
            self.try_label(label_x, if two_lines { row_y } else { row_y + (top - label_h) / 2.0 }, label_w, title, &cap_pieces, done || now == Some(row));
            let caps_y = if two_lines { row_y - 1.0 } else { row_y + (top - 22.0) / 2.0 };
            let caps_x = STEP_LEFT + self.column_w - 16.0 - caps_w;
            match &caps {
                Some(caps) => {
                    self.draw_caps(caps_x, caps_y, caps, done && row == 0 && tried == [true, false, false]);
                }
                None => self.cx.c.text(caps_x, caps_y, 22.0, "No key", F::Small, b.tx2),
            }
            let state = if done { "done" } else if now == Some(row) { "now" } else { "to do" };
            let spoken = format!("{}. {title}, {}, {state}. {cap}", row + 1, caps.as_ref().map_or("no key".into(), |caps| keys_in_words(caps)));
            self.text_node(UIA_ListItemControlTypeId, spoken.trim_end(), None);
            h += 8.0 + top + 8.0;
        }
        h
    }

    fn try_label(&mut self, x: f32, y: f32, w: f32, title: &str, cap: &[P], strong: bool) -> f32 {
        let b = self.cx.c.t.b;
        let mut h = self.cx.c.para(x, y, w, 20.0, &[(title, F::Bold, if strong { b.tx } else { b.tx2 })]);
        if !cap.is_empty() {
            h += self.cx.caption(x, y + h, w, cap);
        }
        h
    }

    fn switch_result(&self) -> String {
        let back = shown_key_caps(self.settings, &["shortcuts.previous"]).map(|caps| keys_in_words(&caps));
        let undo = |who: &str| match &back {
            Some(keys) => format!("{who} hidden, not closed: {keys} brings them back."),
            None => format!("{who} hidden, not closed."),
        };
        match &self.win.switched {
            Some(Switched { to, only_screen: true, .. }) => format!("Switched to workspace {}. {}", to + 1, undo("Your windows are")),
            Some(Switched { screen_name, to, only_screen: false }) => format!("Only the {screen_name} switched, to workspace {}. {}", to + 1, undo("Its windows are")),
            None => "Switched.".into(),
        }
    }

    fn shortcuts(&mut self, y: f32) -> f32 {
        self.card(y, |c, y| {
            let b = c.cx.c.t.b;
            let head = "Override Windows?";
            let override_w = c.cx.c.width(head, F::SmallBold).max(c.cx.seg_w(&["Yes", "No"]));
            c.cx.c.text(STEP_LEFT + 16.0, y + 8.0, 16.0, "Key · click to change", F::SmallBold, b.tx2);
            c.cx.c.text(STEP_LEFT + 16.0 + KEY_COLUMN_W + 16.0, y + 8.0, 16.0, "Action", F::SmallBold, b.tx2);
            c.cx.c.text(STEP_LEFT + c.column_w - 16.0 - override_w, y + 8.0, 16.0, head, F::SmallBold, b.tx2);
            let mut h = 32.0;
            for row in 0..TAKES.len() {
                c.sep(y + h);
                h += c.take_row(y + h, row, override_w);
            }
            c.sep(y + h);
            h += c.more_row(y + h, "Send and pin keys");
            if c.win.more_open[Step::Keys.index()] {
                for row in 0..MORE_KEYS_ONLY_DES_K_HAS.len() {
                    c.sep(y + h);
                    h += c.more_key(y + h, row);
                }
            }
            h
        })
    }

    fn note_under_key_field(&self, field: Field) -> Option<(NoteSpec, Vec<String>)> {
        if let Some(prompt) = &self.win.prompt
            && field_of_key(prompt.under_row) == Some(field)
        {
            let note = NoteSpec { tone: Tone::Warn, icon: ICON_WARNING, title: prompt.title.clone(), lines: vec![P::T(prompt.sub.clone())], buttons: vec![(Ctl::Move, "Move it here"), (Ctl::Cancel, "Cancel")], group: IN_THE_STEP };
            return Some((note, prompt.clashing_caps.clone()));
        }
        let rec = self.win.rec.filter(|rec| field_of_recording(*rec) == Some(field))?;
        let note = match &self.win.refused {
            Some((refused, why)) => NoteSpec { tone: Tone::Warn, icon: ICON_WARNING, title: refused.clone(), lines: vec![P::T(why.clone())], buttons: vec![(Ctl::Cancel, "Cancel")], group: IN_THE_STEP },
            None => {
                let (title, line) = what_to_press(rec);
                NoteSpec { tone: Tone::Rec, icon: ICON_KEYBOARD, title, lines: vec![P::T(line)], buttons: vec![(Ctl::Cancel, "Cancel")], group: IN_THE_STEP }
            }
        };
        Some((note, vec![]))
    }

    fn ghost_hint(field: Field) -> &'static str {
        match field {
            Field::Take(3..=5) => "1–9",
            Field::Take(0) | Field::More(0 | 1) => "← →",
            _ => "key",
        }
    }

    fn override_chosen_and_greyed(&self, take: &Take) -> (usize, bool) {
        if take.keys.is_empty() {
            return (if self.settings.copilot_as_right_ctrl { 0 } else { 1 }, false);
        }
        match held(self.settings, take.keys) {
            Held::DesKHasIt => (0, false),
            Held::AnotherActionHasIt(_) => (0, true),
            _ => (1, false),
        }
    }

    fn take_row(&mut self, y: f32, row: usize, override_w: f32) -> f32 {
        let b = self.cx.c.t.b;
        let settings = self.settings;
        let take = &TAKES[row];
        let field = Field::Take(row);
        let cap = take_caption(settings, row);
        let x = STEP_LEFT + 16.0;
        let label_x = x + KEY_COLUMN_W + 16.0;
        let label_w = STEP_LEFT + self.column_w - 16.0 - override_w - 16.0 - label_x;
        let label_h = self.cx.label_h(label_w, take.title, &[P::T(cap.clone())]);
        let top = label_h.max(32.0).max(ROW_LEAST_HEIGHT - 16.0);
        let note = self.note_under_key_field(field);
        let mut h = 8.0 + top;
        if let Some((note, _)) = &note {
            let note_w = self.column_w - 32.0;
            h += 6.0 + self.measured(|c| c.cx.in_note(x, 0.0, note_w, note));
        }
        h += 8.0;
        if note.is_some() {
            self.tint_row(y, h);
        }
        let field_y = y + 8.0 + (top - 32.0) / 2.0;
        let copilot_row = take.keys.is_empty();
        if copilot_row {
            let caps = vec!["Copilot".to_string()];
            self.cx.c.boxed((x, field_y, KEY_COLUMN_W, 32.0), 6.0, b.track, Some(b.line));
            self.draw_caps(x + 5.0, field_y + 5.0, &caps, false);
        } else {
            let caps = shown_key_caps(settings, take.keys);
            let recording = note.as_ref().map(|(_, held)| (held.as_slice(), Self::ghost_hint(field)));
            self.key_field(field, x, field_y, Some(KEY_COLUMN_W), caps.as_deref(), recording, &cap);
        }
        let (chosen, greyed) = self.override_chosen_and_greyed(take);
        let seg_w = self.cx.seg_w(&["Yes", "No"]);
        let name = format!("{}: override Windows?", take.title);
        self.cx.seg(STEP_LEFT + self.column_w - 16.0 - seg_w, y + 8.0 + (top - 28.0) / 2.0, &["Yes", "No"], Some(chosen), greyed, |k| Ctl::SideAt(row, k == 0), Ctl::Side(row), Some((&name, &cap)));
        self.cx.label(label_x, y + 8.0 + (top - label_h) / 2.0, label_w, take.title, &[P::T(cap.clone())]);
        if let Some((note, _)) = &note {
            self.cx.in_note(x, y + 8.0 + top + 6.0, self.column_w - 32.0, note);
        }
        h
    }

    fn more_key(&mut self, y: f32, row: usize) -> f32 {
        let (title, keys) = MORE_KEYS_ONLY_DES_K_HAS[row];
        let field = Field::More(row);
        let caps = shown_key_caps(self.settings, keys);
        let note = self.note_under_key_field(field);
        let recording = note.as_ref().map(|(_, held)| (held.clone(), Self::ghost_hint(field)));
        let field_w = self.measured(|c| c.key_field(field, 0.0, 0.0, None, caps.as_deref(), recording.as_ref().map(|(held, ghost)| (held.as_slice(), *ghost)), ""));
        let note = note.map(|(note, _)| note);
        self.tinted_row(y, title, &[], (field_w, 32.0), |c, x, y| {
            c.key_field(field, x, y, None, caps.as_deref(), recording.as_ref().map(|(held, ghost)| (held.as_slice(), *ghost)), "");
        }, note.as_ref(), note.is_some())
    }

    fn behavior(&mut self, y: f32) -> f32 {
        self.card(y, |c, y| {
            let settings = c.settings;
            let count = settings.shared_count as i64;
            let warn = count > 2 && (c.cx.focused(Ctl::Minus("workspaces")) || c.cx.hovered(Ctl::Minus("workspaces")));
            let note = warn.then(|| c.what_lowering_moves());
            let cap = format!("Every screen gets workspaces 1 to {count}.");
            let stepper_w = c.stepper_w(count, "");
            let mut h = c.tinted_row(y, "Workspaces per screen", &[P::T(cap.clone())], (stepper_w, 32.0), |c, x, y| {
                c.cx.stepper((None, Ctl::Minus("workspaces"), Ctl::Plus("workspaces")), x, y, (count.to_string(), String::new()), (count > 2, count < 9), false, false, Some(("Workspaces per screen", &cap)));
            }, note.as_ref(), warn);
            for (key, title, cap) in [
                ("follow_activation", "Follow a window", "When a hidden window comes to the front (an app reuses it, a dialog pops up), go to its workspace."),
                ("indicator.enabled", "Workspace indicator", "Shows the workspace for a moment after a switch, send or pin."),
                ("restore.enabled", "Restore after restart", "Reopened windows go back to their workspaces. Applies from des-k's next start."),
            ] {
                c.sep(y + h);
                h += c.toggle_row(y + h, key, title, cap);
                if key == "follow_activation" {
                    c.sep(y + h);
                    h += c.setting_row(y + h, "act_on", "Keys act on", sp::rows::ACT_ON_CAP);
                }
            }
            c.sep(y + h);
            h += c.more_row(y + h, "Animations, indicator style and timing, restore time, overview");
            if c.win.more_open[Step::Behavior.index()] {
                let rows: [(&'static str, &str, &str); 9] = [
                    ("fastest", "Skip animations", "Every des-k fade and move happens at once, and the overview leaves out its window shadows. Windows stops animating the settings, welcome and hints windows as they open and close. Windows' own Animation effects setting doesn't change des-k."),
                    ("indicator.style", "Indicator style", "The number and a bar per workspace, with the screen's name when you have two or more."),
                    ("indicator.hold_ms", "Indicator stays", "How long it shows. 0 to 5000 ms."),
                    ("indicator.fade_ms", "Indicator fades out", "How long it takes to go. 0 to 2000 ms."),
                    ("restore.minutes", "Restore runs for", "Apps you open later stay on the workspace you're on."),
                    ("overview.labels", "Window names in overview", ""),
                    ("overview.animation", "Overview animation", ""),
                    ("overview.fade_ms", "Overview fades for", "How long the fade in and the fade out each take. 0 to 1000 ms."),
                    ("overview.live", "Live overview", "Off: shows windows as they were when the overview opened."),
                ];
                for (key, title, cap) in rows {
                    c.sep(y + h);
                    h += c.setting_row(y + h, key, title, cap);
                }
            }
            h
        })
    }

    fn what_lowering_moves(&self) -> NoteSpec {
        let count = self.settings.shared_count;
        let list = self.win.pics.view.removals.first().cloned().unwrap_or_default();
        let windows = |many: usize| match many {
            0 => "none".to_string(),
            1 => "1 window".to_string(),
            many => format!("{many} windows"),
        };
        let each: Vec<String> = list.iter().filter(|moved| !moved.unplugged || moved.windows > 0).map(|moved| format!("{}{}: {}", moved.name, if moved.unplugged { " (not plugged in)" } else { "" }, windows(moved.windows))).collect();
        let what = if each.is_empty() { String::new() } else { format!(" ({})", each.join("; ")) };
        NoteSpec {
            tone: Tone::Warn,
            icon: ICON_WARNING,
            title: format!("Lowering to {} removes workspace {count} from every screen", count - 1),
            lines: vec![P::T(format!("Its windows move to workspace {}{what}. A screen showing workspace {count} switches to {}. Raising it again won't move them back.", count - 1, count - 1))],
            buttons: vec![],
            group: IN_THE_STEP,
        }
    }

    fn toggle_row(&mut self, y: f32, key: &'static str, title: &str, cap: &str) -> f32 {
        let on = sp::rows::value(self.settings, key) != 0;
        let switch_w = self.cx.switch_w(on);
        let caps: Vec<P> = if cap.is_empty() { vec![] } else { vec![P::T(cap.into())] };
        self.row(y, title, &caps, (switch_w, 20.0), |c, x, y| c.cx.switch(Ctl::Toggle(key), x, y, on, false, Some((title, cap))), None)
    }

    fn reason_words(why: &sp::rows::Why) -> &'static str {
        match why {
            sp::rows::Why::AnimationNone => "Overview animation is None",
            sp::rows::Why::Skip => "Skip animations is on",
            sp::rows::Why::IndicatorOff => "the indicator is off",
            sp::rows::Why::Dots => "the dots show no names",
        }
    }

    fn spoken_help(caps: &[P]) -> String {
        caps.iter()
            .map(|piece| match piece {
                P::T(s) | P::Why(s) | P::Link(s, _) | P::Mono(s) | P::Warn(s) => s.as_str(),
                P::Icon(..) => "",
            })
            .collect()
    }

    pub(super) fn setting_row(&mut self, y: f32, key: &'static str, title: &str, cap: &str) -> f32 {
        let Some(row) = sp::rows::find_row(key) else { return 0.0 };
        let value = sp::rows::value(self.settings, key);
        let why = sp::rows::unused(self.settings, key);
        let not_in_use = !why.is_empty() && matches!(row.kind, Kind::Step { .. });
        let mut caps: Vec<P> = if cap.is_empty() { vec![] } else { vec![P::T(cap.into())] };
        if not_in_use {
            let reasons: Vec<&str> = why.iter().map(Self::reason_words).collect();
            caps.push(P::Why(format!(" Not in use: {}.", reasons.join(", and "))));
        }
        let help = Self::spoken_help(&caps);
        match row.kind {
            Kind::Toggle => self.toggle_row(y, key, title, cap),
            Kind::Step { lo, hi, unit, .. } => {
                let stepper_w = self.stepper_w(value, unit);
                self.row(y, title, &caps, (stepper_w, 32.0), |c, x, y| c.cx.stepper((None, Ctl::Minus(key), Ctl::Plus(key)), x, y, (value.to_string(), if unit.is_empty() { String::new() } else { format!(" {unit}") }), (value > lo, value < hi), not_in_use, false, Some((title, &help))), None)
            }
            Kind::Choice(_) | Kind::Pair(..) => {
                let list = choice_words(row);
                let chosen = if matches!(row.kind, Kind::Pair(..)) { (value == 0) as usize } else { value as usize };
                let seg_w = self.cx.seg_w(&list);
                self.row(y, title, &caps, (seg_w, 28.0), |c, x, y| c.cx.seg(x, y, &list, Some(chosen), false, |at| Ctl::Choice(key, at), Ctl::Pick(key), Some((title, &help))), None)
            }
            Kind::Ladder(_) => 0.0,
        }
    }

    fn done_card(&mut self, y: f32, pad: &PadView, has_touchpad: bool) -> f32 {
        let b = self.cx.c.t.b;
        self.card(y, |c, y| {
            let mut h = 0.0;
            let touchpad = if has_touchpad {
                let (icon, color) = if pad.des_k_runs_gestures_now { (ICON_CHECK, b.good) } else { (ICON_WARNING, b.warn) };
                vec![P::Icon(icon, color), P::T(format!(" {}", pad.done_step_line))]
            } else {
                vec![P::T("No precision touchpad found. Plug one in any time and set it up in des-k settings › Touchpad.".into())]
            };
            let button = has_touchpad && pad.done_step_offers_windows_settings;
            let button_w = if button { c.cx.btn_w("Open Windows Settings", None) } else { 0.0 };
            h += c.row(y, "Touchpad", &touchpad, (button_w, 32.0), |c, x, y| {
                if button {
                    c.button(Ctl::Pad(Pad::Windows), x, y, "Open Windows Settings");
                }
            }, None);
            c.sep(y + h);
            let cap = "Every key and gesture. Right-click the des-k icon by the clock, then Shortcut hints. Don't see it? Click ^ first.";
            let show_w = c.cx.btn_w("Show", None);
            h += c.row(y + h, "Shortcut hints", &[P::T(cap.into())], (show_w, 32.0), |c, x, y| {
                c.button(Ctl::Show, x, y, "Show");
            }, None);
            c.sep(y + h);
            h += c.hints_row(y + h);
            h
        })
    }

    fn main_shortcuts_card(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let settings = self.settings;
        self.card(y, |c, y| {
            let main: [(&str, &[&'static str]); 4] = [
                ("Switch workspace", &["shortcuts.previous", "shortcuts.next"]),
                ("Send window to next or previous", &["shortcuts.send_previous", "shortcuts.send_next"]),
                ("Open overview", &["shortcuts.overview"]),
                ("Find a window", &["shortcuts.finder"]),
            ];
            let mut h = 0.0;
            for (at, (title, keys)) in main.iter().enumerate() {
                if at > 0 {
                    c.sep(y + h);
                }
                let caps = shown_key_caps(settings, keys);
                let caps_w = caps.as_ref().map_or_else(|| c.cx.c.width("No key", F::Small), |caps| c.caps_width(caps));
                let top = 28.0;
                let row_y = y + h + 6.0;
                c.cx.c.text(STEP_LEFT + 16.0, row_y, top, title, F::Body, b.tx);
                match &caps {
                    Some(caps) => {
                        c.draw_caps(STEP_LEFT + c.column_w - 16.0 - caps_w, row_y + 3.0, caps, false);
                    }
                    None => c.cx.c.text(STEP_LEFT + c.column_w - 16.0 - caps_w, row_y, top, "No key", F::Small, b.tx2),
                }
                c.text_node(UIA_ListItemControlTypeId, &format!("{title}: {}", caps.as_ref().map_or("no key".into(), |caps| keys_in_words(caps))), None);
                h += 40.0;
            }
            c.sep(y + h);
            let line = taken_line(settings);
            let line_h = c.cx.c.para(STEP_LEFT + 16.0, y + h + 6.0, c.column_w - 32.0, 16.0, &[(&line, F::Small, b.tx2)]);
            c.text_node(UIA_TextControlTypeId, &line, None);
            h + 6.0 + line_h.max(28.0) + 6.0
        })
    }

    fn done(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let has_touchpad = self.win.pics.pad.is_none_or(|pad| pad.touchpad_present);
        let pad = self.pad_view_now();
        let mut h = self.done_card(y, &pad, has_touchpad);
        h += 16.0;
        h += self.cx.c.para(STEP_LEFT, y + h, self.column_w, 20.0, &[("Your main shortcuts", F::Bold, b.tx)]) + 8.0;
        h += self.main_shortcuts_card(y + h);
        h
    }

    fn hints_row(&mut self, y: f32) -> f32 {
        let field = Field::Hints;
        let caps = shown_key_caps(self.settings, &["shortcuts.hints"]);
        let note = self.note_under_key_field(field);
        let cap = match (&note, &caps) {
            (Some(_), _) => vec![],
            (None, Some(_)) => vec![P::T("Opens the hints on the screen under your mouse.".into())],
            (None, None) => vec![P::T("Not set.".into())],
        };
        let recording = note.as_ref().map(|(_, held)| held.clone());
        let note = note.map(|(note, _)| note);
        let (control_w, control_h) = match (&recording, &caps) {
            (Some(held), _) => (self.measured(|c| c.key_field(field, 0.0, 0.0, None, None, Some((held.as_slice(), "key")), "")), 32.0),
            (None, Some(caps)) => (self.caps_width(caps) + 8.0 + self.cx.btn_w("Change", None), 32.0),
            (None, None) => (self.cx.btn_w("Set key", None), 32.0),
        };
        self.tinted_row(y, "Shortcut hints key", &cap, (control_w, control_h), |c, x, y| match (&recording, &caps) {
            (Some(held), _) => {
                c.key_field(field, x, y, None, None, Some((held.as_slice(), "key")), "");
            }
            (None, Some(caps)) => {
                let caps_w = c.draw_caps(x, y + 5.0, caps, false);
                c.button(Ctl::Field(field), x + caps_w + 8.0, y, "Change");
            }
            (None, None) => {
                c.button(Ctl::Field(field), x, y, "Set key");
            }
        }, note.as_ref(), note.is_some())
    }

    fn footer(&mut self) {
        let b = self.cx.c.t.b;
        let (client_w, client_h) = (self.win.client_w, self.win.client_h);
        let y = client_h - FOOTER_H;
        self.cx.c.fill_rr((0.0, y, client_w, FOOTER_H), 0.0, op(b.band));
        self.cx.c.rule(0.0, y, client_w, op(b.line));
        let button_y = y + 16.0;
        let mut x = STEP_LEFT;
        let step = self.win.step;
        if step == Step::Try && !self.win.tried.iter().all(|tried| *tried) {
            x += self.button(Ctl::Skip, x, button_y, "Skip") + 8.0;
        }
        if step != Step::Try {
            self.button(Ctl::Back, x, button_y, "Back");
        }
        let next = if step == Step::Done { "Done" } else { "Next" };
        let next_w = self.cx.btn_w(next, None);
        self.cx.primary(Ctl::Next, client_w - STEP_LEFT - next_w, button_y, next, self.cx.group);
    }

    fn step(&mut self, y: f32) -> f32 {
        match self.win.step {
            Step::Try => self.try_it(y),
            Step::Keys => self.shortcuts(y),
            Step::Behavior => self.behavior(y),
            Step::Pad => self.touchpad(y),
            Step::Done => self.done(y),
        }
    }

    fn cover_the_step_scrolled_under(&self, top: f32, bottom: f32) {
        let b = self.cx.c.t.b;
        let win = self.win;
        self.cx.c.fill_rr((0.0, 0.0, win.client_w, top), 0.0, op(b.bg));
        self.cx.c.fill_rr((0.0, bottom, win.client_w, win.client_h - bottom), 0.0, op(b.bg));
    }

    fn above_the_step_first_for_narrator_and_tab(&mut self) {
        let (words_before, reads_before) = (self.out.words_around_stops.len(), self.cx.narrator_reads.len());
        self.above_the_step();
        let added = self.out.words_around_stops.len() - words_before;
        self.out.words_around_stops.rotate_right(added);
        let added = self.cx.narrator_reads.len() - reads_before;
        self.cx.narrator_reads.rotate_right(added);
    }

    fn mark_cut_edges(&self, (top, bottom): (f32, f32), content: f32) {
        let b = self.cx.c.t.b;
        let view = bottom - top;
        if self.win.scroll > 0.5 {
            self.cx.c.rule(STEP_LEFT - 1.0, top, self.column_w + 2.0, op(b.line));
        }
        if self.win.scroll < content - view - 1.0 {
            self.cx.c.rule(STEP_LEFT - 1.0, bottom - 1.0, self.column_w + 2.0, op(b.line));
        }
    }
}

pub(super) fn taken_line(settings: &Settings) -> String {
    let mut keys: Vec<String> = vec![];
    let has = |key: &str| sp::rows::shortcut(key).is_some_and(|shortcut| sp::rows::holds_its_windows_key(settings, shortcut));
    for (key, windows_key) in [("shortcuts.overview", "Win Tab"), ("shortcuts.finder", "Win F")] {
        if has(key) {
            keys.push(windows_key.into());
        }
    }
    if has("shortcuts.previous") && has("shortcuts.next") {
        keys.push("Win Ctrl ← →".into());
    } else if has("shortcuts.previous") {
        keys.push("Win Ctrl ←".into());
    } else if has("shortcuts.next") {
        keys.push("Win Ctrl →".into());
    }
    match (has("shortcuts.jump"), has("shortcuts.send_to"), has("shortcuts.send_to_stay")) {
        (true, true, true) => keys.push("Win 1–9 (also with Shift or Ctrl)".into()),
        (jump, send_to, send_to_stay) => {
            for (on, windows_key) in [(jump, "Win 1–9"), (send_to, "Win Shift 1–9"), (send_to_stay, "Win Ctrl 1–9")] {
                if on {
                    keys.push(windows_key.into());
                }
            }
        }
    }
    if settings.copilot_as_right_ctrl {
        keys.push("the Copilot key".into());
    }
    match keys.len() {
        0 => "des-k takes no keys from Windows. Change any in des-k settings › Shortcuts.".into(),
        1 => format!("Taken over from Windows: {}. Change any in des-k settings › Shortcuts.", keys[0]),
        count => format!("Taken over from Windows: {} and {}. Change any in des-k settings › Shortcuts.", keys[..count - 1].join(", "), keys[count - 1]),
    }
}

pub(super) fn choice_words(row: &sp::rows::Row) -> Vec<&'static str> {
    match row.kind {
        Kind::Choice(list) => list.iter().map(|(_, label)| *label).collect(),
        Kind::Pair(on, off) => vec![on, off],
        _ => vec![],
    }
}

pub(super) fn compose(c: &mut Canvas, win: &Win) -> Out {
    let settings = settings::get();
    let column_w = win.client_w - 2.0 * STEP_LEFT;
    let cx = controls::Ctx { c, hits: vec![], narrator_reads: vec![], read_only: false, focus: win.focus, hover: win.hover, last_input_was_a_key: win.last_input_was_a_key, group: ABOVE_THE_STEP, style: Style::FirstRun };
    let mut x = Ctx { cx, win, settings: &settings, column_w, out: Out { hits: vec![], content: 0.0, step_view: (0.0, 0.0), narrator_reads: vec![], words_around_stops: vec![] } };
    let b = x.cx.c.t.b;
    let head = x.measured(|c| c.above_the_step());
    let (top, bottom) = (head + 16.0, win.client_h - FOOTER_H - 8.0);
    x.out.step_view = (top, bottom);
    x.cx.group = IN_THE_STEP;
    let content = x.step(top - win.scroll);
    x.out.content = content;
    x.cover_the_step_scrolled_under(top, bottom);
    x.cx.group = ABOVE_THE_STEP;
    x.above_the_step_first_for_narrator_and_tab();
    x.mark_cut_edges((top, bottom), content);
    x.cx.group = FOOTER;
    x.footer();
    if let Some((thumb_y, thumb_h)) = scroll_thumb_top_and_height(win.scroll, content, bottom - top, top) {
        x.cx.c.fill_rr((win.client_w - 5.0, thumb_y, 2.0, thumb_h), 1.0, op(b.tx3));
    }
    x.cx.group = OPEN_MENU;
    x.menu();
    x.cx.hits.sort_by_key(|hit| std::cmp::Reverse(hit.group == OPEN_MENU));
    Out { hits: x.cx.hits, narrator_reads: x.cx.narrator_reads, ..x.out }
}

pub(super) fn scroll_thumb_top_and_height(scroll: f32, content: f32, view: f32, top: f32) -> Option<(f32, f32)> {
    if content - view <= 1.0 {
        return None;
    }
    let thumb_h = ((view - 8.0) * view / content).max(24.0);
    let thumb_y = top + 4.0 + (view - 8.0 - thumb_h) * (scroll / (content - view).max(1.0));
    Some((thumb_y, thumb_h))
}

#[cfg(test)]
mod tests;
