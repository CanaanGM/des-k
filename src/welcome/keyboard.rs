use super::*;

fn move_choice(focus: Ctl, right: bool) {
    let settings = settings::get();
    match focus {
        Ctl::Pick(key) => {
            let Some(row) = sp::rows::find_row(key) else { return };
            let count = choice_words(row).len();
            let at = sp::rows::value(&settings, key) as usize;
            let at = match row.kind {
                Kind::Pair(..) => 1 - sp::rows::value(&settings, key) as usize,
                _ => at,
            };
            let to = if right { (at + 1).min(count - 1) } else { at.saturating_sub(1) };
            if to != at {
                act(Ctl::Choice(key, to));
            }
        }
        Ctl::Side(row) => act(Ctl::SideAt(row, !right)),
        _ => return,
    }
    reveal_focus();
}

fn menu_key(vk: VIRTUAL_KEY) {
    let Some(menu) = get(|win| win.menu).flatten() else { return };
    let count = sp::menu::menu_lines(&menu, &settings::get()).len();
    match vk {
        VK_ESCAPE if menu.digit_family.is_some() || menu.times == 2 => open_menu(menu.row, 1, None),
        VK_ESCAPE => close_menu(),
        VK_UP | VK_DOWN | VK_HOME | VK_END | VK_LEFT | VK_RIGHT => {
            let focus = match vk {
                VK_UP | VK_LEFT => menu.focus.saturating_sub(1),
                VK_DOWN | VK_RIGHT => (menu.focus + 1).min(count - 1),
                VK_HOME => 0,
                _ => count - 1,
            };
            let _ = set(|win| win.menu = Some(Menu { focus, ..menu }));
            layout();
        }
        VK_RETURN | VK_SPACE => choose(menu.focus),
        _ => {}
    }
}

fn tab_order(win: &Win) -> Vec<Ctl> {
    let mut hits: Vec<&Hit> = win.hits.iter().filter(|hit| hit.group != OPEN_MENU).collect();
    hits.sort_by_key(|hit| hit.group);
    let mut order: Vec<Ctl> = vec![];
    for hit in hits {
        let stop = hit.ctl.keyboard_stop();
        if !order.contains(&stop) {
            order.push(stop);
        }
    }
    order
}

fn next_tab_stop(win: &Win, shift: bool) -> Option<Ctl> {
    let order = tab_order(win);
    let at = win.focus.and_then(|focus| order.iter().position(|stop| *stop == focus));
    let count = order.len();
    if count == 0 {
        return None;
    }
    Some(match (at, shift) {
        (Some(at), false) => order[(at + 1) % count],
        (Some(at), true) => order[(at + count - 1) % count],
        (None, _) => order[0],
    })
}

pub(super) fn on_key(window: HWND, vk: VIRTUAL_KEY) {
    let _ = set(|win| win.last_input_was_a_key = true);
    if menu_is_open() {
        return menu_key(vk);
    }
    let focus = get(|win| win.focus).flatten();
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match vk {
        VK_ESCAPE => {
            let recording_or_asking = get(|win| win.rec.is_some() || win.prompt.is_some()) == Some(true);
            if recording_or_asking {
                act(Ctl::Cancel);
                reveal_focus();
            } else {
                close_window(window);
            }
        }
        VK_TAB => {
            if let Some(next) = get(|win| next_tab_stop(win, shift)).flatten() {
                let _ = set(|win| win.focus = Some(next));
                reveal_focus();
            }
        }
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
            if let Some(focus) = focus {
                move_choice(focus, matches!(vk, VK_RIGHT | VK_DOWN));
            }
        }
        VK_RETURN => match focus {
            Some(focus) if focus.enter_presses_it() => {
                act(focus);
                reveal_focus();
            }
            _ => act(Ctl::Next),
        },
        VK_SPACE => {
            if let Some(focus) = focus.filter(|focus| !matches!(focus, Ctl::Pick(_) | Ctl::Side(_))) {
                act(focus);
                reveal_focus();
            }
        }
        VK_PRIOR | VK_NEXT => {
            let page = get(|win| win.step_view.1 - win.step_view.0 - 40.0).unwrap_or(0.0);
            scroll_by(if vk == VK_PRIOR { -page } else { page });
        }
        _ => repaint(),
    }
}
