use super::*;
use crate::controls::Id;
use crate::settings_page::cards::apps::{AppChange, app_edit};
use crate::settings_page::cards::colors::{ACCENT, WS_KEYS, path_of, reset_color, set_accent, ws_index};
use crate::settings_page::cards::indicator::show_the_real_indicator_here;
use crate::settings_page::cards::names::same_name;
use crate::settings_page::cards::place::{SPOTS_OR_CUSTOM_PAGE_ONLY, SPOT, is_place, reset_place, same_as_all, set_spots_or_custom, set_place, show_there, step_place};
use crate::settings_page::cards::screens::{row_edit, row_id, shared_edit, tile_rows};
use crate::settings_page::cards::wallpaper::{TIME_PER_PICTURE_KEYS, tick_wall, wall_interval_edit, wall_path, wall_screen, wall_use_edit};
use crate::settings_page::choosers::{choose_screen, open_chooser};
use crate::settings_page::menu::{choose, open_menu};
use crate::settings_page::picker::{Anchor, How, pick_close, pick_open, pick_preset};
use crate::settings_page::recording::{Rec, give_key, remove_key, reset_keys, start_rec, stop_rec};
use crate::settings_page::rows::{Kind, Row, Section, find_row, is_digits, key_and_title_of, ladder_step, name_of, shortcut, stepped, unused, value};

fn follow_caption_link(l: Link) {
    match l {
        Link::Skip => {
            jump(Some(Section::Motion));
            let _ = set(|w| w.focus = Some(Ctl::Toggle("fastest")));
            scroll_focus_into_view();
        }
        Link::Indicator => jump(Some(Section::Indicator)),
        Link::Overview => jump(Some(Section::Overview)),
        Link::Workspaces => jump(Some(Section::Workspaces)),
    }
}

pub(super) fn act(ctl: Ctl) {
    if ctl.writes_settings() && page_is_read_only() {
        return;
    }
    let s = settings::get();
    match ctl {
        Ctl::Side(sec) => jump(sec),
        Ctl::Welcome => crate::welcome::show(),
        Ctl::WhatsNew => crate::whats_new::show_current(),
        Ctl::Open => crate::tray::open(&settings::store::path()),
        Ctl::Toggle(key) if unused(&s, key).is_empty() => save(key, 1 - value(&s, key)),
        Ctl::Toggle(_greyed_kept_but_not_in_use) => {}
        Ctl::Choice(ACCENT, i) => set_accent(i == 1),
        Ctl::Choice(SPOTS_OR_CUSTOM_PAGE_ONLY, i) => set_spots_or_custom(i == 1),
        Ctl::Minus(key) if is_place(key) => step_place(key, false),
        Ctl::Plus(key) if is_place(key) => step_place(key, true),
        Ctl::Reset(key) if key == ACCENT || ws_index(key).is_some() => reset_color(key),
        Ctl::Reset(key) if is_place(key) => reset_place(key),
        Ctl::Reset(WORDS) => commit(Edit::Remove(path_of(WORDS)), "Popup words"),
        Ctl::Hex(_) | Ctl::Words | Ctl::Name(_) | Ctl::Picture | Ctl::Corner | Ctl::ScreenItem(BETWEEN_MENU_LINES) => {}
        Ctl::NameSame(k) => same_name(k),
        Ctl::Spot(i) => set_place(SPOT, i as f64),
        Ctl::Screens | Ctl::NameScreens | Ctl::WallScreens | Ctl::WallPick(_) | Ctl::AppAdd | Ctl::AppWs(_) | Ctl::AppScreen(_) => open_chooser(ctl),
        Ctl::WallSame(k) => {
            if let Some(screen) = get(|w| wall_screen(w, &settings::get())).flatten() {
                commit(Edit::Remove(wall_path(Some(&screen), k)), &format!("Workspace {} wallpaper", k + 1));
            }
        }
        Ctl::AppX(r) => {
            if let Some((key, _)) = crate::settings_page::cards::apps::app_rows(&s).get(r) {
                commit(app_edit(&settings::edit::app_key_in_file(key), AppChange::Remove), "Apps");
            }
        }
        Ctl::ScreenItem(i) => choose_screen(i),
        Ctl::WallTick(i) => tick_wall(i),
        Ctl::WallUse(k) => {
            let ids: Vec<String> = get(|w| w.pics.view.present.iter().map(|p| p.id.clone()).collect()).unwrap_or_default();
            if let Some(edit) = wall_use_edit(&settings::get(), &ids, k) {
                commit(edit, &format!("Workspace {} wallpaper", k + 1));
            }
        }
        Ctl::SameAll => same_as_all(),
        Ctl::ShowThere => show_there(),
        Ctl::Minus(key) => step_key(key, false),
        Ctl::Plus(key) => step_key(key, true),
        Ctl::Stepper(_) | Ctl::Pick(_) | Ctl::Tiles(_) => {}
        Ctl::Choice(key, i) => match find_row(key).map(|r| r.kind) {
            Some(Kind::Pair(..)) => save(key, (i == 0) as i64),
            _ if !unused(&s, key).is_empty() => {}
            _ => save(key, i as i64),
        },
        Ctl::Reset("workspaces") => commit(shared_edit(&s, DEFAULTS.shared_count), "Workspaces per screen"),
        Ctl::Reset(key) if shortcut(key).is_some() => reset_keys(key),
        Ctl::Reset(key) => save(key, value(&DEFAULTS, key)),
        Ctl::Link(l) => follow_caption_link(l),
        Ctl::WsTile(row, i) | Ctl::ShowTile(row, i) => {
            if let Some(dev) = get(|w| w.pics.screens.get(row).map(|s| s.device.clone())).flatten() {
                let anchor = if matches!(ctl, Ctl::WsTile(..)) { Anchor::Tile(dev, i) } else { Anchor::Show(dev, i) };
                pick_open(WS_KEYS[i], anchor, None);
            }
        }
        Ctl::Swatch(key) => pick_open(key, Anchor::Swatch(key), Some(ctl)),
        Ctl::Preset(i) => pick_preset(i),
        Ctl::PickDone => pick_close(How::Keep { from_the_card: true }),
        Ctl::PickCancel => pick_close(How::Undo),
        Ctl::Ring | Ctl::Square | Ctl::PickCard => {}
        Ctl::TileAdd(r) => step_a_screens_own_count(r, true),
        Ctl::TileRemove(r) => step_a_screens_own_count(r, false),
        Ctl::Forget(i) => {
            if let Some(id) = get(|w| w.pics.view.waiting.get(i).map(|x| x.id.clone())).flatten() {
                crate::ws::screens::forget(&id);
                update_pictures(true);
            }
        }
        Ctl::KeyRow(key) | Ctl::AddKey(key) => start_rec(if is_digits(key) { Rec::Digits(key) } else { Rec::List { key, replacing: None } }),
        Ctl::Key(key, i) => start_rec(if is_digits(key) { Rec::Digits(key) } else { Rec::List { key, replacing: Some(i) } }),
        Ctl::KeyX(key, i) => remove_key(key, i),
        Ctl::WinSide(key, desk) => give_key(key, desk),
        Ctl::StopRec(_) => stop_rec(),
        Ctl::Move(_) => {
            if let Some(p) = set(|w| w.prompt.take()).flatten() {
                commit(p.edit, key_and_title_of(name_of(p.under_row)).1);
            }
        }
        Ctl::Cancel(_) => {
            let _ = set(|w| w.prompt = None);
            refresh();
        }
        Ctl::Picker(row) => open_menu(row, 1, None),
        Ctl::Item(BETWEEN_MENU_LINES) => {}
        Ctl::Item(i) => choose(i),
        Ctl::Show => {
            if s.indicator_enabled {
                show_the_real_indicator_here();
            }
        }
        Ctl::Pad(Pad::Windows) => setup::use_gestures(),
        Ctl::Pad(Pad::ReadOn) => save("touchpad.enabled", 1),
        Ctl::Pad(Pad::GiveBack) => {
            crate::welcome::give_back_gestures();
            update_pictures(true);
        }
        Ctl::Chart => {}
        Ctl::Dismiss => {
            let _ = set(|w| w.failed_save = None);
            refresh();
        }
        Ctl::DismissEdit => {
            let _ = set(|w| w.hand_edit_banner = None);
            refresh();
        }
    }
}

pub(super) fn step_a_screens_own_count(r: usize, up: bool) {
    let Some((id, rows)) = get(|w| Some((row_id(w, r)?, tile_rows(w)))).flatten() else { return };
    let s = settings::get();
    let n = s.count_for(&id);
    let new = if up { n + 1 } else { n - 1 };
    if (2..=9).contains(&new) {
        commit(row_edit(&s, rows, &id, new), "Workspaces per screen");
    }
}

pub(super) fn step_key(key: &'static str, up: bool) {
    if key == "workspaces" {
        let s = settings::get();
        let new = if up { s.shared_count + 1 } else { s.shared_count - 1 };
        if (2..=9).contains(&new) {
            commit(shared_edit(&s, new), "Workspaces per screen");
        }
        return;
    }
    if let Some(k) = TIME_PER_PICTURE_KEYS.iter().position(|x| *x == key) {
        if let Some(edit) = wall_interval_edit(&settings::get(), k, up) {
            commit(edit, &format!("Workspace {} time per picture", k + 1));
        }
        return;
    }
    if let Some(Row { kind: Kind::Ladder(ladder), .. }) = find_row(key) {
        let v = value(&settings::get(), key);
        let n = ladder_step(ladder, v, up);
        if n != v {
            save(key, n);
        }
        return;
    }
    if let Some(Row { kind: Kind::Step { lo, hi, by, .. }, .. }) = find_row(key) {
        let greyed_kept_but_not_in_use = !unused(&settings::get(), key).is_empty();
        if greyed_kept_but_not_in_use {
            return;
        }
        let v = value(&settings::get(), key);
        let n = stepped(v, *lo, *hi, *by, up);
        if n != v {
            save(key, n);
        }
    }
}
