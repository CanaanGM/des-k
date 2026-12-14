use std::process::{Child, Command, Stdio};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, SetTimer,
    TranslateMessage, WINDOW_EX_STYLE, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::look;

pub const TITLES_VARIABLE: &str = "DESK_FUNCTIONAL_HELPER_TITLES";
pub const PROCESS_TEST_NAME: &str = "helper_windows_process";
const TITLE_SEPARATOR: char = '|';
const WINDOW_SIZE: (i32, i32) = (480, 320);
const WINDOW_STEP: i32 = 48;
const WINDOWS_APPEAR_WITHIN: Duration = Duration::from_secs(15);
const GRANT_FOCUS_EVERY_MS: u32 = 10;

pub struct Helper {
    process: Child,
    pub windows: Vec<HWND>,
}

impl Helper {
    pub fn open(titles: &[&str]) -> Helper {
        let process = Command::new(std::env::current_exe().unwrap())
            .args([PROCESS_TEST_NAME, "--exact", "--ignored", "--nocapture", "--test-threads=1"])
            .env(TITLES_VARIABLE, titles.join(&TITLE_SEPARATOR.to_string()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let process_id = process.id();
        let mut helper = Helper { process, windows: Vec::new() };
        look::eventually(&format!("{} helper windows to open", titles.len()), WINDOWS_APPEAR_WITHIN, || look::visible_windows_of(process_id).len() == titles.len());
        helper.windows = titles.iter().map(|title| helper.window_titled(title)).collect();
        helper
    }

    fn window_titled(&self, title: &str) -> HWND {
        look::visible_windows_of(self.process.id())
            .into_iter()
            .find(|&window| title_of(window) == title)
            .unwrap_or_else(|| panic!("no helper window titled {title:?}"))
    }

    pub fn all_hidden(&self) -> bool {
        self.windows.iter().all(|&window| look::hidden(window))
    }

    pub fn all_shown(&self) -> bool {
        self.windows.iter().all(|&window| look::shown(window))
    }
}

pub fn exe_name() -> String {
    std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned()
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

pub fn title_of(window: HWND) -> String {
    let mut text = [0u16; 256];
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let length = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn helper_window_procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

pub fn run_helper_windows_until_killed() {
    let Ok(titles) = std::env::var(TITLES_VARIABLE) else { return };
    let class = w!("des-k-functional-helper");
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let instance = unsafe { GetModuleHandleW(None) }.unwrap();
    let window_class = WNDCLASSW { lpfnWndProc: Some(helper_window_procedure), hInstance: instance.into(), lpszClassName: class, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    unsafe { RegisterClassW(&window_class) };
    let area = look::primary_work_area();
    for (index, title) in titles.split(TITLE_SEPARATOR).enumerate() {
        let title = HSTRING::from(title);
        let offset = WINDOW_STEP * index as i32;
        let (x, y) = if area.right > area.left { (area.left + 100 + offset, area.top + 100 + offset) } else { (CW_USEDEFAULT, CW_USEDEFAULT) };
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        let created = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR(title.as_ptr()), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, y, WINDOW_SIZE.0, WINDOW_SIZE.1, None, None, Some(instance.into()), None)
        };
        created.unwrap();
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(None, 0, GRANT_FOCUS_EVERY_MS, None) };
    let mut message = MSG::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        if message.message == WM_TIMER && message.hwnd.is_invalid() {
            // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
            let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            continue;
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
