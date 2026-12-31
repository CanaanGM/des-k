#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod log;
mod apps;
mod backdrop;
mod cloak;
mod controls;
#[cfg(feature = "drill")]
mod drill;
mod finder;
mod gestures;
mod hints;
mod indicator;
mod install;
mod keys;
mod overview;
mod restore;
mod settings;
mod settings_page;
mod setup;
#[cfg(test)]
mod snapshot;
mod taskbar;
mod touchpad;
mod tray;
mod tray_menu;
mod ui;
mod uia;
mod update;
mod wallpaper;
mod welcome;
mod whats_new;
mod ws;

use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM},
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx},
        Console::{CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT, SetConsoleCtrlHandler},
        Threading::{GetCurrentProcess, GetCurrentThreadId, OpenProcessToken},
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        WindowsAndMessaging::{
            CHILDID_SELF, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, FindWindowW, GetMessageW, KillTimer, MSG, OBJID_WINDOW, PostMessageW,
            PostThreadMessageW, SetTimer, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CLOSE, WM_TIMER,
        },
    },
};
use windows::core::BOOL;

const WM_FOLLOW: u32 = WM_APP + 2;

const RESTORE_TICK_MS: u32 = 500;
const RULE_MOVED_WATCH_MS: u32 = 250;
const WAITING_FOR_TITLE_MS: u32 = 15;
const EVERY_SECOND_MS: u32 = 1000;

const DROPPED_WHILE_PAUSED: [u32; 12] = [
    WM_APP,
    keys::WM_SEND,
    keys::WM_JUMP,
    keys::WM_BACK,
    keys::WM_SEND_TO,
    keys::WM_PIN,
    keys::WM_HINTS,
    keys::WM_FINDER,
    keys::WM_OVERVIEW,
    touchpad::WM_GESTURE,
    apps::WM_UNCLOAKED,
    indicator::WM_ATTENTION,
];

const CLOSE_FINDER_AND_OVERVIEW: [u32; 8] = [WM_APP, indicator::WM_DISPLAY_CHANGED, keys::WM_SEND, keys::WM_JUMP, keys::WM_BACK, keys::WM_SEND_TO, keys::WM_PIN, keys::WM_HINTS];

const CLOSE_TRAY_MENU: [u32; 13] = [
    WM_APP,
    indicator::WM_DISPLAY_CHANGED,
    keys::WM_SEND,
    keys::WM_JUMP,
    keys::WM_BACK,
    keys::WM_SEND_TO,
    keys::WM_PIN,
    keys::WM_HINTS,
    keys::WM_PAUSE,
    keys::WM_FINDER,
    keys::WM_OVERVIEW,
    touchpad::WM_GESTURE,
    WM_FOLLOW,
];

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, hwnd: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if !hwnd.is_invalid() && obj == OBJID_WINDOW.0 && child == CHILDID_SELF as i32 {
        ws::switch::heard_foreground(hwnd);
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        unsafe {
            let _ = PostThreadMessageW(main_thread(), WM_FOLLOW, WPARAM(hwnd.0 as usize), LPARAM(0));
        }
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_console_close(event: u32) -> BOOL {
    let _ = join_com_multithreaded();
    ws::restore::restore_all();
    let session_ends = matches!(event, CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT);
    if !session_ends {
        setup::write_back();
    }
    log::flush();
    std::process::exit(0);
}

fn main_thread() -> u32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetCurrentThreadId() }
}

fn join_com_multithreaded() -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }
}

fn elevated() -> windows::core::Result<bool> {
    let mut token = HANDLE::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)? };
    let mut e = TOKEN_ELEVATION::default();
    let mut len = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as _), size_of_val(&e) as u32, &mut len) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe {
        let _ = CloseHandle(token);
    }
    read.map(|()| e.TokenIsElevated != 0)
}

fn start_installed_copy_through_its_logon_task() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let schtasks = std::env::var("SystemRoot").map_or("schtasks.exe".into(), |r| format!(r"{r}\System32\schtasks.exe"));
    match std::process::Command::new(schtasks).args(["/run", "/tn", "des-k"]).creation_flags(CREATE_NO_WINDOW).status() {
        Ok(s) if s.success() => info!("des-k task started"),
        Ok(s) => warn!("des-k task did not start ({s}): install des-k first, with its setup or install.ps1"),
        Err(e) => warn!("schtasks did not run: {e}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
struct BackdropInputs {
    shown_workspaces: u64,
    settings_version: u64,
    paused: bool,
}

fn backdrop_check(last: &mut Option<BackdropInputs>) {
    let s = settings::get();
    let paused = ws::pause::paused();
    let now = BackdropInputs { shown_workspaces: ws::views::SHOWN.load(std::sync::atomic::Ordering::Relaxed), settings_version: s.version(), paused };
    if *last == Some(now) {
        return;
    }
    *last = Some(now);
    let show_pictures = !paused;
    let wants = ws::views::shown().into_iter().map(|(rect, id, shown)| backdrop::Want {
        screen_rect_px: rect,
        shown_ws: shown,
        wallpapers: (0..s.count_for(&id)).map(|i| s.wallpaper_for(&id, i).filter(|_| show_pictures).and_then(backdrop::Source::of)).collect(),
        interval_minutes: (0..s.count_for(&id)).map(|i| s.interval_for(i)).collect(),
        screen_id: id,
    });
    let look = backdrop::Look { fit: s.wallpaper_fit, dim_percent: s.wallpaper_dim, fade_on_switch: s.wallpaper_fades(), fastest: s.fastest, shuffle: s.wallpaper_shuffle };
    backdrop::want(wants.collect(), look);
}

fn start_thread_timer(ms: u32) -> usize {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(None, 0, ms, None) }
}

fn stop_thread_timer(timer: &mut usize) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe {
        let _ = KillTimer(None, *timer);
    }
    *timer = 0;
}

fn start_timer_if_needed(timer: &mut usize, needed: bool, ms: u32) {
    if *timer == 0 && needed {
        *timer = start_thread_timer(ms);
    }
}

fn is_thread_timer(msg: &MSG, timer: usize) -> bool {
    msg.message == WM_TIMER && msg.hwnd.is_invalid() && timer != 0 && msg.wParam.0 == timer
}

struct Timers {
    restore: usize,
    rule_moved_watch: usize,
    waiting_for_title: usize,
    every_second: usize,
}

fn running_des_k() -> Option<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { FindWindowW(indicator::CLASS, None) }.ok()
}

fn main() -> windows::core::Result<()> {
    let running = running_des_k();
    match std::env::args().nth(1).as_deref() {
        Some("--start") => {
            match running {
                Some(_) => info!("des-k is already running"),
                None => start_installed_copy_through_its_logon_task(),
            }
            Ok(())
        }
        Some("--quit") => match running {
            Some(h) => {
                // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
                unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }
            }
            None => show_what_a_stopped_des_k_hid(),
        },
        _ if running.is_some() => {
            info!("des-k is already running");
            Ok(())
        }
        _ => run(),
    }
}

fn show_what_a_stopped_des_k_hid() -> windows::core::Result<()> {
    log::open(log::Opening::QuitWithNothingRunning);
    join_com_multithreaded()?;
    ws::store::rescue();
    setup::write_back();
    log::flush();
    Ok(())
}

fn run() -> windows::core::Result<()> {
    log::open(log::Opening::NewRun);
    #[cfg(feature = "drill")]
    drill::arm();
    say_whether_admin();
    use_real_pixels_on_scaled_screens();
    join_com_multithreaded()?;
    indicator::init();
    settings::store::load();
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--pretend-unknown-windows") {
        cloak::pretend_layout_unknown();
    }
    let restoring = adopt_the_saved_layout();
    hear_windows_come_to_the_front();
    install_exit_paths();
    keys::spawn(main_thread());
    setup::start();
    touchpad::spawn(main_thread());
    taskbar::start();
    tray::init();
    tray::installed(install::outcome());
    if ws::pause::paused() {
        tray::started_paused();
        ws::pause::remind_at_input();
    }
    install::cleanup();
    let first_run = open_first_run_and_mark_it_seen_at_once();
    whats_new::at_start(first_run);
    info!("des-k running: the shortcuts switch the monitor under the mouse ({}).", settings::get().counts_said());
    let mut timers = start_timers(restoring);
    message_loop(&mut timers);
    ws::restore::restore_all();
    setup::write_back();
    tray::remove();
    #[cfg(feature = "drill")]
    drill::report();
    info!("des-k stopped, all windows shown");
    log::flush();
    Ok(())
}

fn say_whether_admin() {
    match elevated() {
        Ok(true) => info!("des-k runs as admin: its keys work whatever window has focus"),
        Ok(false) => info!("des-k runs without admin: its keys stop while an admin window (Task Manager, an admin terminal) has focus"),
        Err(e) => warn!("cannot tell whether des-k runs as admin: {e}"),
    }
}

fn use_real_pixels_on_scaled_screens() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn adopt_the_saved_layout() -> ws::restore::Restoring {
    cloak::check_at_start(&ws::views::app_windows());
    let restoring = ws::restore::load();
    ws::alone::sweep();
    apps::sync();
    restoring
}

fn hear_windows_come_to_the_front() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
    if hook.is_invalid() {
        warn!("foreground hook not installed: no follow, and the finder only counts its own picks as recent");
    }
}

fn install_exit_paths() {
    std::panic::set_hook(Box::new(move |info| {
        log::panic(info);
        ws::restore::restore_after_panic();
        setup::write_back();
        log::flush();
        std::process::exit(101);
    }));
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(on_console_close), true);
    }
}

fn open_first_run_and_mark_it_seen_at_once() -> bool {
    let first_run = settings::get().first_run_seen != Some(true);
    if first_run {
        welcome::show();
        if let Err(why) = settings::edit::write(settings::edit::Edit::Value("first_run_seen", true.into())) {
            error!("first run: could not write first_run_seen = true, so it opens again at the next start ({why})");
        }
    }
    first_run
}

fn start_timers(restoring: ws::restore::Restoring) -> Timers {
    let mut timers = Timers { restore: 0, rule_moved_watch: 0, waiting_for_title: 0, every_second: 0 };
    if restoring == ws::restore::Restoring::NewSignIn {
        apps::place_open();
        start_timer_if_needed(&mut timers.rule_moved_watch, ws::rules::watching_rule_moved_windows(), RULE_MOVED_WATCH_MS);
    }
    if restoring != ws::restore::Restoring::No {
        timers.restore = start_thread_timer(RESTORE_TICK_MS);
        if !ws::restore::restore_tick() && timers.restore != 0 {
            stop_thread_timer(&mut timers.restore);
        }
    }
    timers.every_second = start_thread_timer(EVERY_SECOND_MS);
    if timers.every_second == 0 {
        warn!("settings: no file watch, hand edits apply at the next start");
    }
    timers
}

fn message_loop(timers: &mut Timers) {
    let mut backdrop_inputs = None;
    backdrop_check(&mut backdrop_inputs);
    let mut msg = MSG::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if ws::pause::paused() && DROPPED_WHILE_PAUSED.contains(&msg.message) {
            continue;
        }
        if overview_took_the_switch(&msg) {
            continue;
        }
        if CLOSE_FINDER_AND_OVERVIEW.contains(&msg.message) {
            finder::close(true);
            overview::close(true);
        }
        if CLOSE_TRAY_MENU.contains(&msg.message) {
            let give_focus_back = msg.message != WM_FOLLOW;
            tray_menu::close(give_focus_back);
        }
        if is_quit(&msg) {
            break;
        }
        handle(&msg, timers);
        backdrop_check(&mut backdrop_inputs);
    }
}

fn overview_took_the_switch(msg: &MSG) -> bool {
    match msg.message {
        WM_APP if msg.hwnd.is_invalid() => overview::step_workspace(msg.wParam.0 as isize),
        keys::WM_JUMP => overview::show_workspace(msg.wParam.0),
        _ => false,
    }
}

fn is_quit(msg: &MSG) -> bool {
    msg.message == WM_CLOSE && matches!(ws::views::class_name(msg.hwnd).as_str(), "des-k-indicator" | "des-k-tray")
}

fn handle(msg: &MSG, timers: &mut Timers) {
    let window = HWND(msg.wParam.0 as *mut _);
    match msg.message {
        WM_APP => {
            #[cfg(feature = "drill")]
            let started = std::time::Instant::now();
            ws::switch::switch(msg.wParam.0 as isize, ws::switch::Source::Keys);
            #[cfg(feature = "drill")]
            drill::switched(started.elapsed());
            welcome::tried(welcome::Try::Switch);
        }
        indicator::WM_DISPLAY_CHANGED => {
            ws::screens::check_screens(false);
            settings_page::tick();
            welcome::tick();
        }
        WM_FOLLOW => {
            finder::came_to_front(window);
            if settings::get().follow_activation && !ws::pause::paused() {
                ws::switch::follow(window);
            }
        }
        keys::WM_SEND => ws::moves::send(ws::moves::To::Step(msg.wParam.0 as isize), msg.lParam.0 != 0),
        keys::WM_JUMP => ws::switch::jump(msg.wParam.0, ws::switch::Source::Keys),
        keys::WM_BACK => ws::switch::back(ws::switch::Source::Keys),
        keys::WM_SEND_TO => ws::moves::send(ws::moves::To::Index(msg.wParam.0), msg.lParam.0 != 0),
        keys::WM_PIN => ws::moves::pin(),
        keys::WM_PAUSE => ws::pause::toggle(),
        apps::WM_OPENED if ws::pause::paused() => leave_where_windows_put_it(window),
        apps::WM_OPENED => {
            apps::opened(window, msg.lParam.0 as u32);
            start_timer_if_needed(&mut timers.rule_moved_watch, ws::rules::watching_rule_moved_windows(), RULE_MOVED_WATCH_MS);
            start_timer_if_needed(&mut timers.waiting_for_title, apps::waiting(), WAITING_FOR_TITLE_MS);
        }
        apps::WM_UNCLOAKED => {
            ws::rules::hold_rule_hide(window);
            apps::uncloaked(window);
            start_timer_if_needed(&mut timers.rule_moved_watch, ws::rules::watching_rule_moved_windows(), RULE_MOVED_WATCH_MS);
        }
        indicator::WM_ATTENTION => mark_and_maybe_show_attention(window),
        keys::WM_FINDER => {
            overview::close(true);
            finder::toggle(ws::switch::Source::Keys);
        }
        keys::WM_RECORDED => hand_recorded_shortcut_to_the_recording_window(msg.wParam.0 as u16, msg.lParam.0 as u8),
        keys::WM_HINTS => hints::toggle(ws::switch::Source::Keys),
        keys::WM_OVERVIEW => {
            finder::close(true);
            overview::toggle();
            if overview::is_open() {
                welcome::tried(welcome::Try::Overview);
            }
        }
        touchpad::WM_GESTURE => gestures::run(msg.wParam.0),
        touchpad::WM_TOUCHPADS_CHANGED => {
            welcome::refresh();
            hints::refresh();
        }
        _ if is_thread_timer(msg, timers.restore) => {
            if !ws::restore::restore_tick() {
                stop_thread_timer(&mut timers.restore);
            }
        }
        _ if is_thread_timer(msg, timers.rule_moved_watch) => {
            if !ws::rules::put_back_rule_moved_windows() {
                stop_thread_timer(&mut timers.rule_moved_watch);
            }
        }
        _ if is_thread_timer(msg, timers.waiting_for_title) => {
            if !apps::pending_tick() {
                stop_thread_timer(&mut timers.waiting_for_title);
            }
            start_timer_if_needed(&mut timers.rule_moved_watch, ws::rules::watching_rule_moved_windows(), RULE_MOVED_WATCH_MS);
        }
        _ if is_thread_timer(msg, timers.every_second) => every_second(),
        _ if hints::took_key(msg) || finder::took_key(msg) || overview::took_key(msg) => {}
        _ => dispatch(msg),
    }
}

fn leave_where_windows_put_it(window: HWND) {
    ws::rules::first_show(window);
}

fn mark_and_maybe_show_attention(window: HWND) {
    let popup = ws::focus::attention(window);
    overview::marks_changed();
    if let Some(p) = popup
        && !overview::is_open()
        && !indicator::busy(p.mon)
    {
        let app_name_never_the_title = finder::names::app_name(p.hwnd).unwrap_or_default();
        let text = settings::attention_line(&app_name_never_the_title);
        indicator::show(p.mon, p.card.with(indicator::Line::Wants { text, ws: p.ws }));
    }
}

fn hand_recorded_shortcut_to_the_recording_window(vk: u16, mods: u8) {
    match keys::recording_window() {
        Some(h) if hints::owns(h) => hints::recorded(vk, mods),
        Some(h) if welcome::owns(h) => welcome::recorded(vk, mods),
        Some(h) if settings_page::owns(h) => settings_page::recording::recorded(vk, mods),
        _ => {}
    }
}

fn every_second() {
    if ui::refresh() {
        ui::repaint_all();
    }
    settings::store::watch();
    ws::alone::sweep();
    ws::screens::check_screens(true);
    ws::restore::resync();
    ws::pause::retry_showing();
    ws::pause::show_start_reminder_if_due();
    tray::warn_if_broken();
    if ws::store::cant_save_due() {
        tray::cant_save();
    }
    settings_page::tick();
    welcome::tick();
    whats_new::tick();
}

fn dispatch(msg: &MSG) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe {
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}
