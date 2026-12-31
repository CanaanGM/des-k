use std::time::Duration;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU, VK_RWIN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FLASHW_ALL, FLASHWINFO, FlashWindowEx, SetCursorPos, SetForegroundWindow,
};

use crate::look;

const EXTENDED_KEYS: [VIRTUAL_KEY; 14] = [VK_LWIN, VK_RWIN, VK_RCONTROL, VK_RMENU, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_INSERT, VK_DELETE];
const SETTLE_AFTER_KEYS: Duration = Duration::from_millis(60);
const BETWEEN_DRAG_STEPS: Duration = Duration::from_millis(15);

fn key_event(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if EXTENDED_KEYS.contains(&key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send(inputs: &[INPUT]) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    assert_eq!(sent as usize, inputs.len(), "Windows took {sent} of {} key events: is another program blocking input?", inputs.len());
}

pub fn press(keys: &[VIRTUAL_KEY]) {
    let downs = keys.iter().map(|&key| key_event(key, false));
    let ups = keys.iter().rev().map(|&key| key_event(key, true));
    send(&downs.chain(ups).collect::<Vec<_>>());
    std::thread::sleep(SETTLE_AFTER_KEYS);
}

pub fn put_mouse_at(x: i32, y: i32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let _ = unsafe { SetCursorPos(x, y) };
}

fn left_button(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn clicks_at(point: POINT, clicks: usize) {
    put_mouse_at(point.x, point.y);
    let one_click = [left_button(MOUSEEVENTF_LEFTDOWN), left_button(MOUSEEVENTF_LEFTUP)];
    send(&one_click.repeat(clicks));
    std::thread::sleep(SETTLE_AFTER_KEYS);
}

pub fn click_at(point: POINT) {
    clicks_at(point, 1);
}

pub fn double_click_at(point: POINT) {
    clicks_at(point, 2);
}

pub fn drag(from: POINT, to: POINT) {
    const STEPS: i32 = 20;
    put_mouse_at(from.x, from.y);
    send(&[left_button(MOUSEEVENTF_LEFTDOWN)]);
    for step in 1..=STEPS {
        put_mouse_at(from.x + (to.x - from.x) * step / STEPS, from.y + (to.y - from.y) * step / STEPS);
        std::thread::sleep(BETWEEN_DRAG_STEPS);
    }
    send(&[left_button(MOUSEEVENTF_LEFTUP)]);
    std::thread::sleep(SETTLE_AFTER_KEYS);
}

pub fn put_mouse_on_primary_screen() {
    let area = look::primary_work_area();
    put_mouse_at((area.left + area.right) / 2, (area.top + area.bottom) / 2);
}

pub fn bring_to_front_and_keep_it_there(window: HWND, holds_for: Duration) {
    look::eventually("the window to come to the front and keep the focus", Duration::from_secs(10), || {
        bring_to_front(window);
        std::thread::sleep(holds_for);
        look::foreground() == window
    });
}

pub fn bring_to_front(window: HWND) {
    look::eventually("the helper window to come to the front", Duration::from_secs(5), || {
        if look::foreground() == window {
            return true;
        }
        ask_for_the_front(window);
        look::foreground() == window
    });
}

pub fn type_text(text: &str) {
    let events: Vec<INPUT> = text
        .encode_utf16()
        .flat_map(|unit| {
            [false, true].map(|up| {
                let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
                INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
            })
        })
        .collect();
    send(&events);
    std::thread::sleep(SETTLE_AFTER_KEYS);
}

pub fn let_any_process_take_focus() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

pub fn press_and_let_des_k_take_focus(keys: &[VIRTUAL_KEY]) {
    press(keys);
    let_any_process_take_focus();
}

pub fn ask_for_the_front(window: HWND) {
    send(&[key_event(VK_MENU, false), key_event(VK_MENU, true)]);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { SetForegroundWindow(window) };
}

pub fn flash(window: HWND) {
    let flash = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: window, dwFlags: FLASHW_ALL, uCount: 3, dwTimeout: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let _ = unsafe { FlashWindowEx(&flash) };
}
