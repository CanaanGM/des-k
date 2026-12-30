use super::*;
use crate::settings_page::cards::colors::{ACCENT, enter_hex, hex_box_took_key, leave_hex, set_accent};
use crate::settings_page::cards::place::{SPOTS_OR_CUSTOM_PAGE_ONLY, is_place, set_spots_or_custom, step_place, walk_picture};
use crate::settings_page::choosers::chooser_key;
use crate::settings_page::edit_box::place_box;
use crate::settings_page::menu::{Menu, choose, close_menu, menu_lines, menu_open, open_menu};
use crate::settings_page::recording::{Prompt, give_key, remove_key};
use crate::settings_page::rows::{Kind, file_indexes_in_drawn_order, find_row, shortcut, unused, value};
use super::act::{act, step_a_screens_own_count, step_key};

fn what_esc_backs_out_of_or_none_to_close(prompt: Option<&Prompt>, failed_save: bool, hand_edit_banner: bool) -> Option<Ctl> {
    match prompt {
        Some(p) => Some(Ctl::Cancel(p.under_row)),
        None if failed_save => Some(Ctl::Dismiss),
        None if hand_edit_banner => Some(Ctl::DismissEdit),
        None => None,
    }
}

pub(in crate::settings_page) fn keyboard_stops_and_tops(w: &Win, in_side_list: bool) -> Vec<(Ctl, f32)> {
    let mut out: Vec<(Ctl, f32)> = vec![];
    let takes_clicks_only = |c: &Ctl| matches!(c, Ctl::ShowTile(..) | Ctl::Corner);
    let mut hits: Vec<&Hit> = w.hits.iter().filter(|h| h.ctl.in_side_list() == in_side_list && h.group != IN_OPEN_MENU && !takes_clicks_only(&h.ctl)).collect();
    let banners_first_then_page_order = |h: &&Hit| if h.group == IN_BANNERS { 0 } else { 1 };
    hits.sort_by_key(banners_first_then_page_order);
    for h in hits {
        let c = h.ctl.keyboard_stop();
        if !out.iter().any(|(x, _)| *x == c) {
            out.push((c, h.at.1));
        }
    }
    out
}

fn focus_on(c: Ctl) {
    if let Some(Some(Ctl::Hex(k))) = get(|w| w.focus)
        && Ctl::Hex(k) != c
    {
        leave_hex(k);
    }
    let _ = set(|w| w.focus = Some(c));
    if let Ctl::Hex(k) = c {
        enter_hex(k, None);
    }
    match c {
        Ctl::Side(sec) => {
            jump(sec);
            scroll_focus_into_view();
        }
        _ => scroll_focus_into_view(),
    }
    place_box();
}

fn next_stop(w: &Win, vk: VIRTUAL_KEY) -> Option<Ctl> {
    let side = w.focus.is_some_and(Ctl::in_side_list);
    let first_seen = || {
        let list = keyboard_stops_and_tops(w, false);
        list.iter().find(|(_, y)| *y >= w.banners_h).or(list.first()).map(|(c, _)| *c)
    };
    match vk {
        VK_TAB if side => first_seen(),
        VK_TAB => side_item_in_view(w.scroll, w.column_h, w.client_h - w.banners_h, &w.section_tops).map(Ctl::Side),
        _ if w.focus.is_none() => first_seen(),
        _ => {
            let list = keyboard_stops_and_tops(w, side);
            let i = list.iter().position(|(c, _)| Some(*c) == w.focus)?;
            let j = match vk {
                VK_UP => i.checked_sub(1)?,
                VK_DOWN => i + 1,
                VK_HOME => 0,
                _end => list.len().checked_sub(1)?,
            };
            list.get(j).map(|(c, _)| *c)
        }
    }
}

fn change_with_left_or_right(focus: Ctl, right: bool) {
    if page_is_read_only() {
        return;
    }
    let s = settings::get();
    match focus {
        Ctl::Toggle(k) => {
            if value(&s, k) != right as i64 && unused(&s, k).is_empty() {
                save(k, right as i64);
            }
        }
        Ctl::Stepper(k) if is_place(k) => step_place(k, right),
        Ctl::Pick(ACCENT) => set_accent(right),
        Ctl::Pick(SPOTS_OR_CUSTOM_PAGE_ONLY) => set_spots_or_custom(right),
        Ctl::Picture => walk_picture(right),
        Ctl::Stepper(k) => step_key(k, right),
        Ctl::Tiles(r) => step_a_screens_own_count(r, right),
        Ctl::Pick(k) => match find_row(k).map(|r| r.kind) {
            Some(Kind::Pair(..)) if value(&s, k) != !right as i64 => save(k, !right as i64),
            Some(Kind::Choice(words)) if unused(&s, k).is_empty() => {
                let i = value(&s, k) as usize;
                let n = if right { (i + 1).min(words.len() - 1) } else { i.saturating_sub(1) };
                if n != i {
                    save(k, n as i64);
                }
            }
            _ => {}
        },
        Ctl::KeyRow(k) => give_key(k, !right),
        _ => return,
    }
    scroll_focus_into_view();
}

fn menu_key(vk: VIRTUAL_KEY) {
    let Some(m) = get(|w| w.menu).flatten() else { return };
    let n = menu_lines(&m, &settings::get()).len();
    match vk {
        VK_ESCAPE if m.digit_family.is_some() || m.times == 2 => open_menu(m.row, 1, None),
        VK_ESCAPE => close_menu(),
        VK_UP | VK_DOWN | VK_HOME | VK_END => {
            let f = match vk {
                VK_UP => m.focus.saturating_sub(1),
                VK_DOWN => (m.focus + 1).min(n - 1),
                VK_HOME => 0,
                _ => n - 1,
            };
            let _ = set(|w| w.menu = Some(Menu { focus: f, ..m }));
            layout();
        }
        VK_RETURN | VK_SPACE => choose(m.focus),
        _ => {}
    }
}

fn close_the_page(h: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(h); }
}

fn remove_the_last_workspace_or_key(focus: Option<Ctl>) {
    match focus {
        Some(Ctl::Tiles(r)) => change_with_left_or_right(Ctl::Tiles(r), false),
        Some(Ctl::KeyRow(k)) if settings::store::parse_error().is_none() => {
            let s = settings::get();
            if let Some(sh) = shortcut(k)
                && let Some(&i) = file_indexes_in_drawn_order(&s, sh).last()
            {
                remove_key(k, i);
            }
        }
        _ => {}
    }
}

pub(super) fn on_key(h: HWND, vk: VIRTUAL_KEY) {
    let _ = set(|w| w.last_input_was_a_key = true);
    if get(|w| w.chooser.is_some()) == Some(true) {
        return chooser_key(vk);
    }
    if get(|w| w.menu.is_some()) == Some(true) {
        return menu_key(vk);
    }
    let focus = get(|w| w.focus).flatten();
    if let Some(Ctl::Hex(k)) = focus
        && hex_box_took_key(k, vk)
    {
        return;
    }
    match vk {
        VK_ESCAPE => match get(|w| what_esc_backs_out_of_or_none_to_close(w.prompt.as_ref(), w.failed_save.is_some(), w.hand_edit_banner.is_some())).flatten() {
            Some(c) => {
                act(c);
                scroll_focus_into_view();
            }
            None => close_the_page(h),
        },
        VK_TAB | VK_UP | VK_DOWN | VK_HOME | VK_END => match get(|w| next_stop(w, vk)).flatten() {
            Some(c) => focus_on(c),
            None => repaint(),
        },
        VK_LEFT | VK_RIGHT => {
            if let Some(f) = focus {
                change_with_left_or_right(f, vk == VK_RIGHT);
            }
        }
        VK_SPACE | VK_RETURN => match focus {
            Some(Ctl::Stepper(_) | Ctl::Pick(_) | Ctl::Tiles(_) | Ctl::Picture) | None => {}
            Some(opens_the_picker_and_nothing_scrolls @ Ctl::Swatch(_)) => act(opens_the_picker_and_nothing_scrolls),
            Some(f) => {
                act(f);
                scroll_focus_into_view();
            }
        },
        VK_DELETE => remove_the_last_workspace_or_key(focus),
        VK_PRIOR | VK_NEXT => {
            let page = get(|w| w.client_h - w.banners_h - 40.0).unwrap_or(0.0);
            scroll_by(if vk == VK_PRIOR { -page } else { page });
        }
        _ => {}
    }
}

pub(in crate::settings_page) fn point(lp: LPARAM, scale: f32) -> (f32, f32) {
    ((lp.0 & 0xFFFF) as i16 as f32 / scale, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / scale)
}

pub(in crate::settings_page) fn hit_at(w: &Win, (x, y): (f32, f32)) -> Option<Ctl> {
    let inside = |(hx, hy, hw, hh): Bx| x >= hx && x < hx + hw && y >= hy && y < hy + hh;
    let only_menu_lines = menu_open(w);
    let inside_the_column_view = || x > SIDE_LIST_W && y > w.banners_h;
    let counts = |h: &Hit| if only_menu_lines { h.group == IN_OPEN_MENU } else { h.group != IN_COLUMN || inside_the_column_view() };
    w.hits.iter().find(|h| counts(h) && inside(h.at)).map(|h| h.ctl)
}

#[cfg(test)]
mod tests;
