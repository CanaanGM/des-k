use super::*;
use super::draw::{Ctx, NoteSpec, P};
use super::steps::Rec;

const LOG_HINT: &str = "Details: tray icon › Open log.";
const NAME_AND_STATE_H: f32 = 44.0;
const MENU_LINE_H: f32 = 28.0;
const DES_K_COLUMN_W: f32 = 252.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Chip {
    OffInWindows,
    OffWithReadingOff,
    WindowsUsesIt,
    CantRead,
    BackAtNextSignIn,
    PartlyWrittenBack,
    NotWrittenBack,
}

pub(super) struct PadView {
    pub(super) sub: String,
    pub(super) note: Option<NoteSpec>,
    head: &'static str,
    chips: [Chip; 4],
    shows_give_back: bool,
    caption_adds_quit_does_the_same: bool,
    pub(super) des_k_runs_gestures_now: bool,
    pub(super) done_step_line: String,
    pub(super) done_step_offers_windows_settings: bool,
}

fn note(tone: Tone, icon: &'static str, title: &str, line: String, buttons: Vec<(Ctl, &'static str)>) -> Option<NoteSpec> {
    Some(NoteSpec { tone, icon, title: title.into(), lines: vec![P::T(line)], buttons, group: ABOVE_THE_STEP })
}

fn windows_settings_button(label: &'static str) -> Vec<(Ctl, &'static str)> {
    vec![(Ctl::Pad(Pad::Windows), label)]
}

fn give_back_failed(view: &mut PadView, pad: &PadState, give_back: GaveBack) {
    let none = give_back.wrote_per_row.iter().all(|wrote| *wrote == Wrote::NotOne);
    view.chips = give_back.wrote_per_row.map(|wrote| match wrote {
        Wrote::All => Chip::BackAtNextSignIn,
        Wrote::Part => Chip::PartlyWrittenBack,
        Wrote::NotOne => Chip::NotWrittenBack,
    });
    let (title, sub, line) = if none {
        ("Give back failed", "Giving the gestures back failed.", "None went back.")
    } else {
        ("Give back partly failed", "Giving the gestures back partly failed.", "Some went back, some didn't.")
    };
    view.sub = sub.into();
    view.head = if none { "des-k runs" } else { "des-k would run" };
    view.note = note(Tone::Warn, ICON_WARNING, title, format!("{line} des-k keeps your old values to try again. Windows Settings is open. {LOG_HINT}"), vec![(Ctl::Pad(Pad::GiveBack), "Try again")]);
    view.des_k_runs_gestures_now = none && pad.windows_gestures_off;
    view.done_step_line = format!("{title}. Try again on the Touchpad step.");
}

fn given_back(view: &mut PadView, pad: &PadState, give_back: GaveBack) {
    view.chips = [Chip::BackAtNextSignIn; 4];
    view.sub = "You gave the gestures back.".into();
    view.note = if give_back.forgot_saved_values {
        note(Tone::Info, ICON_INFO, "Windows gets its gestures back at your next sign-in", "des-k stopped reading them. Windows Settings is open: set them there to use them now.".into(), vec![])
    } else {
        note(Tone::Info, ICON_INFO, "Windows gets its gestures back at your next sign-in", format!("Nothing is wrong now, but des-k couldn't delete its copy of your old values. Give back again to clean it up. {LOG_HINT}"), vec![])
    };
    view.shows_give_back = pad.values_saved;
    view.done_step_line = "Windows gets its gestures back at your next sign-in.".into();
}

fn reading_off(view: &mut PadView, pad: &PadState) {
    view.sub = "des-k's touchpad reading is off.".into();
    if pad.windows_gestures_off {
        view.chips = [Chip::OffWithReadingOff; 4];
        view.caption_adds_quit_does_the_same = true;
        view.note = Some(NoteSpec {
            tone: Tone::Warn,
            icon: ICON_WARNING,
            title: "No 3- or 4-finger gesture works now".into(),
            lines: vec![P::T("Windows' own gestures are off too. Turn reading on, or turn them back on in Windows Settings.".into())],
            buttons: vec![(Ctl::Pad(Pad::ReadOn), "Turn reading on"), (Ctl::Pad(Pad::Windows), "Open Windows Settings")],
            group: ABOVE_THE_STEP,
        });
    } else {
        view.note = note(Tone::Info, ICON_INFO, "Windows runs its own 3- and 4-finger gestures", "des-k runs none of these until reading is on.".into(), vec![(Ctl::Pad(Pad::ReadOn), "Turn reading on")]);
    }
    view.done_step_line = "Touchpad reading is off.".into();
}

fn cant_read(view: &mut PadView, unreadable: usize) {
    let row = setup::ROWS[unreadable].0;
    let one = row.trim_end_matches('s');
    view.head = "des-k will run";
    view.sub = "des-k runs no gestures for now.".into();
    view.note = note(Tone::Warn, ICON_WARNING, &format!("Can't read Windows' {one} setting"), format!("Until des-k can read it, it runs no gestures, and the ones you turned off don't work. Set {row} again in Windows Settings. {LOG_HINT}"), windows_settings_button("Open Windows Settings"));
    view.done_step_line = format!("Not ready: des-k can't read Windows' {one} setting.");
    view.done_step_offers_windows_settings = true;
}

fn still_on_in_windows(view: &mut PadView, pad: &PadState) {
    let on: Vec<usize> = (0..4).filter(|&row| pad.rows[row] == PadRow::StillOn).collect();
    let off = 4 - on.len();
    match on.len() {
        0 => {
            view.head = "des-k runs";
            view.des_k_runs_gestures_now = true;
            view.caption_adds_quit_does_the_same = pad.values_saved;
            view.sub = if pad.values_saved {
                "All four are off in Windows. des-k runs these, also in admin windows.".into()
            } else {
                "All four are off in Windows. des-k runs these, also in admin windows. You turned them off yourself, so Quit has nothing to give back.".into()
            };
            view.done_step_line = "des-k runs your gestures.".into();
        }
        4 => {
            view.head = "des-k will run";
            view.sub = "des-k runs your 3- and 4-finger gestures once Windows' own are off.".into();
            view.note = note(Tone::Info, ICON_SETTINGS, "Turn off four gestures in Windows", "Settings › Touchpad: under Three-finger and Four-finger gestures, set Swipes and Taps to “Nothing”.".into(), windows_settings_button("Set up in Windows Settings"));
            view.done_step_line = "Not ready: none of the four are off in Windows yet.".into();
            view.done_step_offers_windows_settings = true;
        }
        _ => {
            view.head = "des-k will run";
            view.sub = format!("{off} of 4 done. des-k starts once all four are off in Windows. Until then, the {off} you turned off don't work.");
            let names: Vec<String> = on.iter().map(|&row| as_in_a_sentence(setup::ROWS[row].0)).collect();
            let mut line = names.join(", ");
            if let Some(first) = line.get(..1) {
                line = first.to_uppercase() + &line[1..];
            }
            view.note = note(Tone::Info, ICON_SETTINGS, "Still on in Windows", line + ".", windows_settings_button("Open Windows Settings"));
            view.done_step_line = format!("Not ready: {off} of 4 are off in Windows. Until all four are, those {off} don't work.");
            view.done_step_offers_windows_settings = true;
        }
    }
}

pub(super) fn pad_view(pad: &PadState, give_back: Option<GaveBack>) -> PadView {
    let chips = pad.rows.map(|row| match row {
        PadRow::Nothing => Chip::OffInWindows,
        PadRow::StillOn => Chip::WindowsUsesIt,
        PadRow::CantRead => Chip::CantRead,
    });
    let mut view = PadView { sub: String::new(), note: None, head: "des-k would run", chips, shows_give_back: false, caption_adds_quit_does_the_same: false, des_k_runs_gestures_now: false, done_step_line: String::new(), done_step_offers_windows_settings: false };
    if let Some(failed) = give_back.filter(|give_back| give_back.some_write_failed()) {
        give_back_failed(&mut view, pad, failed);
        return view;
    }
    if let Some(worked) = give_back.filter(|_| !pad.windows_gestures_off) {
        given_back(&mut view, pad, worked);
        return view;
    }
    view.shows_give_back = pad.values_saved;
    if !pad.reading_enabled {
        reading_off(&mut view, pad);
        return view;
    }
    if let Some(unreadable) = pad.rows.iter().position(|row| *row == PadRow::CantRead) {
        cant_read(&mut view, unreadable);
        return view;
    }
    still_on_in_windows(&mut view, pad);
    view
}

pub(super) fn as_in_a_sentence(row: &str) -> String {
    row.replacen("3-", "three-", 1).replacen("4-", "four-", 1)
}

fn motion_glyph(motion: Motion) -> &'static str {
    match motion {
        Motion::Left => "\u{E72B}",
        Motion::Right => "\u{E72A}",
        Motion::Up => "\u{E74A}",
        Motion::Down => "\u{E74B}",
        Motion::Tap => "",
    }
}

fn motion_words(motion: Motion) -> &'static str {
    match motion {
        Motion::Left => "swipe left",
        Motion::Right => "swipe right",
        Motion::Up => "swipe up",
        Motion::Down => "swipe down",
        Motion::Tap => "tap",
    }
}

impl Ctx<'_, '_> {
    pub(super) fn touchpad(&mut self, y: f32) -> f32 {
        let pad = self.pad_view_now();
        let mut h = 0.0;
        for (card, fingers) in [(0usize, 3u8), (1, 4)] {
            if card > 0 {
                h += 12.0;
            }
            let cap = format!("{} · click an action to change it", pad.head);
            let chips = pad.chips;
            h += self.card(y + h, |c, y| {
                let mut h = c.pad_header(y, fingers, &cap);
                for (row, tap) in [(0usize, false), (1, true)] {
                    if row > 0 {
                        c.sep(y + h);
                    }
                    h += c.gesture_row(y + h, fingers, tap, chips[card * 2 + row]);
                }
                h
            });
        }
        h += 12.0;
        let (shows_give_back, quit_does_the_same) = (pad.shows_give_back, pad.caption_adds_quit_does_the_same);
        h += self.card(y + h, |c, y| {
            let mut h = 0.0;
            if shows_give_back {
                let cap = format!("Undo: Windows uses its own gestures again from your next sign-in.{}", if quit_does_the_same { " Quit does the same." } else { "" });
                let button_w = c.cx.btn_w("Give back", None);
                h += c.row(y, "Give back to Windows", &[P::T(cap)], (button_w, 32.0), |c, x, y| {
                    c.button(Ctl::Pad(Pad::GiveBack), x, y, "Give back");
                }, None);
                c.sep(y + h);
            }
            h += c.more_row(y + h, "Reading, swipe distance, wait for a second gesture");
            if c.win.more_open[Step::Pad.index()] {
                for (key, title, cap) in [
                    ("touchpad.enabled", "Read touchpad gestures", "Also in admin windows."),
                    ("touchpad.swipe_mm", "Swipe distance", "How far fingers move before a swipe counts."),
                    ("touchpad.twice_ms", "Wait for a second gesture", "Only for gestures with a twice action."),
                ] {
                    c.sep(y + h);
                    h += c.setting_row(y + h, key, title, cap);
                }
            }
            h
        });
        h
    }

    fn pad_header(&mut self, y: f32, fingers: u8, cap: &str) -> f32 {
        let title = format!("{fingers} fingers");
        let h = self.header(y, &title, Some(fingers), cap);
        self.text_node(UIA_HeaderControlTypeId, &format!("{title}: {cap}"), None);
        h
    }

    fn chip_look(&self, chip: Chip) -> (Option<&'static str>, &'static str, u32) {
        let b = self.cx.c.t.b;
        match chip {
            Chip::OffInWindows => (Some(ICON_CHECK), "Off in Windows", b.good),
            Chip::OffWithReadingOff => (None, "Off in Windows", b.tx2),
            Chip::WindowsUsesIt => (None, "Windows uses it", b.tx2),
            Chip::CantRead => (Some(ICON_WARNING), "Can't read it", b.warn),
            Chip::BackAtNextSignIn => (None, "Back at next sign-in", b.tx2),
            Chip::PartlyWrittenBack => (Some(ICON_WARNING), "Partly written back", b.warn),
            Chip::NotWrittenBack => (Some(ICON_WARNING), "Not written back", b.warn),
        }
    }

    fn gesture_row(&mut self, y: f32, fingers: u8, tap: bool, chip: Chip) -> f32 {
        let b = self.cx.c.t.b;
        let motions: &[Motion] = if tap { &[Motion::Tap] } else { &[Motion::Left, Motion::Right, Motion::Up, Motion::Down] };
        let (x, picker_x) = (STEP_LEFT + 16.0, STEP_LEFT + 16.0 + 116.0 + 16.0);
        let pickers_w = STEP_LEFT + self.column_w - 16.0 - picker_x;
        let columns = if tap { 1 } else { 2 };
        let picker_w = (pickers_w - 8.0 * (columns as f32 - 1.0)) / columns as f32;
        let rows: Vec<usize> = motions.iter().filter_map(|motion| settings::GESTURE_ROWS.iter().position(|row| *row == (fingers, *motion))).collect();
        let mut line_y = 0.0;
        for line in rows.chunks(columns) {
            let line_h = line.iter().map(|&row| self.measured(|c| c.gesture_picker(row, 0.0, 0.0, picker_w))).fold(0.0, f32::max);
            for (column, &row) in line.iter().enumerate() {
                self.gesture_picker(row, picker_x + column as f32 * (picker_w + 8.0), y + 8.0 + line_y, picker_w);
            }
            line_y += line_h + 8.0;
        }
        let pickers_h: f32 = line_y - 8.0;
        self.cx.c.text(x, y + 14.0, 20.0, if tap { "Tap" } else { "Swipe" }, F::Bold, b.tx);
        let (icon, text, color) = self.chip_look(chip);
        let mut text_x = x;
        if let Some(icon) = icon {
            self.cx.icon(text_x, y + 36.0, 16.0, icon, F::IconSmall, color);
            text_x += 16.0;
        }
        self.cx.c.text(text_x, y + 36.0, 16.0, text, F::Small, b.tx2);
        let gesture = if tap { "tap" } else { "swipes" };
        self.text_node(UIA_TextControlTypeId, &format!("{fingers}-finger {gesture}: {text}"), None);
        8.0 + pickers_h.max(NAME_AND_STATE_H) + 8.0
    }

    fn direction_mark(&self, motion: Motion, x: f32, mark_y: f32) {
        let t = self.cx.c.t;
        let b = t.b;
        if t.hc {
            self.cx.c.stroke_rr((x + 6.5, mark_y + 0.5, 21.0, 21.0), 4.0, 1.0, op(b.acc));
        } else {
            self.cx.c.fill_rr((x + 6.0, mark_y, 22.0, 22.0), 4.0, op(b.held));
        }
        let mark = if t.dark && !t.hc { mix(b.acc_b, 0xFFFFFF, 0.28) } else { b.acc_b };
        let glyph = motion_glyph(motion);
        if glyph.is_empty() {
            self.cx.c.circle(x + 17.0, mark_y + 11.0, 3.0, Some(op(mark)), None);
        } else {
            let glyph_w = self.cx.c.width(glyph, F::IconTiny);
            self.cx.icon(x + 6.0 + (22.0 - glyph_w) / 2.0, mark_y, 22.0, glyph, F::IconTiny, mark);
        }
    }

    fn gesture_picker(&mut self, row: usize, x: f32, y: f32, w: f32) -> f32 {
        let b = self.cx.c.t.b;
        let (fingers, motion) = settings::GESTURE_ROWS[row];
        let settings = self.settings;
        let once = settings.rule(fingers, motion, 1);
        let twice = settings.rule(fingers, motion, 2);
        let ctl = Ctl::Picker(row);
        let open = self.win.menu.is_some_and(|menu| menu.row == row);
        let recording = self.win.rec == Some(Rec::Gesture { row, times: 1 }) || self.win.rec == Some(Rec::Gesture { row, times: 2 });
        let text = sp::menu::once_label(once.unwrap_or(Action::Nothing));
        let sub = if twice.is_some() { format!("Twice: {}", sp::menu::twice_label(twice)) } else { String::new() };
        let h = if sub.is_empty() { 32.0 } else { 40.0 };
        if recording || open {
            self.cx.c.fill_rr((x, y, w, h), 6.0, op(b.acc));
            self.cx.c.fill_rr((x + 2.0, y + 2.0, w - 4.0, h - 4.0), 4.0, op(b.card));
        } else {
            self.cx.c.boxed((x, y, w, h), 6.0, if self.cx.hovered(ctl) { mix(b.track, b.tx, 0.05) } else { b.track }, Some(b.line));
        }
        let mark_y = y + (h - 22.0) / 2.0;
        self.direction_mark(motion, x, mark_y);
        let label_x = x + 36.0;
        let label_w = w - 36.0 - 26.0;
        if recording {
            let ghost = "key";
            let ghost_w = self.cx.c.width(ghost, F::Small) + 12.0;
            self.cx.c.stroke_dash((label_x, mark_y, ghost_w, 22.0), 4.0, 1.0, op(b.tx3), DashStyleDash);
            self.cx.c.text(label_x + 6.0, mark_y, 22.0, ghost, F::Small, b.tx3);
        } else if sub.is_empty() {
            let shown = self.cx.c.fit(&text, F::Body, label_w);
            self.cx.c.text(label_x, y, 32.0, &shown, F::Body, b.tx);
        } else {
            let shown = self.cx.c.fit(&text, F::Body, label_w);
            self.cx.c.text(label_x, y + 2.0, 20.0, &shown, F::Body, b.tx);
            let shown_sub = self.cx.c.fit(&sub, F::Small, label_w);
            self.cx.c.text(label_x, y + 21.0, 16.0, &shown_sub, F::Small, b.tx2);
        }
        if !recording {
            let chevron_w = self.cx.c.width(ICON_CHEVRON_DOWN, F::IconTiny);
            self.cx.icon(x + w - 10.0 - chevron_w, y, h, ICON_CHEVRON_DOWN, F::IconTiny, b.tx2);
        }
        self.cx.ring((x, y, w, h), 6.0, ctl);
        self.hit(ctl, (x, y, w, h));
        self.cx.say(ctl, UIA_ComboBoxControlTypeId, &format!("{fingers} fingers, {}", motion_words(motion)), &sub, false, (None, Some(text)));
        h
    }

    fn menu_line(&mut self, menu: &Menu, at: usize, line: &sp::menu::Line, (x, y, w): (f32, f32, f32)) {
        let t = self.cx.c.t;
        let b = t.b;
        let ctl = Ctl::Item(at);
        let keyboard_on_it = self.win.last_input_was_a_key && menu.focus == at;
        let hot = self.cx.hovered(ctl) || keyboard_on_it;
        let (fill, ink, check) = match () {
            _ if line.on && t.hc => (Some(b.hi), b.on_acc, b.on_acc),
            _ if line.on => (Some(b.track), b.tx, b.acc),
            _ if hot => (Some(mix(b.card, b.tx, 0.05)), b.tx, b.acc),
            _ => (None, b.tx, b.acc),
        };
        if let Some(fill) = fill {
            self.cx.c.fill_rr((x, y, w, MENU_LINE_H), 4.0, op(fill));
        }
        if line.on {
            self.cx.icon(x + 10.0, y, MENU_LINE_H, ICON_CHECK, F::IconSmall, check);
        }
        let opens_more = matches!(line.does, Does::OpenFamily(_) | Does::OpenTwiceMenu);
        let room = w - 30.0 - 6.0 - if line.default { 52.0 } else { 0.0 } - if opens_more { 16.0 } else { 0.0 };
        let shown = self.cx.c.fit(&line.text, F::Body, room);
        self.cx.c.text(x + 30.0, y, MENU_LINE_H, &shown, F::Body, ink);
        let mut right_x = x + w - 10.0;
        if opens_more {
            let chevron_w = self.cx.c.width(ICON_CHEVRON_RIGHT, F::IconTiny);
            right_x -= chevron_w;
            self.cx.icon(right_x, y, MENU_LINE_H, ICON_CHEVRON_RIGHT, F::IconTiny, b.tx2);
            right_x -= 6.0;
        }
        if line.default {
            let default_w = self.cx.c.width("Default", F::Small);
            self.cx.c.text(right_x - default_w, y, MENU_LINE_H, "Default", F::Small, b.tx2);
        }
        if keyboard_on_it {
            self.cx.c.stroke_rr((x + 1.0, y + 1.0, w - 2.0, 26.0), 4.0, 2.0, op(b.tx));
        }
        self.hit(ctl, (x, y, w, MENU_LINE_H));
    }

    pub(super) fn menu(&mut self) {
        let Some(menu) = self.win.menu else { return };
        let t = self.cx.c.t;
        let b = t.b;
        let lines = sp::menu::menu_lines(&menu, self.settings);
        let (fingers, motion) = settings::GESTURE_ROWS[menu.row];
        let direction = if motion == Motion::Tap { "tap".to_string() } else { format!("swipe {}", motion.word()) };
        let head = match menu.digit_family {
            Some(family) => sp::menu::FAMILIES[family].0.to_string(),
            None if menu.times == 2 => format!("{fingers} fingers, {direction}, done twice"),
            None => format!("{fingers} fingers, {direction}"),
        };
        let small = menu.digit_family.is_some() || menu.times == 2;
        let menu_w = if small { 272.0 } else { 480.0 };
        let first_column_w = if small { menu_w - 8.0 } else { DES_K_COLUMN_W };
        let second_column_w = menu_w - 8.0 - 4.0 - first_column_w;
        let first_count = lines.iter().filter(|line| line.col == 0).count();
        let second_count = lines.iter().filter(|line| line.col == 1).count();
        let rows = first_count.max(second_count) as f32;
        let footer_rows = lines.iter().any(|line| line.col == 2) as u8 as f32 + lines.iter().any(|line| line.col == 3) as u8 as f32;
        let column_heads_h = if menu.digit_family.is_none() && menu.times == 1 { 24.0 } else { 0.0 };
        let menu_h = 4.0 + 24.0 + column_heads_h + rows * MENU_LINE_H + footer_rows * (9.0 + MENU_LINE_H) + 4.0;
        let chosen = lines.iter().position(|line| line.on && line.col < 2);
        let chosen_offset = chosen.map_or(0.0, |at| {
            let line = &lines[at];
            let above = lines.iter().take(at).filter(|other| other.col == line.col).count();
            4.0 + 24.0 + column_heads_h + above as f32 * MENU_LINE_H
        });
        let menu_y = (menu.picker_at.1 - chosen_offset).clamp(8.0, (self.win.client_h - menu_h - 8.0).max(8.0));
        let menu_x = menu.picker_at.0.min(self.win.client_w - menu_w - 16.0).max(8.0);
        self.cx.c.fill_rr((menu_x - 1.0, menu_y - 1.0, menu_w + 2.0, menu_h + 2.0), 9.0, op(if t.hc { b.tx } else { mix(b.bg, b.tx, 0.10) }));
        if !t.hc {
            self.cx.c.fill_rr((menu_x, menu_y + 4.0, menu_w, menu_h), 8.0, ui::color::alpha(0, 0.08));
        }
        self.cx.c.fill_rr((menu_x, menu_y, menu_w, menu_h), 8.0, op(b.card));
        self.hit(Ctl::Item(usize::MAX), (menu_x, menu_y, menu_w, menu_h));
        self.cx.c.text(menu_x + 14.0, menu_y + 4.0, 24.0, &head, F::SmallBold, b.tx2);
        let mut column_y = [menu_y + 28.0; 2];
        if column_heads_h > 0.0 {
            self.cx.c.text(menu_x + 14.0, menu_y + 28.0, 24.0, "des-k", F::SmallBold, b.tx2);
            self.cx.c.text(menu_x + 4.0 + first_column_w + 4.0 + 10.0, menu_y + 28.0, 24.0, "Windows and media", F::SmallBold, b.tx2);
            column_y = [menu_y + 52.0; 2];
        }
        let footer_y = menu_y + 4.0 + 24.0 + column_heads_h + rows * MENU_LINE_H;
        let mut footer_x = 0.0;
        let mut drew_rule = [false; 2];
        for (at, line) in lines.iter().enumerate() {
            let place = match line.col {
                0 | 1 => {
                    let column = if small { 0 } else { line.col as usize };
                    let y = column_y[column];
                    column_y[column] += MENU_LINE_H;
                    (menu_x + 4.0 + column as f32 * (first_column_w + 4.0), y, if column == 0 { first_column_w } else { second_column_w })
                }
                footer_col => {
                    let footer_row = (footer_col - 2) as usize;
                    let y = footer_y + footer_row as f32 * 37.0 + 9.0;
                    if !drew_rule[footer_row] {
                        self.cx.c.rule(menu_x + 4.0, y - 5.0, menu_w - 8.0, op(b.line));
                        drew_rule[footer_row] = true;
                        footer_x = 0.0;
                    }
                    let per_row = lines.iter().filter(|other| other.col == footer_col).count() as f32;
                    let w = if small { menu_w - 8.0 } else { (menu_w - 8.0 - 4.0 * (per_row - 1.0)) / per_row };
                    let x = menu_x + 4.0 + if small { 0.0 } else { footer_x };
                    footer_x += w + 4.0;
                    (x, y + if small { (lines.iter().take(at).filter(|other| other.col == footer_col).count()) as f32 * MENU_LINE_H } else { 0.0 }, w)
                }
            };
            self.menu_line(&menu, at, line, place);
        }
    }
}

#[cfg(test)]
mod tests;
