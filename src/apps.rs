use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::HICON,
    System::Threading::GetCurrentThreadId,
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        WindowsAndMessaging::{
            CHILDID_SELF, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, GA_ROOT, GetAncestor, GetWindowThreadProcessId, IsWindow, OBJID_WINDOW, PostThreadMessageW, WINEVENT_OUTOFCONTEXT,
            WINEVENT_SKIPOWNPROCESS, WM_APP,
        },
    },
};

use crate::{finder, restore, settings, ws};

pub const WM_OPENED: u32 = WM_APP + 17;
pub const WM_UNCLOAKED: u32 = WM_APP + 18;

thread_local! {
    static SHOW_AND_UNCLOAK_HOOKS: Cell<Option<[HWINEVENTHOOK; 2]>> = const { Cell::new(None) };
    static WAITING_FOR_TITLE_OR_APP_ID: RefCell<Vec<(isize, Instant, u32)>> = const { RefCell::new(Vec::new()) };
}

const WAIT_FOR: Duration = Duration::from_secs(1);

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_show(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, time: u32) {
    post_if_top_level(WM_OPENED, hwnd, object, child, time);
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_uncloak(_: HWINEVENTHOOK, _: u32, hwnd: HWND, object: i32, child: i32, _: u32, time: u32) {
    post_if_top_level(WM_UNCLOAKED, hwnd, object, child, time);
}

fn post_if_top_level(message: u32, hwnd: HWND, object: i32, child: i32, time: u32) {
    if hwnd.is_invalid() || object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let top_level = unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd;
    if top_level {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), message, WPARAM(hwnd.0 as usize), LPARAM(time as isize));
        }
    }
}

fn unhook(hook: HWINEVENTHOOK) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe {
        let _ = UnhookWinEvent(hook);
    }
}

pub fn sync() {
    let count = settings::get().apps.len();
    match (SHOW_AND_UNCLOAK_HOOKS.get(), count > 0) {
        (None, true) => {
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
            let show = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(on_show), 0, 0, flags) };
            // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
            let uncloak = unsafe { SetWinEventHook(EVENT_OBJECT_UNCLOAKED, EVENT_OBJECT_UNCLOAKED, None, Some(on_uncloak), 0, 0, flags) };
            if show.is_invalid() || uncloak.is_invalid() {
                [show, uncloak].into_iter().filter(|hook| !hook.is_invalid()).for_each(unhook);
                return error!("apps: show hook not installed, app rules do nothing");
            }
            ws::rules::mark_every_window_shown_once();
            SHOW_AND_UNCLOAK_HOOKS.set(Some([show, uncloak]));
            info!("apps: show hook in for {count} rule(s)");
        }
        (Some(hooks), false) => {
            hooks.into_iter().for_each(unhook);
            SHOW_AND_UNCLOAK_HOOKS.set(None);
            WAITING_FOR_TITLE_OR_APP_ID.take();
            ws::rules::forget_shown_once();
            info!("apps: no rules, show hook out");
        }
        (None, false) if !settings::get().alone.is_empty() => info!("apps: 0 rules, no show hook"),
        _ => {}
    }
}

fn still_open(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindow(Some(window)) }.as_bool()
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

pub fn opened(window: HWND, shown: u32) {
    if SHOW_AND_UNCLOAK_HOOKS.get().is_none() || !still_open(window) || !ws::rules::first_show(window) {
        return;
    }
    if let Try::Wait(_) = try_place(window, Some(shown)) {
        WAITING_FOR_TITLE_OR_APP_ID.with_borrow_mut(|waiting| waiting.push((window.0 as isize, Instant::now(), shown)));
    }
}

pub fn waiting() -> bool {
    WAITING_FOR_TITLE_OR_APP_ID.with_borrow(|waiting| !waiting.is_empty())
}

pub fn pending_tick() -> bool {
    if ws::pause::paused() {
        WAITING_FOR_TITLE_OR_APP_ID.take();
        return false;
    }
    let mut still_waiting = Vec::new();
    for (raw, since, shown) in WAITING_FOR_TITLE_OR_APP_ID.take() {
        let window = HWND(raw as *mut _);
        if SHOW_AND_UNCLOAK_HOOKS.get().is_none() || !still_open(window) {
            continue;
        }
        match try_place(window, Some(shown)) {
            Try::Done => {}
            Try::Wait(what) if since.elapsed() >= WAIT_FOR => info!("apps: a {} window left where it opened: {what} after 1 s", ws::views::who(window)),
            Try::Wait(_) => still_waiting.push((raw, since, shown)),
        }
    }
    WAITING_FOR_TITLE_OR_APP_ID.with_borrow_mut(|waiting| waiting.extend(still_waiting));
    waiting()
}

pub fn uncloaked(window: HWND) {
    let raw = window.0 as isize;
    let Some(shown) = WAITING_FOR_TITLE_OR_APP_ID.with_borrow(|waiting| waiting.iter().find(|entry| entry.0 == raw).map(|entry| entry.2)) else { return };
    if let Try::Done = try_place(window, Some(shown)) {
        WAITING_FOR_TITLE_OR_APP_ID.with_borrow_mut(|waiting| waiting.retain(|entry| entry.0 != raw));
    }
}

pub fn place_open() {
    if SHOW_AND_UNCLOAK_HOOKS.get().is_none() {
        return;
    }
    for window in ws::views::app_windows() {
        ws::rules::first_show(window);
        let _ = try_place(window, None);
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Seen {
    pub key: String,
    pub name: String,
    pub icon: HICON,
    pub device: String,
    pub ws: usize,
}

fn name_you_know(window: HWND, key: &str) -> String {
    finder::names::app_name(window).or_else(|| finder::names::store_name(key)).unwrap_or_else(|| key.trim_end_matches(".exe").to_string())
}

pub fn seen(open: &[(isize, String, usize)]) -> Vec<Seen> {
    let mut out: Vec<Seen> = Vec::new();
    for (raw, device, workspace) in open {
        let window = HWND(*raw as *mut _);
        let Some(key) = key_from(&restore::app(window, pid_of(window))) else { continue };
        if out.iter().any(|seen| seen.key == key) {
            continue;
        }
        out.push(Seen { name: name_you_know(window, &key), key, icon: finder::names::icon(window), device: device.clone(), ws: *workspace });
    }
    out
}

enum Try {
    Done,
    Wait(&'static str),
}

fn try_place(window: HWND, shown: Option<u32>) -> Try {
    let app = restore::app(window, pid_of(window));
    let process_unreadable = app.is_empty();
    if process_unreadable {
        return Try::Done;
    }
    let current = settings::get();
    let Some(key) = key_from(&app) else {
        let a_rule_names_a_store_app = current.apps.iter().any(|(rule_key, _)| rule_key.contains('!'));
        return if a_rule_names_a_store_app { Try::Wait("app id not readable") } else { Try::Done };
    };
    let Some((_, rule)) = current.apps.iter().find(|(rule_key, _)| *rule_key == key) else { return Try::Done };
    let store_app = app.contains('!');
    match ws::views::app_window(window) {
        Err("no title") => return Try::Wait("no title"),
        Err("cloaked") if store_app => return Try::Wait("still cloaked by Windows"),
        Err(why) => {
            info!("apps: a {key} window left where it opened: {why}");
            return Try::Done;
        }
        Ok(()) => {}
    }
    ws::rules::place_new(window, rule, name_you_know(window, &key), shown);
    Try::Done
}

pub fn key_from(app: &str) -> Option<String> {
    let key = app.rsplit('\\').next().unwrap_or_default();
    (!key.is_empty() && key != "applicationframehost.exe").then(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use super::key_from;

    #[test]
    fn exe_key_is_the_file_name_so_one_rule_matches_wherever_the_app_is_installed() {
        assert_eq!(key_from(r"c:\users\me\appdata\local\slack\app-4.41.0\slack.exe").as_deref(), Some("slack.exe"));
        assert_eq!(key_from(r"c:\windows\system32\notepad.exe").as_deref(), Some("notepad.exe"));
    }

    #[test]
    fn store_app_key_is_its_app_id() {
        let id = "microsoft.windowscalculator_8wekyb3d8bbwe!app";
        assert_eq!(key_from(id).as_deref(), Some(id));
    }

    #[test]
    fn frame_host_without_app_id_has_no_key_so_it_waits_rather_than_match_as_the_frame_host() {
        assert_eq!(key_from(r"c:\windows\system32\applicationframehost.exe"), None);
        assert_eq!(key_from(""), None);
    }
}
