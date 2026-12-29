use std::process::Command;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

use crate::look;

const STORE_APP_FRAME_CLASS: &str = "ApplicationFrameWindow";
const CALCULATOR_LINK: &str = "calculator:";
const OPENS_WITHIN: Duration = Duration::from_secs(15);
const CLOSES_WITHIN: Duration = Duration::from_secs(5);

pub struct StoreApp {
    pub window: HWND,
}

fn shown_store_windows() -> Vec<HWND> {
    look::top_level_windows()
        .into_iter()
        .filter(|&window| look::class_of(window) == STORE_APP_FRAME_CLASS && look::visible(window) && !look::hidden(window))
        .collect()
}

impl StoreApp {
    pub fn open() -> StoreApp {
        let shown_before = shown_store_windows();
        let new_window = || shown_store_windows().into_iter().find(|window| !shown_before.contains(window));
        Command::new("explorer.exe").arg(CALCULATOR_LINK).status().unwrap();
        look::eventually("Windows' Calculator to open (these tests need it installed, as the Store app to hide)", OPENS_WITHIN, || new_window().is_some());
        StoreApp { window: new_window().expect("the Store app closed as soon as it opened") }
    }
}

impl Drop for StoreApp {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let _ = unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        let deadline = std::time::Instant::now() + CLOSES_WITHIN;
        while std::time::Instant::now() < deadline && shown_store_windows().contains(&self.window) {
            std::thread::sleep(look::POLL_EVERY);
        }
    }
}
