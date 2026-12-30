use super::*;
use crate::settings_page::cards::place::GAP;
use crate::settings_page::input::keys::keyboard_stops_and_tops;
use crate::settings_page::tests::{ONE_SETTINGS_TEST_AT_A_TIME, fake_win, measure, take};

const DELL_AT_140: &str = "[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"bottom-right\"\nsize = 140\n";

fn laid_out(text: &str, screen: Option<&str>) -> Win {
    settings::store::use_for_test(text);
    let mut win = fake_win(ui::LIGHT, 1.0);
    win.client_h = 8000.0;
    win.place_screen = screen.map(String::from);
    let out = measure(&win);
    win.screen_picture = out.screen_picture;
    take(&mut win, out);
    win
}

fn corner_box(w: &Win) -> Option<Bx> {
    w.hits.iter().find(|h| h.ctl == Ctl::Corner).map(|h| h.at)
}

fn center((x, y, w, h): Bx) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

fn at_px((x, y): (f32, f32)) -> LPARAM {
    LPARAM((((y as i32) << 16) | (x as i32 & 0xFFFF)) as isize)
}

#[test]
fn letting_go_keeps_a_dragged_place_and_size_though_windows_reports_the_lost_mouse_inside_release_capture() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let program: HINSTANCE = unsafe { GetModuleHandleW(None) }.unwrap().into();
    register_class(program);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WS_POPUP, 0, 0, 100, 100, None, None, Some(program), None) }.unwrap();
    let mut win = laid_out("[indicator]\nspot = \"custom\"\n", None);
    let drag = CornerDrag { size: 150, ..CornerDrag::start(win.screen_picture.unwrap(), (0.0, 0.0)) };
    (win.custom_drag_percent, win.corner_drag) = (Some((70.0, 20.0)), Some(drag));
    PAGE.set(Some(win));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetCapture(h) };
    let kept = take_what_was_dragged_before_releasing_the_mouse_clears_it();
    let left = get(|w| (w.custom_drag_percent, w.corner_drag));
    PAGE.set(None);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(h); }
    assert_eq!(kept, (Some((70.0, 20.0)), Some(drag)));
    assert_eq!(left, Some((None, None)));
}

#[test]
fn dragging_the_corner_resizes_from_the_screens_own_size_and_leaves_the_place_alone() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    let mut win = laid_out(DELL_AT_140, Some("DEL-A0F5-1234"));
    let grip = center(corner_box(&win).unwrap());
    press_the_thumb_or_a_control(&mut win, grip);
    assert_eq!((win.press, win.focus), (Some(Ctl::Corner), Some(Ctl::Stepper(SIZE))));
    assert_eq!(win.corner_drag.map(|d| d.size), Some(140), "a press alone changes nothing");
    assert_eq!(win.custom_drag_percent, None);
    assert!(resize_by_the_corner(&mut win, at_px((grip.0 - 40.0, grip.1 - 13.0))));
    let bigger = win.corner_drag.unwrap().size;
    assert!(bigger > 140, "bottom right grows up and left: {bigger}");
    assert!(resize_by_the_corner(&mut win, at_px((grip.0 + 60.0, grip.1 + 20.0))));
    assert_eq!(win.corner_drag.unwrap().size, settings::SIZE_LEAST);
    assert!(!move_the_custom_spot(&mut win, at_px(grip)));
}

#[test]
fn the_corner_wins_over_the_picture_below_it_is_no_keyboard_stop_and_goes_when_nothing_can_change() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    for text in ["", "[indicator]\nspot = \"custom\"\n", "[indicator]\nstyle = \"dots\"\nsize = 50\n"] {
        let win = laid_out(text, None);
        assert_eq!(hit_at(&win, center(corner_box(&win).unwrap())), Some(Ctl::Corner), "{text}");
        let stops: Vec<Ctl> = keyboard_stops_and_tops(&win, false).into_iter().map(|(c, _)| c).collect();
        assert!(!stops.contains(&Ctl::Corner));
        let at = |ctl: Ctl| stops.iter().position(|c| *c == ctl).unwrap();
        assert!(at(Ctl::Picture) < at(Ctl::Stepper(SIZE)) && at(Ctl::Stepper(SIZE)) < at(Ctl::Stepper(GAP)), "{stops:?}");
    }
    assert_eq!(corner_box(&laid_out("[indicator]\nenabled = false\n", None)), None);
}

#[test]
fn narrator_hears_the_size_in_percent_with_its_name_and_range() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test(DELL_AT_140);
    let mut win = fake_win(ui::LIGHT, 1.0);
    win.place_screen = Some("DEL-A0F5-1234".into());
    let out = measure(&win);
    let (_, size) = out.narrator_reads.iter().find(|(c, _)| *c == Ctl::Stepper(SIZE)).unwrap();
    assert_eq!((size.name.as_str(), size.value.as_deref()), ("Size", Some("140 %")));
    assert!(size.help.contains("50 to 300 %") && !size.greyed, "{}", size.help);
}
