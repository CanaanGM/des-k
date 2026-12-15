use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::UI::Shell::SHQueryUserNotificationState;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, HSTRING, PCWSTR};

pub const POLL_EVERY: Duration = Duration::from_millis(25);
pub const INDICATOR_CLASS: &str = "des-k-indicator";

pub fn cloaked(window: HWND) -> u32 {
    let mut value = 0u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut value as *mut u32 as *mut _, size_of::<u32>() as u32) };
    read.unwrap_or_else(|error| panic!("could not read whether window {window:?} is hidden, so it may be gone: {error}"));
    value
}

pub fn hidden(window: HWND) -> bool {
    cloaked(window) != 0
}

pub fn shown(window: HWND) -> bool {
    assert!(visible(window), "window {window:?} is gone or no longer visible, so whether des-k shows it says nothing");
    !hidden(window)
}

pub fn shown_window_of_class(class: &str) -> Option<HWND> {
    window_of_class(class).filter(|&window| visible(window))
}

pub fn window_of_class(class: &str) -> Option<HWND> {
    let class = HSTRING::from(class);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), None) }.ok().filter(|window| !window.is_invalid())
}

pub fn top_level_windows() -> Vec<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn push(window: HWND, found: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
        BOOL(1)
    }
    let mut found = Vec::new();
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe {
        let _ = EnumWindows(Some(push), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

pub fn process_of(window: HWND) -> u32 {
    let mut process_id = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    process_id
}

pub fn visible_windows_of(process_id: u32) -> Vec<HWND> {
    top_level_windows()
        .into_iter()
        .filter(|&window| process_of(window) == process_id && visible(window))
        .collect()
}

pub fn visible(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindowVisible(window) }.as_bool()
}

pub fn foreground() -> HWND {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetForegroundWindow() }
}

pub fn class_of(window: HWND) -> String {
    let mut text = [0u16; 256];
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let length = unsafe { GetClassNameW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

pub fn notification_state() -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    match unsafe { SHQueryUserNotificationState() } {
        Ok(state) => format!("{}", state.0),
        Err(error) => format!("unreadable ({error})"),
    }
}

pub fn rect_of(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    rect
}

pub fn primary_work_area() -> RECT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetMonitorInfoW(primary, &mut info) };
    info.rcWork
}

pub fn eventually(what: &str, timeout: Duration, mut holds: impl FnMut() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if holds() {
            return;
        }
        std::thread::sleep(POLL_EVERY);
    }
    assert!(holds(), "still not true after {timeout:?}: {what}");
}

pub fn stays(what: &str, period: Duration, mut holds: impl FnMut() -> bool) {
    let deadline = Instant::now() + period;
    while Instant::now() < deadline {
        assert!(holds(), "stopped being true within {period:?}: {what}");
        std::thread::sleep(POLL_EVERY);
    }
}

#[cfg(test)]
mod a_window_that_is_gone {
    use super::{hidden, shown};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE};
    use windows::core::w;

    fn a_plain_shown_window() -> HWND {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP | WS_VISIBLE, 0, 0, 0, 0, None, None, None, None) }.expect("a plain window")
    }

    fn destroy(window: HWND) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { DestroyWindow(window) }.expect("the plain window destroyed");
    }

    fn a_destroyed_window() -> HWND {
        let window = a_plain_shown_window();
        destroy(window);
        window
    }

    #[test]
    fn reads_as_shown_while_it_still_exists() {
        let window = a_plain_shown_window();
        let was_shown = shown(window);
        destroy(window);
        assert!(was_shown);
    }

    #[test]
    #[should_panic(expected = "is gone or no longer visible")]
    fn is_never_counted_as_shown() {
        shown(a_destroyed_window());
    }

    #[test]
    #[should_panic(expected = "so it may be gone")]
    fn is_never_counted_as_hidden() {
        hidden(a_destroyed_window());
    }
}
