use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::{ITaskbarList, TaskbarList};

use crate::desk::Desk;
use crate::helper::Helper;
use crate::shortcuts::jump;
use crate::{ACTS_WITHIN, FOCUS_HOLDS_FOR, NOTHING_HAPPENS_FOR, input, look, screen_reader};

const MAIN_TASKBAR: &str = "Shell_TrayWnd";
const APP_ID_START: &str = "des-k.functional.taskbar.";
const BUTTONS_SETTLE_WITHIN: Duration = Duration::from_secs(5);

type Buttons = Vec<(String, String)>;

fn helper_buttons() -> Buttons {
    let taskbar = look::window_of_class(MAIN_TASKBAR).expect("Windows shows no taskbar");
    let mut buttons = screen_reader::app_ids_and_names_of_taskbar_buttons_left_to_right(taskbar);
    buttons.retain(|(app_id, _)| app_id.to_lowercase().starts_with(APP_ID_START));
    buttons
}

fn letters(buttons: &Buttons) -> String {
    buttons.iter().map(|(app_id, _)| &app_id[APP_ID_START.len()..]).collect()
}

fn wait_for_buttons(when: &str, desk: &Desk, is_right: impl Fn(&Buttons) -> bool) -> Buttons {
    let deadline = Instant::now() + BUTTONS_SETTLE_WITHIN;
    loop {
        let buttons = helper_buttons();
        if is_right(&buttons) {
            return buttons;
        }
        if Instant::now() > deadline {
            let log: Vec<String> = desk.log().lines().filter(|line| line.contains("taskbar: ")).map(str::to_string).collect();
            panic!("{when}, the helpers' taskbar buttons are {buttons:?}. des-k's log says:\n{}", log.join("\n"));
        }
        std::thread::sleep(look::POLL_EVERY);
    }
}

fn move_button_to_the_end(window: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let taskbar: ITaskbarList = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_ALL) }.unwrap();
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe {
        taskbar.HrInit().unwrap();
        taskbar.DeleteTab(window).unwrap();
        taskbar.AddTab(window).unwrap();
    }
}

fn stack_top_first(windows: &[HWND]) {
    for &window in windows.iter().rev() {
        input::bring_to_front_and_keep_it_there(window, FOCUS_HOLDS_FOR);
    }
}

fn leave_and_come_back(helper: &Helper) {
    input::press(&jump(2));
    look::eventually("the helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    std::thread::sleep(NOTHING_HAPPENS_FOR);
    input::press(&jump(1));
    look::eventually("the helper windows shown on workspace 1", ACTS_WITHIN, || helper.all_shown());
    std::thread::sleep(NOTHING_HAPPENS_FOR);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn taskbar_buttons_come_back_in_the_order_you_left_them_in_and_not_in_stacking_order() {
    let desk = Desk::start("taskbar_order", "");
    let ids = ["a", "b", "c"].map(|letter| format!("{APP_ID_START}{letter}"));
    let helper = Helper::open_as_apps(&["des-k functional taskbar A", "des-k functional taskbar B", "des-k functional taskbar C"], &ids.each_ref().map(String::as_str));
    let [a, b, c] = helper.windows[..] else { panic!("three helper windows expected") };
    input::put_mouse_on_primary_screen();
    wait_for_buttons("after they opened", &desk, |buttons| buttons.len() == 3);
    move_button_to_the_end(b);
    move_button_to_the_end(c);
    move_button_to_the_end(a);
    stack_top_first(&[c, a, b]);
    wait_for_buttons("after a, the first one, moved to the end", &desk, |buttons| letters(buttons) == "bca");

    leave_and_come_back(&helper);
    wait_for_buttons("after a switch to workspace 2 and back (bca expected, cab is the stacking order)", &desk, |buttons| letters(buttons) == "bca");
    desk.wait_for_log("taskbar: read the order of", ACTS_WITHIN);

    stack_top_first(&[a, c, b]);
    leave_and_come_back(&helper);
    wait_for_buttons("after a second trip with another stacking order (bca expected, acb is the stacking order)", &desk, |buttons| letters(buttons) == "bca");
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn two_windows_of_one_app_and_another_app_keep_their_taskbar_places() {
    let desk = Desk::start("taskbar_order_one_app_twice", "");
    let ids = ["a", "a", "b"].map(|letter| format!("{APP_ID_START}{letter}"));
    let helper = Helper::open_as_apps(&["des-k functional taskbar one", "des-k functional taskbar two", "des-k functional taskbar other"], &ids.each_ref().map(String::as_str));
    let [one, two, other] = helper.windows[..] else { panic!("three helper windows expected") };
    input::put_mouse_on_primary_screen();
    wait_for_buttons("after they opened", &desk, |buttons| letters(buttons).contains('a') && letters(buttons).contains('b'));
    stack_top_first(&[other, two, one]);
    std::thread::sleep(NOTHING_HAPPENS_FOR);
    let before = helper_buttons();

    leave_and_come_back(&helper);
    wait_for_buttons(&format!("after a switch to workspace 2 and back ({before:?} expected)"), &desk, |buttons| *buttons == before);
}
