use super::*;
use crate::settings_page::tests::{ONE_SETTINGS_TEST_AT_A_TIME, fake_win};

#[test]
fn letting_go_keeps_a_dragged_place_though_windows_reports_the_lost_mouse_inside_release_capture() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let program: HINSTANCE = unsafe { GetModuleHandleW(None) }.unwrap().into();
    register_class(program);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WS_POPUP, 0, 0, 100, 100, None, None, Some(program), None) }.unwrap();
    PAGE.set(Some(Win { custom_drag_percent: Some((70.0, 20.0)), ..fake_win(ui::LIGHT, 1.0) }));
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetCapture(h) };
    let kept = take_what_was_dragged_before_releasing_the_mouse_clears_it();
    let left = get(|w| w.custom_drag_percent);
    PAGE.set(None);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = DestroyWindow(h); }
    assert_eq!(kept, Some((70.0, 20.0)));
    assert_eq!(left, Some(None));
}
