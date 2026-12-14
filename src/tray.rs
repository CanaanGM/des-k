use crate::tray_menu::{self, Check, Id, Menu, Quit};
use crate::install::{self, InstallFail, Msg, Outcome, Phase};
use crate::update::{self, Answer, Version};
use std::cell::{Cell, RefCell};
use std::path::Path;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{CreateBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, FIXED, GDI_ERROR, GGO_GRAY8_BITMAP, GLYPHMETRICS, GetGlyphOutlineW, MAT2, SelectObject},
    System::{
        Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IServiceProvider},
        LibraryLoader::GetModuleHandleW,
        SystemInformation::GetTickCount,
        Variant::{VARIANT, VT_I4},
    },
    UI::{
        Input::KeyboardAndMouse::GetDoubleClickTime,
        Shell::{
            CSIDL_DESKTOP, IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
            NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NINF_KEY, NOTIFY_ICON_DATA_FLAGS, NOTIFYICON_VERSION_4,
            NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows, Shell_NotifyIconGetRect,
            Shell_NotifyIconW,
        },
        WindowsAndMessaging::*,
    },
};
use windows::core::{BOOL, BSTR, Interface, PCWSTR, w};

const CLASS: PCWSTR = w!("des-k-tray");
const WM_TRAY: u32 = WM_APP + 11;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
const TIP_SHOWN_UNDER_VERSION_4: NOTIFY_ICON_DATA_FLAGS = NOTIFY_ICON_DATA_FLAGS(NIF_TIP.0 | NIF_SHOWTIP.0);

type HeldBalloon = (String, String, bool);

thread_local! {
    static WND: Cell<Option<HWND>> = const { Cell::new(None) };
    static ICON: Cell<Option<HICON>> = const { Cell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static HIDING_WARNING_SHOWN: Cell<bool> = const { Cell::new(false) };
    static HIDING_WARNING_TIP: RefCell<String> = const { RefCell::new(String::new()) };
    static NEXT_ANSWER_SHOWS_OVER_THE_WARNING: Cell<bool> = const { Cell::new(false) };
    static WAITING_FOR_THE_TASKBAR: Cell<bool> = const { Cell::new(false) };
    static BALLOON_CLICK: RefCell<Option<Click>> = const { RefCell::new(None) };
    static BALLOON_HELD_FOR_THE_ICON: RefCell<Option<HeldBalloon>> = const { RefCell::new(None) };
    static ANSWER_THE_MENU_ITEM_SAYS: Cell<Option<Answer>> = const { Cell::new(None) };
    static LAST_ICON_EVENT_BUT_MOUSE_MOVES: Cell<u32> = const { Cell::new(0) };
    static LAST_MENU_TOGGLE_EVENT_AND_TIME: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
}

const TIP: &str = "des-k";
const PAUSED_TIP: &str = "des-k · paused";

fn tip() -> String {
    match () {
        _ if HIDING_WARNING_SHOWN.get() => HIDING_WARNING_TIP.with_borrow(Clone::clone),
        _ if crate::ws::pause::paused() => PAUSED_TIP.to_string(),
        _ => TIP.to_string(),
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => on_icon_event(hwnd, wp, lp),
        update::WM_UPDATE => answered(update::unpack(wp, lp).unwrap_or(Answer::Failed(update::Fail::Crashed))),
        install::WM_INSTALL => on_install_message(wp, lp),
        _ if msg == TASKBAR_CREATED.get() => on_explorer_restart_or_taskbar_scale_change(hwnd),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

fn version_4_event(lp: LPARAM) -> u32 {
    (lp.0 & 0xFFFF) as u32
}

fn version_4_icon_point(wp: WPARAM) -> POINT {
    POINT { x: (wp.0 & 0xFFFF) as i16 as i32, y: (wp.0 >> 16 & 0xFFFF) as i16 as i32 }
}

fn on_icon_event(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    let event = version_4_event(lp);
    match event {
        NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU => clicked(hwnd, event, version_4_icon_point(wp)),
        NIN_BALLOONUSERCLICK => run_balloon_click(hwnd),
        _ => {}
    }
    if event != WM_MOUSEMOVE {
        LAST_ICON_EVENT_BUT_MOUSE_MOVES.set(event);
    }
}

fn run_balloon_click(hwnd: HWND) {
    match BALLOON_CLICK.take() {
        Some(Click::Open(what)) => open(Path::new(&what)),
        Some(Click::Install(v)) => install::start(hwnd, v),
        Some(Click::Check) => {
            ANSWER_THE_MENU_ITEM_SAYS.set(None);
            NEXT_ANSWER_SHOWS_OVER_THE_WARNING.set(true);
            update::check(hwnd);
        }
        Some(Click::Resume) => crate::ws::pause::resume(),
        None => {}
    }
}

fn on_install_message(wp: WPARAM, lp: LPARAM) {
    match install::unpack(wp, lp) {
        Some((m, v)) => install_said(m, v),
        None => warn!("tray: an install message it cannot read ({:#x}, {:#x})", wp.0, lp.0),
    }
}

fn on_explorer_restart_or_taskbar_scale_change(hwnd: HWND) {
    add(hwnd);
    crate::ws::restore::resync_soon();
    crate::backdrop::explorer_restarted();
}

pub fn init() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(inst) = (unsafe { GetModuleHandleW(None) }) else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&wc) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    match unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("des-k"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) } {
        Ok(h) => {
            let_in_the_icon_and_taskbar_messages_from_explorer(h);
            WND.set(Some(h));
            add(h);
        }
        Err(e) => warn!("tray: window not created: {e}"),
    }
}

fn let_in_the_icon_and_taskbar_messages_from_explorer(hwnd: HWND) {
    for m in [WM_TRAY, TASKBAR_CREATED.get()] {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        if let Err(e) = unsafe { ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, None) } {
            warn!("tray: message {m:#x} not let in from explorer: {e}");
        }
    }
}

pub fn remove() {
    if let Some(h) = WND.get() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data(h)); }
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

fn add(hwnd: HWND) {
    redraw_icon_at_the_taskbars_scale();
    let mut nid = data(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | TIP_SHOWN_UNDER_VERSION_4;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = ICON.get().unwrap_or_default();
    copy_cut_to_fit_with_ending_zero(&mut nid.szTip, &tip());
    if !add_or_modify(&nid) {
        return wait_quietly_while_there_is_no_taskbar();
    }
    if WAITING_FOR_THE_TASKBAR.replace(false) {
        info!("tray: icon added");
    }
    set_version_4_again_since_a_restarted_explorer_forgets_it(&mut nid);
    if let Some((title, text, warn)) = BALLOON_HELD_FOR_THE_ICON.take() {
        show(hwnd, &title, &text, warn);
    }
}

fn redraw_icon_at_the_taskbars_scale() {
    if let Some(old) = ICON.take() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { let _ = DestroyIcon(old); }
    }
    ICON.set(draw_icon());
}

fn add_or_modify(nid: &NOTIFYICONDATAW) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { Shell_NotifyIconW(NIM_ADD, nid).as_bool() || Shell_NotifyIconW(NIM_MODIFY, nid).as_bool() }
}

fn wait_quietly_while_there_is_no_taskbar() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    if unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_err() {
        if !WAITING_FOR_THE_TASKBAR.replace(true) {
            info!("tray: waiting for the taskbar (explorer is starting)");
        }
        return;
    }
    error!("tray: icon not added")
}

fn set_version_4_again_since_a_restarted_explorer_forgets_it(nid: &mut NOTIFYICONDATAW) {
    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if !unsafe { Shell_NotifyIconW(NIM_SETVERSION, nid) }.as_bool() {
        warn!("tray: icon version 4 refused, the menu can't tell a keyboard open from a click");
    }
}

fn clicked(hwnd: HWND, event: u32, at: POINT) {
    if same_event_again_within_a_double_click(event) {
        return;
    }
    if tray_menu::is_open() {
        return tray_menu::close(true);
    }
    if tray_menu::just_lost() {
        return;
    }
    let keyboard = opened_by_keyboard(event);
    let id = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let icon: Option<RECT> = unsafe { Shell_NotifyIconGetRect(&id) }.ok();
    tray_menu::open(menu(), at, icon, keyboard);
}

fn same_event_again_within_a_double_click(event: u32) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let (now, double_click) = unsafe { (GetTickCount(), GetDoubleClickTime()) };
    if LAST_MENU_TOGGLE_EVENT_AND_TIME.get().is_some_and(|(e, t)| e == event && now.wrapping_sub(t) < double_click) {
        return true;
    }
    LAST_MENU_TOGGLE_EVENT_AND_TIME.set(Some((event, now)));
    false
}

fn opened_by_keyboard(event: u32) -> bool {
    let context_menu_with_no_right_button_up_before_it = event == WM_CONTEXTMENU && LAST_ICON_EVENT_BUT_MOUSE_MOVES.get() != WM_RBUTTONUP;
    event == NIN_KEYSELECT || context_menu_with_no_right_button_up_before_it
}

pub fn window() -> Option<HWND> {
    WND.get()
}

fn copy_cut_to_fit_with_ending_zero(to: &mut [u16], text: &str) {
    let last = to.len() - 1;
    for (d, s) in to[..last].iter_mut().zip(text.encode_utf16().chain([0])) {
        *d = s;
    }
}

pub fn warn_if_broken() {
    if HIDING_WARNING_SHOWN.get() {
        return;
    }
    let Some(cause) = crate::cloak::why_hiding_is_off() else { return };
    let check = "Click here to check for updates.";
    let (title, text, tip) = match cause {
        crate::cloak::HidingOff::UnknownLayout(..) => unknown_windows_words(check),
        crate::cloak::HidingOff::LayoutCheckKeepsFailing => {
            warn!("hiding windows does not work: Windows refuses des-k's SetCloak call, most likely after an update changed it. Switching hides nothing until des-k is updated.");
            let text = format!("A Windows update most likely changed what des-k uses to hide windows. Switching hides nothing until des-k is updated. The log says more. {check}");
            ("des-k cannot hide windows", text, "des-k: hiding windows does not work, see the log".to_string())
        }
    };
    HIDING_WARNING_TIP.set(tip);
    HIDING_WARNING_SHOWN.set(true);
    balloon(title, &text, true, Some(Click::Check));
}

fn unknown_windows_words(check: &str) -> (&'static str, String, String) {
    let build = crate::log::windows_build();
    let text = match crate::ws::views::hidden_count() {
        Some(hidden_by_an_earlier_des_k) if hidden_by_an_earlier_des_k > 0 => {
            let n = hidden_by_an_earlier_des_k;
            let them = if n == 1 { "1 window".to_string() } else { format!("{n} windows") };
            format!("{build} is new to des-k, so switching hides nothing until an update. Click to check for one. Sign out and in to see {them} it hid.")
        }
        _ => format!("des-k does not know {build} yet, so switching hides nothing until des-k is updated. {check}"),
    };
    ("des-k does not know this Windows", text, format!("des-k: hiding is off, {build} is new to des-k"))
}

pub fn screens_changed(lines: &[String]) {
    if HIDING_WARNING_SHOWN.get() {
        return info!("tray: no balloon over the hiding warning, {} screen notes not shown", lines.len());
    }
    balloon("Screens changed", &lines.join("\n"), false, None);
}

pub fn paused_changed() {
    if let Some(h) = WND.get() {
        add(h);
    }
}

pub fn started_paused() {
    balloon("des-k is paused", "Click to resume", false, Some(Click::Resume));
}

pub fn cant_save() {
    balloon("des-k can't save your layout", "Check the free space on your system drive. Until it can save, des-k hides nothing.", true, None);
}

#[derive(Clone, Debug)]
enum Click {
    Open(String),
    Install(Version),
    Check,
    Resume,
}

fn balloon(title: &str, text: &str, warn: bool, click: Option<Click>) {
    BALLOON_CLICK.replace(click);
    if WAITING_FOR_THE_TASKBAR.get() {
        BALLOON_HELD_FOR_THE_ICON.replace(Some((title.into(), text.into(), warn)));
        return;
    }
    let Some(h) = WND.get() else { return };
    show(h, title, text, warn);
}

fn show(h: HWND, title: &str, text: &str, warn: bool) {
    let mut nid = data(h);
    nid.uFlags = NIF_INFO | TIP_SHOWN_UNDER_VERSION_4;
    nid.dwInfoFlags = if warn { NIIF_WARNING } else { NIIF_INFO };
    copy_cut_to_fit_with_ending_zero(&mut nid.szTip, &tip());
    copy_cut_to_fit_with_ending_zero(&mut nid.szInfoTitle, title);
    copy_cut_to_fit_with_ending_zero(&mut nid.szInfo, text);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool() {
        warn!("tray: balloon {title:?} not shown");
    }
}

fn read_or_built_version() -> String {
    update::ours().map_or_else(|| env!("CARGO_PKG_VERSION").to_string(), |v| v.to_string())
}

fn answered(a: Answer) {
    let ours = read_or_built_version();
    if HIDING_WARNING_SHOWN.get() || matches!(a, Answer::Newer(_)) {
        ANSWER_THE_MENU_ITEM_SAYS.set(Some(a));
    }
    if HIDING_WARNING_SHOWN.get() && !NEXT_ANSWER_SHOWS_OVER_THE_WARNING.replace(false) {
        return;
    }
    if let Answer::Newer(v) = a
        && let Some(f) = why_refused_this_run(v)
    {
        return refused_balloon_with_no_click(v, f);
    }
    match a {
        Answer::Newer(v) if install::can_install() => balloon("des-k update", &format!("des-k {v} is out (you have {ours}). Click here to install it."), false, Some(Click::Install(v))),
        Answer::Newer(v) => balloon("des-k update", &format!("des-k {v} is out (you have {ours}). Click here to open its page."), false, Some(Click::Open(update::release_page(v)))),
        Answer::UpToDate(_) => balloon("des-k is up to date", &format!("You have the newest des-k ({ours})."), false, None),
        Answer::Failed(f) => balloon("Could not check for updates", &f.balloon_words(), true, None),
    }
}

fn setup_log_or_release_page(v: Version) -> Click {
    Click::Open(install::setup_log().map_or_else(|| update::release_page(v), |p| p.to_string_lossy().into_owned()))
}

fn why_refused_this_run(v: Version) -> Option<InstallFail> {
    install::refused_this_run().filter(|&(r, _)| r == v).map(|(_, f)| f)
}

fn refused_balloon_with_no_click(v: Version, f: InstallFail) {
    balloon(&format!("des-k refused {v}"), &f.reason(), true, None);
}

fn install_said(m: Msg, v: Version) {
    let Msg::Failed(f) = m else { return };
    if HIDING_WARNING_SHOWN.get() {
        return info!("tray: no balloon over the hiding warning: the install of {v} failed ({f:?})");
    }
    match f {
        f if f.failed_the_publishers_proof() => refused_balloon_with_no_click(v, f),
        InstallFail::SetupStopped => balloon("des-k was not updated", &format!("The update to {v} did not install. Click here to open the setup's log."), true, Some(setup_log_or_release_page(v))),
        InstallFail::Slow => balloon("des-k was not updated", "The setup is taking unusually long. des-k carries on.", true, Some(setup_log_or_release_page(v))),
        f => balloon(&format!("Could not install des-k {v}"), &format!("{} Click here to open its page.", f.reason()), true, Some(Click::Open(update::release_page(v)))),
    }
}

pub fn installed(o: Outcome) {
    let (title, text, warn, click) = match o {
        Outcome::Nothing => return,
        Outcome::Updated(v) => ("des-k updated", format!("You now have des-k {v}."), false, None),
        Outcome::NotUpdated(v) => ("des-k was not updated", format!("The update to {v} did not install. Click here to open the setup's log."), true, Some(setup_log_or_release_page(v))),
    };
    if HIDING_WARNING_SHOWN.get() {
        return info!("tray: no balloon over the hiding warning: {title}: {text}");
    }
    balloon(title, &text, warn, click);
}

pub fn draw_icon() -> Option<HICON> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let px = if crate::ws::pause::paused() { gray(&logo_pixels(side)) } else { logo_pixels(side) };
    let mask_unread_beside_alpha_yet_required = vec![0u8; ((side + 15) / 16 * 2 * side) as usize];
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe {
        let color = CreateBitmap(side, side, 1, 32, Some(px.as_ptr().cast()));
        let mask = CreateBitmap(side, side, 1, 1, Some(mask_unread_beside_alpha_yet_required.as_ptr().cast()));
        let info = ICONINFO { fIcon: BOOL(1), hbmMask: mask, hbmColor: color, ..Default::default() };
        let icon_holding_copies_of_both = CreateIconIndirect(&info);
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon_holding_copies_of_both.inspect_err(|e| warn!("tray: icon not drawn: {e}")).ok()
    }
}

fn logo_pixels(side: i32) -> Vec<u32> {
    const PURPLE: [u32; 3] = [0x8E, 0x3F, 0xD9];
    const RED: [u32; 3] = [0xE5, 0x39, 0x35];
    let span = (2 * (side - 1)) as u32;
    let purple_bottom_left_to_red_top_right = |x: i32, y: i32| {
        let toward_red = (x + side - 1 - y) as u32;
        let channel = |i: usize| (PURPLE[i] * (span - toward_red) + RED[i] * toward_red) / span;
        0xFF00_0000 | channel(0) << 16 | channel(1) << 8 | channel(2)
    };
    let gap = (side / 8).max(2);
    let square = (side - gap) / 2;
    let margin = (side - 2 * square - gap) / 2;
    let mut px = vec![0u32; (side * side) as usize];
    for oy in [margin, margin + square + gap] {
        for ox in [margin, margin + square + gap] {
            for dy in 0..square {
                for dx in 0..square {
                    let corner_left_out_to_round_the_square = (dx == 0 || dx == square - 1) && (dy == 0 || dy == square - 1);
                    if corner_left_out_to_round_the_square {
                        continue;
                    }
                    px[((oy + dy) * side + ox + dx) as usize] = purple_bottom_left_to_red_top_right(ox + dx, oy + dy);
                }
            }
        }
    }
    px
}

fn gray(px: &[u32]) -> Vec<u32> {
    px.iter()
        .map(|&p| {
            let ch = |shift: u32| (p >> shift & 0xFF) as f32;
            let lightness = (0.299 * ch(16) + 0.587 * ch(8) + 0.114 * ch(0)).round() as u32;
            p & 0xFF00_0000 | lightness << 16 | lightness << 8 | lightness
        })
        .collect()
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub(crate) inset: f32,
    pub(crate) corner_radius: f32,
    pub(crate) digit_em: f32,
    pub(crate) segoe_small_cut: bool,
    pub(crate) dot_center_and_radius: (f32, f32, f32),
    pub(crate) clear_ring_around_dot: f32,
}

type StraightPixel = [f32; 4];

fn rgb_of(c: u32) -> [f32; 3] {
    [(c >> 16 & 0xFF) as f32 / 255.0, (c >> 8 & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0]
}

fn lay_over(below: &mut StraightPixel, c: u32, coverage: f32) {
    let out = coverage + below[3] * (1.0 - coverage);
    if out > 0.0 {
        let c = rgb_of(c);
        for i in 0..3 {
            below[i] = (c[i] * coverage + below[i] * below[3] * (1.0 - coverage)) / out;
        }
    }
    below[3] = out;
}

fn straight_argb_since_premultiplied_edges_draw_a_dark_fringe(p: &[StraightPixel]) -> Vec<u32> {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    p.iter().map(|d| ch(d[3]) << 24 | ch(d[0]) << 16 | ch(d[1]) << 8 | ch(d[2])).collect()
}

fn rounded_box_coverage(x: i32, y: i32, center: f32, half: f32, radius: f32, grow: f32) -> f32 {
    let (qx, qy) = ((x as f32 + 0.5 - center).abs() - (half - radius), (y as f32 + 0.5 - center).abs() - (half - radius));
    let distance = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - radius - grow;
    (0.5 - distance).clamp(0.0, 1.0)
}

fn windows_hinted_gray_glyph(ch: char, em: f32, small: bool) -> Option<(i32, i32, Vec<u8>)> {
    let face = match (crate::ui::fonts::has_segoe_ui_variable(), small) {
        (true, true) => "Segoe UI Variable Small Semibold",
        (true, false) => "Segoe UI Variable Display Semibold",
        (false, _) => "Segoe UI Semibold",
    };
    let font = crate::ui::fonts::font(PCWSTR(windows::core::HSTRING::from(face).as_ptr()), em, 600);
    let one = FIXED { fract: 0, value: 1 };
    let mat = MAT2 { eM11: one, eM22: one, ..Default::default() };
    let mut gm = GLYPHMETRICS::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe {
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, font.into());
        let size = GetGlyphOutlineW(dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, 0, None, &mat);
        let mut buf = vec![0u8; if size == GDI_ERROR as u32 { 0 } else { size as usize }];
        let got = !buf.is_empty() && GetGlyphOutlineW(dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, size, Some(buf.as_mut_ptr().cast()), &mat) != GDI_ERROR as u32;
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(font.into());
        if !got {
            return None;
        }
        let (w, h) = (gm.gmBlackBoxX as i32, gm.gmBlackBoxY as i32);
        let row_padded_to_whole_dwords = ((w + 3) & !3) as usize;
        Some((w, h, (0..h as usize).flat_map(|y| buf[y * row_padded_to_whole_dwords..y * row_padded_to_whole_dwords + w as usize].to_vec()).collect()))
    }
}

#[allow(dead_code)]
pub(crate) fn chip_pixels(size: i32, sh: &Shape, fill: u32, ink: u32, edge: Option<u32>, n: usize) -> Option<Vec<u32>> {
    let scale = size as f32 / 16.0;
    let (center, half, radius) = (size as f32 / 2.0, (8.0 - sh.inset) * scale, sh.corner_radius * scale);
    let rim = scale.floor().max(1.0);
    let mut px = vec![[0.0f32; 4]; (size * size) as usize];
    for y in 0..size {
        for x in 0..size {
            let a = rounded_box_coverage(x, y, center, half, radius, 0.0);
            let p = &mut px[(y * size + x) as usize];
            match edge {
                Some(e) => {
                    lay_over(p, e, a);
                    let inner = rounded_box_coverage(x, y, center, half, radius, -rim);
                    let k = rgb_of(fill);
                    let e = rgb_of(e);
                    for i in 0..3 {
                        p[i] = e[i] + (k[i] - e[i]) * inner;
                    }
                }
                None => lay_over(p, fill, a),
            }
        }
    }
    let (w, h, g) = windows_hinted_gray_glyph(char::from_digit(n as u32, 10)?, sh.digit_em * scale, sh.segoe_small_cut)?;
    let (left_on_whole_pixels, top_on_whole_pixels) = (((size - w) as f32 / 2.0).round() as i32, ((size - h) as f32 / 2.0).round() as i32);
    for gy in 0..h {
        for gx in 0..w {
            let (x, y) = (left_on_whole_pixels + gx, top_on_whole_pixels + gy);
            let k = g[(gy * w + gx) as usize] as f32 / 64.0;
            if k > 0.0 && (0..size).contains(&x) && (0..size).contains(&y) {
                let p = &mut px[(y * size + x) as usize];
                let i = rgb_of(ink);
                for j in 0..3 {
                    p[j] += (i[j] - p[j]) * k;
                }
            }
        }
    }
    Some(straight_argb_since_premultiplied_edges_draw_a_dark_fringe(&px))
}

#[allow(dead_code)]
pub(crate) fn with_dot(icon: &[u32], size: i32, sh: &Shape, color: u32) -> Vec<u32> {
    let scale = size as f32 / 16.0;
    let (dot_x, dot_y, dot_r) = sh.dot_center_and_radius;
    let (cx, cy, r) = (dot_x * scale, dot_y * scale, dot_r * scale);
    let round = |x: i32, y: i32, r: f32| {
        let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - r;
        (0.5 - d).clamp(0.0, 1.0)
    };
    let mut px: Vec<StraightPixel> = icon.iter().map(|&c| {
        let [r, g, b] = rgb_of(c);
        [r, g, b, (c >> 24) as f32 / 255.0]
    }).collect();
    for y in 0..size {
        for x in 0..size {
            let p = &mut px[(y * size + x) as usize];
            p[3] *= 1.0 - round(x, y, r + sh.clear_ring_around_dot * scale);
            lay_over(p, color, round(x, y, r));
        }
    }
    straight_argb_since_premultiplied_edges_draw_a_dark_fringe(&px)
}

fn update_item_now() -> Check {
    let ours = update::ours();
    match (install::phase(), ANSWER_THE_MENU_ITEM_SAYS.get()) {
        (Phase::Downloading(v), _) => Check::Downloading(v),
        (Phase::Installing(v), _) => Check::Installing(v),
        _ if update::running() => Check::Busy,
        (_, Some(Answer::Newer(v))) => match why_refused_this_run(v) {
            Some(f) => Check::Refused(v, f),
            None if install::can_install() => Check::Install(v),
            None => Check::Newer(v),
        },
        (_, Some(Answer::UpToDate(v))) => Check::UpToDate(ours.unwrap_or(v)),
        (_, Some(Answer::Failed(f))) => Check::Failed(f),
        (_, None) => Check::Ready,
    }
}

fn menu() -> Menu {
    let check = update_item_now();
    let st = crate::setup::state();
    let quit = match (st.windows_gestures_off, st.values_saved) {
        (true, true) => Quit::GesturesBackAtSignIn,
        (true, false) => Quit::NoGesturesUntilYouTurnThemOn,
        _ => Quit::Plain,
    };
    Menu {
        version: read_or_built_version(),
        screens: crate::ws::views::tray_screens(),
        broken: HIDING_WARNING_SHOWN.get(),
        hints_key: crate::settings::get().hints.first().copied(),
        paused: crate::ws::pause::paused(),
        swipes_off: crate::touchpad::present() && st.windows_gestures_off,
        log_file_exists: log_path().exists(),
        check,
        quit,
    }
}

fn log_path() -> std::path::PathBuf {
    crate::ws::store::data_dir().join("des-k.log")
}

pub fn act(id: Id) {
    let Some(hwnd) = WND.get() else { return };
    match id {
        Id::Hints => crate::hints::show(),
        Id::Settings => crate::settings_page::open(None),
        Id::Log => open(&log_path()),
        Id::Update => match ANSWER_THE_MENU_ITEM_SAYS.get() {
            Some(Answer::Newer(v)) if why_refused_this_run(v).is_none() && install::can_install() => install::start(hwnd, v),
            Some(Answer::Newer(v)) if why_refused_this_run(v).is_none() => open(Path::new(&update::release_page(v))),
            _ => {
                ANSWER_THE_MENU_ITEM_SAYS.set(None);
                update::check(hwnd);
            }
        },
        Id::Pause => crate::ws::pause::toggle(),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        Id::Quit => unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); },
    }
}

pub fn open(path: &Path) {
    if let Err(e) = shell_execute_inside_explorer(path) {
        warn!("tray: explorer did not open {} ({e}); open it yourself, or try again once explorer runs", path.file_name().unwrap_or_default().display());
    }
}

fn shell_execute_inside_explorer(path: &Path) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut desktop_location = VARIANT::default();
        (*desktop_location.Anonymous.Anonymous).vt = VT_I4;
        (*desktop_location.Anonymous.Anonymous).Anonymous.lVal = CSIDL_DESKTOP as i32;
        let empty = VARIANT::default();
        let mut desktop_window = 0;
        let desktop = windows.FindWindowSW(&desktop_location, &empty, SWC_DESKTOP, &mut desktop_window, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IShellFolderViewDual = browser.QueryActiveShellView()?.GetItemObject::<IDispatch>(SVGIO_BACKGROUND)?.cast()?;
        let shell: IShellDispatch2 = view.Application()?.cast()?;
        shell.ShellExecute(&BSTR::from(path.to_string_lossy().as_ref()), &empty, &empty, &empty, &empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{self, Theme, canvas::PIXEL_FORMAT_32BPP_ARGB, color::mix};
    use windows::Win32::Graphics::GdiPlus as gp;

    const DESIGN_PASS_CANDIDATES: [(&str, Shape); 3] = [
        ("tile", Shape { inset: 1.0, corner_radius: 3.0, digit_em: 12.0, segoe_small_cut: false, dot_center_and_radius: (14.0, 2.0, 2.0), clear_ring_around_dot: 1.0 }),
        ("full", Shape { inset: 0.0, corner_radius: 3.5, digit_em: 13.0, segoe_small_cut: false, dot_center_and_radius: (14.0, 2.0, 2.0), clear_ring_around_dot: 1.0 }),
        ("round", Shape { inset: 0.5, corner_radius: 7.5, digit_em: 12.0, segoe_small_cut: false, dot_center_and_radius: (14.0, 2.0, 2.0), clear_ring_around_dot: 1.0 }),
    ];

    fn save_see_through_png(w: i32, h: i32, px: &[u32], path: &std::path::Path) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            let mut image = std::ptr::null_mut();
            gp::GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_ARGB, Some(px.as_ptr().cast()), &mut image);
            let png = windows::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            let status = gp::GdipSaveImageToFile(image.cast(), &windows::core::HSTRING::from(path.as_os_str()), &png, std::ptr::null());
            assert_eq!(status.0, 0, "{}", path.display());
            gp::GdipDisposeImage(image.cast());
        }
    }

    fn one_themes_chips_then_your_colors_then_the_logo(size: i32, sh: &Shape, t: &Theme, yours: &Theme) -> Vec<Vec<u32>> {
        let chip = |t: &Theme, i: usize| {
            let b = t.b;
            let edge = (b.ws_edge > 0.0).then(|| mix(b.ws[i], 0, b.ws_edge));
            chip_pixels(size, sh, b.ws[i], b.on_ws[i], edge, i + 1).expect("a glyph")
        };
        let mut v: Vec<Vec<u32>> = (0..9).map(|i| chip(t, i)).collect();
        v.push(with_dot(&chip(t, 2), size, sh, t.b.acc));
        v.push(chip(yours, 0));
        v.push(chip(yours, 1));
        v.push(logo_pixels(size));
        v.push(with_dot(&logo_pixels(size), size, sh, t.b.acc));
        v
    }

    #[test]
    #[ignore]
    fn render_the_paused_icon_beside_the_running_one_so_gray_still_reads_as_four_squares() {
        ui::canvas::gdiplus();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("tray").join("icon");
        std::fs::create_dir_all(&dir).unwrap();
        for size in [16, 20, 24, 32] {
            let (on, off) = (logo_pixels(size), gray(&logo_pixels(size)));
            let w = size * 3;
            let mut strip = vec![0u32; (w * size) as usize];
            for y in 0..size as usize {
                let (row, s) = (y * w as usize, size as usize);
                strip[row..row + s].copy_from_slice(&on[y * s..(y + 1) * s]);
                strip[row + 2 * s..row + 3 * s].copy_from_slice(&off[y * s..(y + 1) * s]);
            }
            save_see_through_png(w, size, &strip, &dir.join(format!("paused-{size}.png")));
        }
    }

    #[test]
    fn the_paused_icon_is_gray_in_every_pixel_yet_keeps_the_logos_exact_shape() {
        let (on, off) = (logo_pixels(16), gray(&logo_pixels(16)));
        for (a, b) in on.iter().zip(&off) {
            assert_eq!(a >> 24, b >> 24, "same shape");
            let (r, g, bl) = (b >> 16 & 0xFF, b >> 8 & 0xFF, b & 0xFF);
            assert!(r == g && g == bl, "gray: {b:#010x}");
        }
        assert_ne!(on, off);
    }

    #[test]
    #[ignore]
    fn render_the_chip_candidates_for_the_design_page_one_icon_apart() {
        ui::canvas::gdiplus();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("tray").join("icon");
        std::fs::create_dir_all(&dir).unwrap();
        let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
        let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
        let (rose, rose_dark) = (ui::tests::rose(true), ui::tests::rose(false));
        let themes = [("light", ui::LIGHT, rose), ("dark", ui::DARK, rose_dark), ("aquatic", aquatic, aquatic), ("desert", desert, desert)];
        for (name, sh) in &DESIGN_PASS_CANDIDATES {
            for (tn, t, yours) in &themes {
                for size in [16, 20, 24, 32] {
                    let cells = one_themes_chips_then_your_colors_then_the_logo(size, sh, t, yours);
                    let w = size * (2 * cells.len() as i32 - 1);
                    let mut strip = vec![0u32; (w * size) as usize];
                    for (k, cell) in cells.iter().enumerate() {
                        for y in 0..size {
                            let at = (y * w + 2 * size * k as i32) as usize;
                            strip[at..at + size as usize].copy_from_slice(&cell[(y * size) as usize..((y + 1) * size) as usize]);
                        }
                    }
                    save_see_through_png(w, size, &strip, &dir.join(format!("{name}-{tn}-{size}.png")));
                }
            }
        }
    }

    #[test]
    fn a_balloon_before_the_taskbar_waits_for_the_icon_so_a_paused_start_at_logon_keeps_its_one_reminder() {
        WAITING_FOR_THE_TASKBAR.set(true);
        started_paused();
        assert_eq!(BALLOON_HELD_FOR_THE_ICON.take(), Some(("des-k is paused".into(), "Click to resume".into(), false)));
        assert!(matches!(BALLOON_CLICK.take(), Some(Click::Resume)), "a click on it still resumes");
        WAITING_FOR_THE_TASKBAR.set(false);
    }
}
