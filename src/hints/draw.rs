use super::*;
use super::rows::{Does, GestureRow, KeyRow, Pad, PadNote, View, caps, list, touchpad_column_words};

const FINGER_HEADER: f32 = 39.0;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) id: i32,
    pub(super) bx: Bx,
    pub(super) back: u32,
    pub(super) label: &'static str,
    pub(super) scrolls: bool,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Fit {
    pub(super) height: f32,
    pub(super) content: f32,
    pub(super) shown: f32,
}

pub(super) fn keys_w(c: &Canvas, combos: &[Vec<String>]) -> f32 {
    let measuring = c.measuring();
    let caps: f32 = combos.iter().map(|combo| combo.iter().map(|key| measuring.key_cap(0.0, 0.0, KEY_CAP_H, key, false) + 4.0).sum::<f32>() - 4.0).sum();
    caps + combos.len().saturating_sub(1) as f32 * (16.0 + c.width("or", F::Small))
}

pub(super) fn draw_keys(c: &Canvas, x: f32, centre_y: f32, combos: &[Vec<String>], held: bool) -> f32 {
    let mut x = x;
    for (i, combo) in combos.iter().enumerate() {
        if i > 0 {
            c.text(x + 8.0, centre_y - 8.0, 16.0, "or", F::Small, c.t.b.tx2);
            x += 16.0 + c.width("or", F::Small);
        }
        for (j, key) in combo.iter().enumerate() {
            if j > 0 {
                x += 4.0;
            }
            x += c.key_cap(x, centre_y - KEY_CAP_H / 2.0, KEY_CAP_H, key, held);
        }
    }
    x
}

pub(super) fn header(c: &Canvas, (x, y, w): (f32, f32, f32), title: &str, fingers: Option<u8>, dim: bool) -> f32 {
    let (t, b) = (c.t, c.t.b);
    let h = if fingers.is_some() { FINGER_HEADER } else { CARD_HEADER };
    let tint = match () {
        _ if t.hc => b.card,
        _ if dim => b.track,
        _ => mix(b.card, b.acc_a, 0.09),
    };
    c.fill_rr((x + 1.0, y + 1.0, w - 2.0, h - 1.0), 7.0, op(tint));
    c.fill_rr((x + 1.0, y + h / 2.0, w - 2.0, h / 2.0 - 1.0), 0.0, op(tint));
    c.rule(x, y + h - 1.0, w, op(b.line));
    let mut title_x = x + 16.0;
    if let Some(fingers) = fingers {
        let fill = if dim { b.tx3 } else { b.acc_b };
        c.circle(title_x + 11.0, y + h / 2.0, 11.0, Some(op(fill)), None);
        let count = fingers.to_string();
        c.text(title_x + 11.0 - c.width(&count, F::SmallBold) / 2.0, y + (h - 22.0) / 2.0, 22.0, &count, F::SmallBold, b.on_acc_b);
        title_x += 32.0;
    }
    c.text(title_x, y, h - 1.0, title, F::Bold, if dim { b.tx3 } else { b.tx });
    h
}

pub(super) fn key_card(c: &Canvas, x: f32, y: f32, title: &str, rows: &[KeyRow]) -> f32 {
    let b = c.t.b;
    let h = CARD_HEADER + rows.len() as f32 * KEY_ROW;
    c.boxed((x, y, KEYBOARD_COLUMN_W, h), 8.0, b.card, Some(b.line));
    let mut row_y = y + header(c, (x, y, KEYBOARD_COLUMN_W), title, None, false);
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            c.rule(x + 1.0, row_y, KEYBOARD_COLUMN_W - 2.0, op(b.line));
        }
        let right = x + KEYBOARD_COLUMN_W - 16.0;
        let keys_width = if row.keys.is_empty() { c.width("No key", F::Small) } else { keys_w(c, &row.keys) };
        if row.keys.is_empty() {
            c.text(right - keys_width, row_y, KEY_ROW, "No key", F::Small, b.tx3);
        } else {
            draw_keys(c, right - keys_width, row_y + KEY_ROW / 2.0, &row.keys, false);
        }
        c.text(x + 16.0, row_y, KEY_ROW, &c.fit(&row.title, F::Body, KEYBOARD_COLUMN_W - 48.0 - keys_width), F::Body, b.tx);
        row_y += KEY_ROW;
    }
    row_y
}

pub(super) fn gesture(c: &Canvas, x: f32, y: f32, w: f32, gesture: &GestureRow, dim: bool) -> f32 {
    let (t, b) = (c.t, c.t.b);
    let glyph = match gesture.motion {
        Motion::Left => "\u{E72B}",
        Motion::Right => "\u{E72A}",
        Motion::Up => "\u{E74A}",
        Motion::Down => "\u{E74B}",
        Motion::Tap => "\u{E815}",
    };
    let mark = if dim { b.tx3 } else { b.acc };
    match () {
        _ if t.hc => c.stroke_rr((x + 0.5, y + 0.5, 19.0, 19.0), 4.0, 1.0, op(mark)),
        _ if dim => c.fill_rr((x, y, 20.0, 20.0), 4.0, op(b.track)),
        _ => c.fill_rr((x, y, 20.0, 20.0), 4.0, op(b.held)),
    }
    c.text(x + (20.0 - c.width(glyph, F::IconTiny)) / 2.0, y, 20.0, glyph, F::IconTiny, mark);
    let (line_x, line_w) = (x + 26.0, w - 26.0);
    let ink = if dim { b.tx3 } else { b.tx };
    let mut h = 20.0;
    match &gesture.once {
        Does::Name(name) => c.text(line_x, y, 20.0, &c.fit(name, F::Body, line_w), F::Body, ink),
        Does::Nothing => c.text(line_x, y, 20.0, "Nothing", F::Body, b.tx3),
        Does::Types(keys) => {
            c.text(line_x, y - 1.0, KEY_CAP_H, "Types", F::Body, ink);
            draw_keys(c, line_x + c.width("Types", F::Body) + 6.0, y + 10.0, std::slice::from_ref(keys), false);
            h = KEY_CAP_H;
        }
    }
    if let Some(twice) = &gesture.twice {
        c.text(line_x, y + h, 16.0, &c.fit(twice, F::Small, line_w), F::Small, if dim { b.tx3 } else { b.tx2 });
        h += 16.0;
    }
    h
}

pub(super) fn gesture_card(c: &Canvas, x: f32, y: f32, fingers: u8, gestures: &[GestureRow], dim: bool) -> f32 {
    let b = c.t.b;
    let column = (TOUCHPAD_COLUMN_W - 32.0 - 60.0 - 12.0) / 2.0;
    let gesture_x = x + 16.0 + 44.0 + 16.0;
    let measuring = c.measuring();
    let row_h = |left: &GestureRow, right: &GestureRow| gesture(&measuring, 0.0, 0.0, column, left, dim).max(gesture(&measuring, 0.0, 0.0, column, right, dim));
    let (first_row_h, second_row_h) = (row_h(&gestures[0], &gestures[1]), row_h(&gestures[2], &gestures[3]));
    let swipe_h = 8.0 + first_row_h + 6.0 + second_row_h + 8.0;
    let tap_h = (8.0 + gesture(&measuring, 0.0, 0.0, column, &gestures[4], dim) + 8.0).max(40.0);
    let h = FINGER_HEADER + swipe_h + tap_h;
    c.boxed((x, y, TOUCHPAD_COLUMN_W, h), 8.0, b.card, Some(b.line));
    let mut row_y = y + header(c, (x, y, TOUCHPAD_COLUMN_W), &format!("{fingers} fingers"), Some(fingers), dim);
    let label = if dim { b.tx3 } else { b.tx };
    c.text(x + 16.0, row_y + 10.0, 20.0, "Swipe", F::Bold, label);
    gesture(c, gesture_x, row_y + 8.0, column, &gestures[0], dim);
    gesture(c, gesture_x + column + 12.0, row_y + 8.0, column, &gestures[1], dim);
    gesture(c, gesture_x, row_y + 8.0 + first_row_h + 6.0, column, &gestures[2], dim);
    gesture(c, gesture_x + column + 12.0, row_y + 8.0 + first_row_h + 6.0, column, &gestures[3], dim);
    row_y += swipe_h;
    c.rule(x + 1.0, row_y, TOUCHPAD_COLUMN_W - 2.0, op(b.line));
    c.text(x + 16.0, row_y, tap_h, "Tap", F::Bold, label);
    let tap_gesture_h = gesture(&measuring, 0.0, 0.0, column, &gestures[4], dim);
    gesture(c, gesture_x, row_y + (tap_h - tap_gesture_h) / 2.0, column, &gestures[4], dim);
    row_y + tap_h
}

pub(super) fn button_w(c: &Canvas, label: &str) -> f32 {
    c.width(label, F::Body) + 30.0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn note(c: &Canvas, places: &mut Vec<Place>, (x, y, w): (f32, f32, f32), (icon, color): (&str, u32), title: &str, line: &str, buttons: &[(i32, &'static str)], scrolls: bool) -> f32 {
    let b = c.t.b;
    let buttons_w: f32 = buttons.iter().map(|(_, label)| button_w(c, label) + 8.0).sum::<f32>();
    let line_w = w - 24.0 - 28.0 - if buttons_w > 0.0 { buttons_w + 4.0 } else { 0.0 };
    let measuring = c.measuring();
    let text_h = measuring.para(0.0, 0.0, line_w, 20.0, &[(title, F::Bold, 0)]) + measuring.para(0.0, 0.0, line_w, 16.0, &[(line, F::Small, 0)]);
    let inner = text_h.max(if buttons.is_empty() { 0.0 } else { BUTTON_H });
    let h = 20.0 + inner;
    c.boxed((x, y, w, h), 6.0, b.card, Some(b.line));
    c.text(x + 12.0, y + 12.0, 16.0, icon, F::Icon, color);
    let title_y = y + 10.0 + (inner - text_h) / 2.0;
    let title_h = c.para(x + 40.0, title_y, line_w, 20.0, &[(title, F::Bold, b.tx)]);
    c.para(x + 40.0, title_y + title_h, line_w, 16.0, &[(line, F::Small, b.tx2)]);
    let mut button_x = x + w - 12.0;
    for &(id, label) in buttons.iter().rev() {
        let w = button_w(c, label);
        button_x -= w;
        places.push(Place { id, bx: (button_x, y + (h - BUTTON_H) / 2.0, w, BUTTON_H), back: b.card, label, scrolls });
        button_x -= 8.0;
    }
    h
}

fn keyboard_column(c: &Canvas, view: &View, top: f32) -> f32 {
    let b = c.t.b;
    c.text(SIDE_PADDING, top, 20.0, "Keyboard", F::Bold, b.tx);
    let mut y = key_card(c, SIDE_PADDING, top + 28.0, "Move around", &view.around) + 12.0;
    y = key_card(c, SIDE_PADDING, y, "Move windows", &view.windows);
    y += 10.0 + c.para(SIDE_PADDING, y + 10.0, KEYBOARD_COLUMN_W, 16.0, &[(view.act_on_line, F::Small, b.tx2)]);
    y += 6.0 + c.para(SIDE_PADDING, y + 6.0, KEYBOARD_COLUMN_W, 16.0, &[(REMOTE_APP_LINE, F::Small, b.tx2)]);
    if view.copilot {
        c.text(SIDE_PADDING, y + 10.0, 16.0, COPILOT_LINE, F::Small, b.tx2);
        y += 26.0;
    }
    y
}

fn touchpad_column(c: &Canvas, places: &mut Vec<Place>, view: &View, top: f32) -> f32 {
    let b = c.t.b;
    let (status, note_words, button) = touchpad_column_words(view.pad);
    let right = TOUCHPAD_COLUMN_X + TOUCHPAD_COLUMN_W;
    c.text(TOUCHPAD_COLUMN_X, top, 20.0, "Touchpad", F::Bold, b.tx);
    let status_w = c.width(status, F::Small);
    c.text(right - status_w, top, 20.0, status, F::Small, b.tx2);
    if view.pad == Pad::On {
        c.text(right - status_w - 16.0, top, 20.0, "\u{E73E}", F::IconSmall, b.good);
    }
    let mut y = top + 28.0;
    if let Some(PadNote { icon, title, line, warns }) = &note_words {
        let ids: Vec<(i32, &'static str)> = button.map(|label| (ID_TOUCHPAD_NOTE, label)).into_iter().collect();
        y += note(c, places, (TOUCHPAD_COLUMN_X, y, TOUCHPAD_COLUMN_W), (icon, if *warns { b.warn } else { b.tx2 }), title, line, &ids, true) + 12.0;
    }
    let dim = view.pad != Pad::On;
    for (i, (fingers, gestures)) in view.cards.iter().enumerate() {
        if i > 0 {
            y += 12.0;
        }
        y = gesture_card(c, TOUCHPAD_COLUMN_X, y, *fingers, gestures, dim);
    }
    y
}

pub(super) fn middle(c: &Canvas, places: &mut Vec<Place>, view: &View, top: f32) -> f32 {
    let left = keyboard_column(c, view, top);
    let right = touchpad_column(c, places, view, top);
    let inset_by_one = top - 1.0;
    left.max(right) + 12.0 - inset_by_one
}

pub(super) fn foot_h(c: &Canvas, rec: &Rec, save_error: Option<&str>) -> f32 {
    let mut scratch = vec![];
    1.0 + 16.0 + foot_note(&c.measuring(), &mut scratch, rec, save_error, 0.0).map_or(0.0, |h| h + 12.0) + BUTTON_H + 20.0
}

pub(super) fn foot_note(c: &Canvas, places: &mut Vec<Place>, rec: &Rec, save_error: Option<&str>, y: f32) -> Option<f32> {
    let b = c.t.b;
    let at = (SIDE_PADDING, y, CLIENT_W - 2.0 * SIDE_PADDING);
    Some(match (rec, save_error) {
        (Rec::Recording(None), _) => note(c, places, at, ("\u{E765}", b.acc), "Press the new key", "Hold Win, Ctrl, Alt or Shift with a key. If Windows uses it, des-k takes it over. Esc alone cancels.", &[(ID_CANCEL_RECORDING, "Cancel")], false),
        (Rec::Recording(Some((title, line))), _) => note(c, places, at, ("\u{E7BA}", b.warn), title, line, &[(ID_CANCEL_RECORDING, "Cancel")], false),
        (Rec::Clash { title, sub, .. }, _) => note(c, places, at, ("\u{E7BA}", b.warn), title, sub, &[(ID_MOVE_IT_HERE, "Move it here"), (ID_CANCEL_RECORDING, "Cancel")], false),
        (Rec::Idle, Some(why)) => note(c, places, at, ("\u{E7BA}", b.warn), "Not saved", why, &[], false),
        (Rec::Idle, None) => return None,
    })
}

fn draw_key_field_waiting_or_clashed(c: &Canvas, rec: &Rec, x: f32, y: f32, centre_y: f32) {
    let (t, b) = (c.t, c.t.b);
    let inner = match rec {
        Rec::Clash { combo, .. } => keys_w(c, &[caps(combo)]),
        _ => c.width("key", F::Small) + 14.0,
    };
    let field = (x, y, inner + 10.0, BUTTON_H);
    c.fill_rr(field, 6.0, op(if t.hc { b.bg } else { b.card }));
    c.stroke_rr((field.0 + 1.0, field.1 + 1.0, field.2 - 2.0, field.3 - 2.0), 5.0, 2.0, op(b.acc));
    match rec {
        Rec::Clash { combo, .. } => {
            draw_keys(c, x + 5.0, centre_y, &[caps(combo)], true);
        }
        _ => {
            let gap = (x + 5.0, centre_y - KEY_CAP_H / 2.0, inner, KEY_CAP_H);
            c.stroke_dash((gap.0 + 0.5, gap.1 + 0.5, gap.2 - 1.0, gap.3 - 1.0), 4.0, 1.0, op(b.tx3), windows::Win32::Graphics::GdiPlus::DashStyleDash);
            c.text(gap.0 + 7.0, gap.1, KEY_CAP_H, "key", F::Small, b.tx3);
        }
    }
}

pub(super) fn footer(c: &Canvas, places: &mut Vec<Place>, view: &View, rec: &Rec, save_error: Option<&str>, top: f32, height: f32) {
    let (t, b) = (c.t, c.t.b);
    c.fill_rr((0.0, top, CLIENT_W, height - top), 0.0, op(if t.hc { b.bg } else { b.band }));
    c.rule(0.0, top, CLIENT_W, op(b.line));
    let mut y = top + 1.0 + 16.0;
    if let Some(h) = foot_note(c, places, rec, save_error, y) {
        y += h + 12.0;
    }
    let back = if t.hc { b.bg } else { b.band };
    let centre_y = y + BUTTON_H / 2.0;
    let mut x = SIDE_PADDING;
    let button = |x: f32, id: i32, label: &'static str, places: &mut Vec<Place>| {
        let w = button_w(c, label);
        places.push(Place { id, bx: (x, y, w, BUTTON_H), back, label, scrolls: false });
        x + w
    };
    match rec {
        Rec::Idle if view.opens_with.is_empty() => {
            c.text(x, y, BUTTON_H, "Opens with: no key", F::Body, b.tx2);
            x += c.width("Opens with: no key", F::Body) + 8.0;
            button(x, ID_SET_OR_CHANGE, "Set key", places);
        }
        Rec::Idle => {
            c.text(x, y, BUTTON_H, "Opens with", F::Body, b.tx2);
            x += c.width("Opens with", F::Body) + 8.0;
            x = draw_keys(c, x, centre_y, &list(&view.opens_with), false) + 8.0;
            x = button(x, ID_SET_OR_CHANGE, "Change", places) + 8.0;
            button(x, ID_REMOVE, "Remove", places);
        }
        Rec::Recording(_) | Rec::Clash { .. } => {
            c.text(x, y, BUTTON_H, "Opens with", F::Body, b.tx2);
            x += c.width("Opens with", F::Body) + 8.0;
            draw_key_field_waiting_or_clashed(c, rec, x, y, centre_y);
        }
    }
    let w = button_w(c, "Open settings");
    places.push(Place { id: ID_SETTINGS, bx: (CLIENT_W - SIDE_PADDING - w, y, w, BUTTON_H), back, label: "Open settings", scrolls: false });
}

fn cover_what_scrolled_above_the_middle_with_the_title(c: &Canvas, scroll: f32) {
    let b = c.t.b;
    c.fill_rr((0.0, 0.0, CLIENT_W, MIDDLE_TOP), 0.0, op(b.bg));
    c.text(SIDE_PADDING, 16.0, 32.0, TITLE, F::Heading, b.tx);
    c.text(SIDE_PADDING, 52.0, 20.0, "Every des-k shortcut and gesture, as set now. Esc closes this.", F::Body, b.tx2);
    if scroll > 0.5 {
        c.rule(0.0, MIDDLE_TOP, CLIENT_W, op(b.line));
    }
}

pub(super) fn compose(c: &Canvas, places: &mut Vec<Place>, view: &View, rec: &Rec, save_error: Option<&str>, height: f32, scroll: f32) -> Fit {
    let b = c.t.b;
    let foot = foot_h(c, rec, save_error);
    let shown = (height - foot - MIDDLE_TOP).max(0.0);
    let content = middle(&c.measuring(), &mut vec![], view, MIDDLE_TOP + 1.0);
    let scroll = scroll.clamp(0.0, (content - shown).max(0.0));
    c.fill_rr((0.0, 0.0, CLIENT_W, height), 0.0, op(b.bg));
    middle(c, places, view, MIDDLE_TOP + 1.0 - scroll);
    cover_what_scrolled_above_the_middle_with_the_title(c, scroll);
    footer(c, places, view, rec, save_error, height - foot, height);
    if content > shown + 0.5 {
        let thumb_h = ((shown - 8.0) * shown / content).max(24.0);
        let thumb_y = MIDDLE_TOP + 4.0 + scroll / (content - shown) * (shown - 8.0 - thumb_h);
        c.fill_rr((CLIENT_W - 5.0, thumb_y, 2.0, thumb_h), 1.0, op(b.tx3));
    }
    Fit { height, content, shown }
}

pub(super) fn paint_button(c: &Canvas, place: &Place, (x, y, w, h): Bx, pressed: bool, focus: bool) {
    let b = c.t.b;
    let fill = if pressed { mix(b.card, b.tx, 0.12) } else { b.card };
    c.boxed((x, y, w, h), 6.0, if c.t.hc { b.bg } else { fill }, Some(b.line));
    let label_w = c.width(place.label, F::Body);
    c.text(x + (w - label_w) / 2.0, y, h, place.label, F::Body, b.tx);
    if focus {
        c.stroke_rr((x - 3.0, y - 3.0, w + 6.0, h + 6.0), 9.0, 2.0, op(b.tx));
    }
}
