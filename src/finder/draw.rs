use super::*;
use super::rank::split_matched_letters;

const LEAST_SCREEN_LETTERS_SHOWN: usize = 4;
const KEY_CAP_SHADOW: f32 = 1.0;

fn runs_of_matched_letters(text: &str, matched: &[usize]) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = vec![];
    for (i, ch) in text.chars().enumerate() {
        let is_matched = matched.binary_search(&i).is_ok();
        match runs.last_mut() {
            Some((run, run_is_matched)) if *run_is_matched == is_matched => run.push(ch),
            _ => runs.push((ch.to_string(), is_matched)),
        }
    }
    runs
}

#[allow(clippy::too_many_arguments)]
fn draw_run_cut_with_ellipsis(c: &Canvas, x: f32, y: f32, right: f32, run: &str, font: F, ink: u32, color: u32) {
    let chars: Vec<char> = run.chars().collect();
    let first = |n: usize| chars[..n].iter().collect::<String>();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if x + c.width(&first(mid), font) <= right { lo = mid } else { hi = mid - 1 }
    }
    let kept = first(lo);
    let kept = kept.trim_end();
    c.text(x, y, ROW, kept, font, ink);
    c.text(x + c.width(kept, font), y, ROW, "…", F::Body, color);
}

#[allow(clippy::too_many_arguments)]
fn column_with_matches_in_bold(c: &Canvas, x: f32, y: f32, w: f32, text: &str, matched: &[usize], color: u32, matched_color: u32) {
    let runs = runs_of_matched_letters(text, matched);
    let font = |is_matched: bool| if is_matched { F::Bold } else { F::Body };
    let total: f32 = runs.iter().map(|(run, is_matched)| c.width(run, font(*is_matched))).sum();
    let room = if total <= w { w } else { w - c.width("…", F::Body) };
    let mut run_x = x;
    for (run, is_matched) in &runs {
        let (run_font, ink) = (font(*is_matched), if *is_matched { matched_color } else { color });
        let run_w = c.width(run, run_font);
        if run_x + run_w <= x + room {
            c.text(run_x, y, ROW, run, run_font, ink);
            run_x += run_w;
            continue;
        }
        return draw_run_cut_with_ellipsis(c, run_x, y, x + room, run, run_font, ink, color);
    }
}

fn fit_screen_keeping_twin_number(c: &Canvas, name: &str, then: &str, w: f32) -> String {
    let whole = format!("{name}{then}");
    if c.width(&whole, F::Small) <= w {
        return whole;
    }
    let (base, end) = match name.rsplit_once(" #") {
        Some((base, n)) if !n.is_empty() && n.chars().all(|d| d.is_ascii_digit()) => (base, format!(" #{n}{then}")),
        _ => (name, then.to_string()),
    };
    c.fit(base, F::Small, w - c.width(&end, F::Small)) + &end
}

fn fit_screen_or_nothing(c: &Canvas, screen: &str, w: f32) -> String {
    let cut = fit_screen_keeping_twin_number(c, screen, "", w);
    match cut.find('…') {
        Some(i) if cut != screen && cut[..i].chars().count() < LEAST_SCREEN_LETTERS_SHOWN => String::new(),
        _ => cut,
    }
}

fn named_place(c: &Canvas, name: &str, screen: Option<&str>, unplugged: bool, w: f32) -> (String, String) {
    let tail = if unplugged { " · unplugged" } else { "" };
    if let Some(screen) = screen {
        let rest = format!(" · {screen}{tail}");
        if c.width(name, F::Small) + c.width(&rest, F::Small) <= w {
            return (name.to_string(), rest);
        }
        let screen = fit_screen_or_nothing(c, screen, w - c.width(&format!("{name} · "), F::Small) - c.width(tail, F::Small));
        if !screen.is_empty() {
            return (name.to_string(), format!(" · {screen}{tail}"));
        }
    }
    (c.fit_name(name, F::Small, w - c.width(tail, F::Small)), tail.to_string())
}

fn chip(c: &Canvas, row: &Row, y: f32, chosen: bool, bg: u32) {
    let (b, hc) = (c.t.b, c.t.hc);
    let ws_index = (row.workspace_number.max(1) - 1).min(8);
    let color = b.ws[ws_index];
    let (label, font) = if row.pinned { ("\u{E718}".to_string(), F::IconSmall) } else { (row.workspace_number.to_string(), F::SmallBold) };
    let label_w = c.width(&label, font);
    let w = (label_w + 10.0).max(20.0);
    let at = (CHIP_RIGHT - w, y + (ROW - 18.0) / 2.0, w, 18.0);
    let full = row.on_screen && !row.unplugged;
    let soft = !row.on_screen && !row.unplugged;
    let (fill, edge, ink) = match (hc, chosen) {
        (true, true) if soft => (bg, Some(b.on_acc), b.on_acc),
        (true, true) => (b.on_acc, None, b.acc),
        (true, false) if full => (color, None, b.on_ws[ws_index]),
        (true, false) if soft => (bg, Some(b.tx), b.tx),
        (true, false) => (bg, Some(b.tx3), b.tx2),
        _ if full => (color, (b.ws_edge > 0.0).then(|| mix(color, 0, b.ws_edge)), b.on_ws[ws_index]),
        _ if soft => (mix(b.card, color, 0.4), Some(mix(b.card, color, 0.7)), b.tx),
        _ => (bg, Some(b.tx3), b.tx2),
    };
    c.boxed(at, 4.0, fill, edge);
    c.text(at.0 + (w - label_w) / 2.0, at.1, 18.0, &label, font, ink);
}

fn draw_chosen_bar_like_the_settings_side_list(c: &Canvas, y: f32) {
    let (b, hc) = (c.t.b, c.t.hc);
    c.fill_rr((ROW_X, y + 10.0, 3.0, 16.0), 1.5, op(if hc { b.on_acc } else { b.acc }));
}

fn draw_place(c: &Canvas, session: &Session, row: &Row, y: f32, closing: bool, ink: impl Fn(u32) -> u32) {
    let b = c.t.b;
    let (workspace_name, rest) = match () {
        _ if closing => (String::new(), "Closing…".to_string()),
        _ if !row.ws_name.is_empty() => named_place(c, &row.ws_name, (row.unplugged || session.present_screens > 1).then_some(row.screen_name.as_str()), row.unplugged, SCREEN_W),
        _ if row.unplugged => (String::new(), fit_screen_keeping_twin_number(c, &row.screen_name, " · unplugged", SCREEN_W)),
        _ if session.present_screens > 1 => (String::new(), fit_screen_keeping_twin_number(c, &row.screen_name, "", SCREEN_W)),
        _ => (String::new(), String::new()),
    };
    let rest_x = SCREEN_RIGHT - c.width(&rest, F::Small);
    c.text(rest_x - c.width(&workspace_name, F::Small), y, ROW, &workspace_name, F::Small, ink(b.tx));
    c.text(rest_x, y, ROW, &rest, F::Small, ink(b.tx2));
}

fn draw_row(c: &Canvas, session: &Session, row: &Row, y: f32, chosen: bool, hover: bool) {
    let (b, hc) = (c.t.b, c.t.hc);
    let closing = session.closing.contains(&row.hwnd);
    let at = (ROW_X, y, ROW_W, ROW);
    let bg = match () {
        _ if chosen && hc => b.acc,
        _ if chosen => mix(b.card, b.acc, 0.10),
        _ if hover && !hc => b.track,
        _ => b.card,
    };
    if hover && hc && !chosen {
        c.boxed(at, 6.0, bg, Some(b.acc));
    } else if bg != b.card {
        c.fill_rr(at, 6.0, op(bg));
    }
    if chosen {
        draw_chosen_bar_like_the_settings_side_list(c, y);
    }
    let ink = |color: u32| if hc && chosen { b.on_acc } else { color };
    let fade_while_closing = |color: u32| if closing { mix(bg, color, 0.45) } else { color };
    let icon_y = y + (ROW - ICON) / 2.0;
    c.icon(ROW_X + ROW_PAD, icon_y, ICON, row.icon);
    if closing {
        c.fill_rr((ROW_X + ROW_PAD, icon_y, ICON, ICON), 0.0, alpha(bg, 0.55));
    }
    let (program_letters, title_letters) = split_matched_letters(row);
    column_with_matches_in_bold(c, PROGRAM_X, y, PROGRAM_W, &row.program, &program_letters, fade_while_closing(ink(b.tx2)), fade_while_closing(ink(b.tx)));
    column_with_matches_in_bold(c, TITLE_X, y, TITLE_W, &row.title, &title_letters, fade_while_closing(ink(b.tx)), fade_while_closing(ink(b.tx)));
    draw_place(c, session, row, y, closing, ink);
    if !closing {
        chip(c, row, y, chosen, bg);
    }
}

fn key_item(c: &Canvas, x: f32, y: f32, keys: &[&str], label: &str, greyed: bool) -> f32 {
    let b = c.t.b;
    let fade = |color: u32| if greyed { mix(b.band, color, 0.45) } else { color };
    let cap_y = y + (KEY_LINE - 20.0) / 2.0;
    let mut x = x;
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            x += 4.0;
        }
        let key_w = c.width(key, F::Small);
        let w = (key_w + 12.0).max(20.0);
        c.fill_rr((x, cap_y + KEY_CAP_SHADOW, w, 20.0), 4.0, op(fade(b.key_edge)));
        c.boxed((x, cap_y, w, 20.0), 4.0, fade(b.key), Some(fade(b.key_edge)));
        c.text(x + (w - key_w) / 2.0, cap_y, 20.0, key, F::Small, fade(b.tx));
        x += w;
    }
    x += 8.0;
    c.text(x, y, KEY_LINE, label, F::Small, fade(b.tx2));
    x + c.width(label, F::Small)
}

fn draw_search_box(c: &Canvas, session: &Session, typed_for_render_tests: Option<&str>) {
    let b = c.t.b;
    c.text(SIDE_PADDING, 0.0, SEARCH_BOX - 1.0, "\u{E721}", F::Icon, b.tx2);
    if let Some(count) = session.count_text() {
        c.text(WIDTH - SIDE_PADDING - c.width(&count, F::Small), 0.0, SEARCH_BOX - 1.0, &count, F::Small, b.tx2);
    }
    if let Some(query) = typed_for_render_tests {
        let y = (SEARCH_BOX - 1.0 - SEARCH_TEXT_H) / 2.0;
        let caret = if query.is_empty() {
            c.text(SEARCH_TEXT_X + 1.0, y, SEARCH_TEXT_H, PLACEHOLDER, F::Body, b.tx2);
            SEARCH_TEXT_X
        } else {
            c.text(SEARCH_TEXT_X, y, SEARCH_TEXT_H, query, F::Body, b.tx);
            SEARCH_TEXT_X + c.width(query, F::Body) + 1.0
        };
        c.fill_rr((caret, y, 1.0, SEARCH_TEXT_H), 0.0, op(b.tx));
    }
    c.rule(0.0, SEARCH_BOX - 1.0, WIDTH, op(b.line));
}

fn draw_list(c: &Canvas, session: &Session) {
    let b = c.t.b;
    let top = SEARCH_BOX + LIST_PADDING;
    match session.empty_text() {
        Some("No match") => {
            c.text(ROW_X + 40.0, top + 8.0, 20.0, "No match", F::Body, b.tx2);
            c.text(ROW_X + 40.0, top + 28.0, 16.0, "Windows on Windows' own desktops and paused Store apps aren't listed.", F::Small, b.tx2);
        }
        Some(empty) => c.text(ROW_X + 40.0, top, ROW, empty, F::Body, b.tx2),
        None => {}
    }
    for (k, &(i, _)) in session.shown.iter().enumerate().skip(session.scroll).take(ROWS) {
        draw_row(c, session, &session.rows[i], top + (k - session.scroll) as f32 * ROW, k == session.selected, session.hover == Some(k));
    }
    let shown = session.shown.len();
    if shown > ROWS {
        let track = ROWS as f32 * ROW - 12.0;
        let thumb_h = track * ROWS as f32 / shown as f32;
        let thumb_y = top + (track - thumb_h) * session.scroll as f32 / (shown - ROWS) as f32;
        c.fill_rr((WIDTH - 6.0, thumb_y, 3.0, thumb_h), 1.5, op(b.tx3));
    }
}

fn draw_note(c: &Canvas, session: &Session, note: Note) {
    let b = c.t.b;
    let NoteText { icon, line, grey_line_under, warns } = note.text(&session.main_display_name);
    let y = SEARCH_BOX + session.list_h();
    c.boxed((8.0, y, WIDTH - 16.0, session.note_h() - 8.0), 6.0, b.bg, Some(b.line));
    c.text(20.0, y + 8.0, 20.0, icon, F::Icon, if warns { b.warn } else { b.tx2 });
    c.text(48.0, y + 8.0, 20.0, line, F::Bold, b.tx);
    if let Some(under) = grey_line_under {
        c.text(48.0, y + 28.0, 16.0, &c.fit(&under, F::Small, WIDTH - 16.0 - 52.0), F::Small, b.tx2);
    }
}

fn draw_key_line(c: &Canvas, session: &Session, height: f32) {
    let (b, hc) = (c.t.b, c.t.hc);
    let y = height - KEY_LINE;
    c.fill_rr((0.0, y, WIDTH, KEY_LINE), 0.0, op(if hc { b.card } else { b.band }));
    c.rule(0.0, y, WIDTH, op(b.line));
    let only_esc_works = session.shown.is_empty();
    let mut x = SIDE_PADDING;
    for (keys, label) in [(&["Enter"][..], "Go to"), (&["Shift", "Enter"][..], "Bring here"), (&["Ctrl", "W"][..], "Close window")] {
        x = key_item(c, x, y, keys, label, only_esc_works) + 20.0;
    }
    let esc = key_item(&c.measuring(), 0.0, y, &["Esc"], "Cancel", false);
    key_item(c, WIDTH - SIDE_PADDING - esc, y, &["Esc"], "Cancel", false);
}

pub(super) fn draw(c: &Canvas, session: &Session, typed_for_render_tests: Option<&str>) {
    let b = c.t.b;
    let height = session.height();
    c.fill_rr((0.0, 0.0, WIDTH, height), 0.0, op(b.card));
    draw_search_box(c, session, typed_for_render_tests);
    draw_list(c, session);
    if let Some(note) = session.note {
        draw_note(c, session, note);
    }
    draw_key_line(c, session, height);
}

pub(super) fn paint(hwnd: HWND) {
    let mut paint = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    ui::canvas::buffered(dc, 0, 0, client.right, client.bottom, |back| {
        SESSION.with_borrow(|session| {
            if let Some(session) = session {
                let fonts = ui::fonts::fonts(session.scale);
                draw(&Canvas::new(back, true, session.scale, ui::theme(), &fonts), session, None);
            }
        });
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let _ = unsafe { EndPaint(hwnd, &paint) };
}

#[cfg(test)]
mod tests;
