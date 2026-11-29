use super::*;
use crate::settings_page::cards::attention::WORDS;
use crate::settings_page::cards::colors::path_of;
use crate::settings_page::cards::names::{NameRow, name_edit, state_and_saved_text, name_look, name_title};

thread_local! {
    pub(super) static BOX_EDIT: std::cell::Cell<Option<HWND>> = const { std::cell::Cell::new(None) };
    static BOX_OWN_PROC: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    pub(super) static BOX_FONT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    pub(super) static BOX_FIELD_AS_TAKEN: RefCell<Option<(Ctl, Option<String>)>> = const { RefCell::new(None) };
    pub(super) static BOX_EMPTY_HINT: RefCell<(String, u32)> = const { RefCell::new((String::new(), 0)) };
}

pub(super) fn make_box(page: HWND, program: HINSTANCE) {
    let style = WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let Ok(e) = (unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), w!(""), style, 0, 0, 0, 0, Some(page), None, Some(program), None) }) else {
        return warn!("settings page: no text box for the popup words and names");
    };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    BOX_OWN_PROC.set(unsafe { SetWindowLongPtrW(e, GWLP_WNDPROC, box_proc as *const () as isize) });
    BOX_EDIT.set(Some(e));
}

pub(super) fn edit_text(e: HWND) -> String {
    let mut buf = [0u16; settings::ATTENTION_MAX + 1];
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let n = unsafe { GetWindowTextW(e, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn caret_to_end(e: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let end = unsafe { GetWindowTextLengthW(e) } as usize;
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SendMessageW(e, EM_SETSEL, Some(WPARAM(end)), Some(LPARAM(end as isize))) };
}

fn set_text_caret_at_end(e: HWND, text: &str) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowTextW(e, &windows::core::HSTRING::from(text)) };
    caret_to_end(e);
}

struct BoxWish {
    page: HWND,
    field: Option<(Ctl, Option<String>)>,
    at_px: Option<(i32, i32, i32, i32)>,
    font: HFONT,
    file_text: String,
    hint: (String, u32),
}

fn box_wish(w: &Win) -> BoxWish {
    let s = settings::get();
    let open = w.menu.is_some() || w.pick.is_some() || w.chooser.is_some();
    let can_type = settings::store::parse_error().is_none() && !open;
    let (field, file_text, hint) = match w.focus {
        Some(Ctl::Words) if can_type && s.attention_enabled => (Some((Ctl::Words, None)), s.attention_text.clone(), (String::new(), 0)),
        Some(Ctl::Name(row)) if can_type => {
            let l = name_look(w, &s, row);
            (Some((Ctl::Name(row), l.writes_for_screen_or_all)), l.shown_without_focus, (l.hint_when_empty, painted_theme(w).b.hint))
        }
        _ => (None, String::new(), (String::new(), 0)),
    };
    let at = field.as_ref().and_then(|(c, _)| w.hits.iter().find(|h| h.ctl == *c && h.group == IN_COLUMN)).map(|h| h.at);
    let at = at.filter(|b| b.1 >= w.banners_h && b.1 + b.3 <= w.client_h);
    let s = w.scale;
    let px = |(x, y, bw, bh): Bx| ((x * s).round() as i32, (y * s).round() as i32, (bw * s).round() as i32, (bh * s).round() as i32);
    BoxWish { page: w.hwnd, field, at_px: at.map(|b| px((b.0 + 12.0, b.1 + 6.0, b.2 - 24.0, 20.0))), font: w.fonts.get(F::Body), file_text, hint }
}

pub(super) fn place_box() {
    let Some(e) = BOX_EDIT.get() else { return };
    let Some(wish) = get(box_wish) else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let typing = unsafe { GetFocus() } == e;
    let Some(at) = wish.at_px else { return hide_box(e, wish.page, typing) };
    if typing && BOX_FIELD_AS_TAKEN.with_borrow(|f| *f != wish.field) {
        return save_the_field_left_then_place_again(e, wish.page);
    }
    if !typing {
        take_the_field(e, &wish);
    }
    if BOX_EMPTY_HINT.replace(wish.hint.clone()) != wish.hint {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { InvalidateRect(Some(e), None, true) };
    }
    follow_the_font_and_its_margins(e, wish.font);
    let (x, y, bw, bh) = at;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetWindowPos(e, None, x, y, bw, bh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    if !typing && unsafe { GetFocus() } == wish.page {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { SetFocus(Some(e)) };
        caret_to_end(e);
    }
}

fn hide_box(e: HWND, page: HWND, typing: bool) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { ShowWindow(e, SW_HIDE) };
    if typing {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { SetFocus(Some(page)) };
    }
}

fn save_the_field_left_then_place_again(e: HWND, page: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetFocus(Some(page)) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    if unsafe { GetFocus() } != e {
        place_box();
    }
}

fn take_the_field(e: HWND, wish: &BoxWish) {
    if BOX_FIELD_AS_TAKEN.with_borrow(|f| *f != wish.field) {
        let (utf16_limit, name) = match wish.field {
            Some((Ctl::Name(row), _)) => (settings::NAME_MAX, name_title(row)),
            _ => (settings::ATTENTION_MAX, "Popup words".to_string()),
        };
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { SendMessageW(e, EM_SETLIMITTEXT, Some(WPARAM(utf16_limit)), Some(LPARAM(0))) };
        uia::name_control(e, &name);
        BOX_FIELD_AS_TAKEN.set(wish.field.clone());
    }
    if edit_text(e) != wish.file_text {
        set_text_caret_at_end(e, &wish.file_text);
    }
}

fn follow_the_font_and_its_margins(e: HWND, font: HFONT) {
    if BOX_FONT.replace(font.0 as isize) != font.0 as isize {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe {
            SendMessageW(e, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
            SendMessageW(e, EM_SETMARGINS, Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)), Some(LPARAM(0)));
        }
    }
}

fn save_words(text: &str) {
    let saved = settings::get().attention_text.clone();
    if text.trim().is_empty() || text == settings::ATTENTION_TEXT {
        if saved != settings::ATTENTION_TEXT {
            commit(Edit::Remove(path_of(WORDS)), "Popup words");
        }
    } else if text != saved {
        commit(Edit::Value(WORDS, text.into()), "Popup words");
    }
}

fn save_name(screen: Option<String>, row: NameRow, text: &str, enter: bool) {
    let _ = set(|w| w.unsaved_names.retain(|u| !(u.0 == screen && u.1 == row)));
    match name_edit(&settings::get(), screen.as_deref(), row, text, enter) {
        None => layout(),
        Some(edit) => {
            if !wrote(edit, &name_title(row)) {
                let _ = set(|w| w.unsaved_names.push((screen, row, text.to_string())));
                layout();
            }
        }
    }
}

fn save_box(text: &str, enter: bool) {
    match BOX_FIELD_AS_TAKEN.with_borrow(|f| f.clone()) {
        Some((Ctl::Name(row), screen)) => save_name(screen, row, text, enter),
        Some((Ctl::Words, _)) => save_words(text),
        _ => {}
    }
}

fn file_text_and_unsaved() -> (String, bool) {
    match BOX_FIELD_AS_TAKEN.with_borrow(|f| f.clone()) {
        Some((Ctl::Name(row), screen)) => {
            let unsaved = get(|w| w.unsaved_names.iter().any(|u| u.0 == screen && u.1 == row)) == Some(true);
            (state_and_saved_text(&settings::get(), screen.as_deref(), row).1, unsaved)
        }
        _ => (settings::get().attention_text.clone(), false),
    }
}

fn pass_to_page(page: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    let _ = unsafe { PostMessageW(Some(page), m, wp, lp) };
    LRESULT(0)
}

fn save_and_stay(e: HWND) -> LRESULT {
    save_box(&edit_text(e), true);
    let (now, unsaved) = file_text_and_unsaved();
    if !unsaved && edit_text(e) != now {
        set_text_caret_at_end(e, &now);
    }
    LRESULT(0)
}

fn put_back_or_pass_esc(e: HWND, page: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (saved, unsaved) = file_text_and_unsaved();
    if edit_text(e) == saved && !unsaved {
        return pass_to_page(page, m, wp, lp);
    }
    if let Some((Ctl::Name(row), screen)) = BOX_FIELD_AS_TAKEN.with_borrow(|f| f.clone()) {
        let _ = set(|w| w.unsaved_names.retain(|u| !(u.0 == screen && u.1 == row)));
    }
    set_text_caret_at_end(e, &saved);
    layout();
    LRESULT(0)
}

fn on_key(e: HWND, page: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match VIRTUAL_KEY(wp.0 as u16) {
        VK_TAB | VK_UP | VK_DOWN => Some(pass_to_page(page, m, wp, lp)),
        VK_RETURN => Some(save_and_stay(e)),
        VK_ESCAPE => Some(put_back_or_pass_esc(e, page, m, wp, lp)),
        _ => None,
    }
}

fn would_only_beep(ch: usize) -> bool {
    matches!(ch, 0x09 | 0x0D | 0x1B)
}

fn call_own(own: WNDPROC, e: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { CallWindowProcW(own, e, m, wp, lp) }
}

fn on_kill_focus(own: WNDPROC, e: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = call_own(own, e, m, wp, lp);
    let text = edit_text(e);
    let _ = set(|w| {
        w.typed_words = None;
        w.typed_name = None;
    });
    save_box(&text, false);
    layout();
    r
}

fn paint_own_cue_banner(own: WNDPROC, e: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = call_own(own, e, m, wp, lp);
    let (hint, ink) = BOX_EMPTY_HINT.with_borrow(|h| h.clone());
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if !hint.is_empty() && unsafe { GetWindowTextLengthW(e) } == 0 {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            let dc = GetDC(Some(e));
            let font = HGDIOBJ(SendMessageW(e, WM_GETFONT, None, None).0 as *mut _);
            let was = SelectObject(dc, font);
            SetTextColor(dc, ui::color::cref(ink));
            SetBkMode(dc, TRANSPARENT);
            let _ = HideCaret(Some(e));
            let text: Vec<u16> = hint.encode_utf16().collect();
            let _ = TextOutW(dc, 0, 0, &text);
            let _ = ShowCaret(Some(e));
            SelectObject(dc, was);
            ReleaseDC(Some(e), dc);
        }
    }
    r
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn box_proc(e: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let own: WNDPROC = unsafe { std::mem::transmute(BOX_OWN_PROC.get()) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let page = unsafe { GetParent(e) }.unwrap_or_default();
    match m {
        WM_KEYDOWN => {
            if let Some(r) = on_key(e, page, m, wp, lp) {
                return r;
            }
        }
        WM_CHAR if would_only_beep(wp.0) => return LRESULT(0),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        WM_MOUSEWHEEL => return unsafe { SendMessageW(page, m, Some(wp), Some(lp)) },
        WM_KILLFOCUS => return on_kill_focus(own, e, m, wp, lp),
        WM_PAINT => return paint_own_cue_banner(own, e, m, wp, lp),
        _ => {}
    }
    call_own(own, e, m, wp, lp)
}
