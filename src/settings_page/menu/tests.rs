use super::*;
use crate::settings_page::input::keys::hit_at;
use crate::settings_page::rows::Section;
use crate::settings_page::tests::{ONE_SETTINGS_TEST_AT_A_TIME, fake_win, measure, take};

#[test]
fn no_twice_rule_and_a_twice_rule_doing_nothing_read_apart_and_only_the_waiting_one_says_waits() {
    let (none, nothing) = (twice_label(None), twice_label(Some(Action::Nothing)));
    assert_ne!(none, nothing);
    assert!(nothing.contains("waits") && !none.contains("waits"));
}

#[test]
fn every_action_a_gesture_can_do_is_in_the_menu_once_so_none_is_out_of_reach() {
    let s = Settings::default();
    let m = Menu { row: 0, times: 1, digit_family: None, picker_at: (0.0, 0.0, 0.0, 0.0), focus: 0 };
    let lines = menu_lines(&m, &s);
    for a in settings::actions() {
        let n = lines.iter().filter(|l| l.does == Does::Set(Some(a))).count();
        let in_family = FAMILIES.iter().any(|(_, f)| (0..9).any(|i| f(i) == a));
        assert_eq!(n, if in_family { 0 } else { 1 }, "{a:?}");
    }
}

#[test]
fn a_click_on_a_menu_line_lands_on_that_line_never_on_the_menus_own_hit_between_lines() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("workspaces = 4
");
    let mut win = fake_win(ui::LIGHT, 1.0);
    let out = measure(&win);
    take(&mut win, out);
    let mid = |a: Bx| (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
    let open = |win: &mut Win, ctl: Ctl, sec: Section| {
        let top = win.section_tops.iter().find(|t| t.0 == Some(sec)).unwrap().1;
        win.scroll = top;
        let out = measure(win);
        take(win, out);
        win.hits.iter().find(|h| h.ctl == ctl).map(|h| h.at).unwrap()
    };

    let at = open(&mut win, Ctl::NameScreens, Section::Workspaces);
    win.chooser = Some((Ctl::NameScreens, at, 0));
    let out = measure(&win);
    take(&mut win, out);
    let lines: Vec<(Ctl, Bx)> = win.hits.iter().filter(|h| matches!(h.ctl, Ctl::ScreenItem(i) if i != BETWEEN_MENU_LINES)).map(|h| (h.ctl, h.at)).collect();
    assert!(lines.len() >= 3, "All screens and the two fake screens");
    for (c, a) in lines {
        assert_eq!(hit_at(&win, mid(a)), Some(c));
    }
    win.chooser = None;

    let at = open(&mut win, Ctl::Picker(2), Section::Touchpad);
    win.menu = Some(Menu { row: 2, times: 1, digit_family: None, picker_at: at, focus: 0 });
    let out = measure(&win);
    take(&mut win, out);
    let lines: Vec<(Ctl, Bx)> = win.hits.iter().filter(|h| matches!(h.ctl, Ctl::Item(i) if i != BETWEEN_MENU_LINES)).map(|h| (h.ctl, h.at)).collect();
    assert!(!lines.is_empty());
    for (c, a) in lines {
        assert_eq!(hit_at(&win, mid(a)), Some(c));
    }
}
