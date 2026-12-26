use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentProcessId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        Input::{KeyboardAndMouse::*, RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE, RegisterRawInputDevices},
        WindowsAndMessaging::*,
    },
};
use windows::core::{PCWSTR, w};

use crate::settings::{self, ALT, CTRL, Combo, SHIFT, WIN};

const DES_K_INPUT_TAG: usize = 0x7064_6B73;
const UNASSIGNED_KEY: u16 = 0xE8;
const TAP_UNASSIGNED_KEY: [(u16, bool); 2] = [(UNASSIGNED_KEY, false), (UNASSIGNED_KEY, true)];
const F23_FROM_THE_COPILOT_KEY: u16 = VK_F23.0;
const LEFT_WIN: u16 = VK_LWIN.0;
const LEFT_SHIFT: u16 = VK_LSHIFT.0;
const EXTENDED_KEYS: [VIRTUAL_KEY; 12] = [VK_RCONTROL, VK_LWIN, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_INSERT, VK_DELETE];

pub const WM_SEND: u32 = WM_APP + 3;
pub const WM_JUMP: u32 = WM_APP + 4;
pub const WM_SEND_TO: u32 = WM_APP + 5;
pub const WM_FINDER: u32 = WM_APP + 6;
pub const WM_OVERVIEW: u32 = WM_APP + 7;
pub const WM_RECORDED: u32 = WM_APP + 10;
pub const WM_PIN: u32 = WM_APP + 12;
pub const WM_HINTS: u32 = WM_APP + 14;
pub const WM_BACK: u32 = WM_APP + 19;
pub const WM_PAUSE: u32 = WM_APP + 20;

const PREVIOUS: isize = -1;
const NEXT: isize = 1;
const FOLLOW: isize = 1;
const STAY: isize = 0;

const SWALLOW: bool = true;
const PASS_ON: bool = false;

const WATCH_CLASS: PCWSTR = w!("des-k-keys");
const CHECK_HOOK_TIMER: usize = 1;
const CHECK_HOOK_EVERY_MS: u32 = 5000;
const RAW_KEYS_THAT_PROVE_THE_HOOK_GONE: u32 = 3;
const WIN_DOWN_TRUSTED_FOR_MS: u32 = 5000;
const GENERIC_DESKTOP_PAGE: u16 = 0x01;
const KEYBOARD_USAGE: u16 = 0x06;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
static RECORDING: AtomicBool = AtomicBool::new(false);
static RECORDING_WINDOW: AtomicIsize = AtomicIsize::new(0);
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn set_paused(on: bool) {
    PAUSED.store(on, Ordering::Relaxed);
}

pub fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

pub fn record(window: HWND, on: bool) {
    let raw_window = window.0 as isize;
    if on {
        RECORDING_WINDOW.store(raw_window, Ordering::Relaxed);
    } else if RECORDING_WINDOW.compare_exchange(raw_window, 0, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    RECORDING.store(on, Ordering::Relaxed);
}

pub fn recording_window() -> Option<HWND> {
    let raw_window = RECORDING_WINDOW.load(Ordering::Relaxed);
    (raw_window != 0).then_some(HWND(raw_window as *mut _))
}

#[derive(Clone, Copy, Default)]
struct CopilotKey {
    win_down: bool,
    win_down_before_last_win_press: bool,
    shift_down: bool,
    shift_down_before_last_shift_press: bool,
    pressing: bool,
    f23_released: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum WinProbe {
    Watching,
    FoundWinMissing,
    Logged,
}

thread_local! {
    static COPILOT_KEY: Cell<CopilotKey> = Cell::default();
    static HELD_SHORTCUT_KEY: Cell<Option<u16>> = const { Cell::new(None) };
    static KEYS_THE_RECORDER_OWNS: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static HOOK_EVENTS_SINCE_CHECK: Cell<u32> = const { Cell::new(0) };
    static RAW_KEYS_SINCE_CHECK: Cell<u32> = const { Cell::new(0) };
    static WATCH_WINDOW: Cell<Option<HWND>> = const { Cell::new(None) };
    static RAW_KEYS_ON: Cell<bool> = const { Cell::new(false) };
    static WIN_LET_THROUGH_AT: Cell<Option<u32>> = const { Cell::new(None) };
    static WIN_PROBE: Cell<WinProbe> = const { Cell::new(WinProbe::Watching) };
}

fn modifier_bit(vk: u16) -> u8 {
    match VIRTUAL_KEY(vk) {
        VK_LWIN | VK_RWIN => WIN,
        VK_LCONTROL | VK_RCONTROL | VK_CONTROL => CTRL,
        VK_LMENU | VK_RMENU | VK_MENU => ALT,
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => SHIFT,
        _ => 0,
    }
}

fn releasing_opens_a_menu(modifiers: u8) -> bool {
    modifiers & (WIN | ALT) != 0
}

fn post_to_main(message: u32, wparam: usize, lparam: isize) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe {
        let _ = PostThreadMessageW(MAIN_THREAD.load(Ordering::Relaxed), message, WPARAM(wparam), LPARAM(lparam));
    }
}

trait WindowsCalls {
    fn modifiers_held(&self) -> u8;
    fn type_keys(&self, keys: &[(u16, bool)]);
    fn post_to_main(&self, message: u32, wparam: usize, lparam: isize);
}

struct RealWindows;

impl WindowsCalls for RealWindows {
    fn modifiers_held(&self) -> u8 {
        modifiers_held_now()
    }

    fn type_keys(&self, keys: &[(u16, bool)]) {
        send_own_keys(keys);
    }

    fn post_to_main(&self, message: u32, wparam: usize, lparam: isize) {
        post_to_main(message, wparam, lparam);
    }
}

fn recorder(vk: u16, up: bool, windows: &impl WindowsCalls) -> bool {
    let recording = RECORDING.load(Ordering::Relaxed);
    let slot = vk as usize & 0xFF;
    if up {
        let was_owned = KEYS_THE_RECORDER_OWNS.with_borrow_mut(|owned| std::mem::take(&mut owned[slot]));
        if was_owned {
            return SWALLOW;
        }
        let went_down_before_recording = recording;
        if went_down_before_recording && releasing_opens_a_menu(modifier_bit(vk)) {
            windows.type_keys(&TAP_UNASSIGNED_KEY);
        }
        return PASS_ON;
    }
    let is_repeat = KEYS_THE_RECORDER_OWNS.with_borrow(|owned| owned[slot]);
    if is_repeat {
        return SWALLOW;
    }
    if !recording {
        return PASS_ON;
    }
    let modifiers_windows_never_saw = KEYS_THE_RECORDER_OWNS.with_borrow_mut(|owned| {
        owned[slot] = true;
        owned.iter().enumerate().filter(|(_, down)| **down).fold(0, |bits, (key, _)| bits | modifier_bit(key as u16))
    });
    if modifier_bit(vk) == 0 {
        windows.post_to_main(WM_RECORDED, vk as usize, (windows.modifiers_held() | modifiers_windows_never_saw) as isize);
    }
    SWALLOW
}

fn route(vk: u16, up: bool, settings: &settings::Settings, windows: &impl WindowsCalls) -> bool {
    if RECORDING.load(Ordering::Relaxed) || KEYS_THE_RECORDER_OWNS.with_borrow(|owned| owned[vk as usize & 0xFF]) {
        return recorder(vk, up, windows);
    }
    shortcut(vk, up, settings, windows)
}

fn key_event(vk: u16, up: bool, tag: usize) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if EXTENDED_KEYS.iter().any(|extended| extended.0 == vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: tag },
        },
    }
}

fn own_key(vk: u16, up: bool) -> INPUT {
    key_event(vk, up, DES_K_INPUT_TAG)
}

fn key_the_hook_hears(vk: u16, up: bool) -> INPUT {
    key_event(vk, up, 0)
}

fn send_inputs(inputs: &[INPUT]) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

fn send_own_keys(keys: &[(u16, bool)]) {
    let inputs: Vec<INPUT> = keys.iter().map(|&(vk, up)| own_key(vk, up)).collect();
    send_inputs(&inputs);
}

fn tap_unassigned_key() {
    send_own_keys(&TAP_UNASSIGNED_KEY);
}

pub fn let_des_k_move_focus() {
    tap_unassigned_key();
}

pub fn tap_straight_to_windows(vks: &[u16]) {
    let keys: Vec<(u16, bool)> = vks.iter().map(|&vk| (vk, false)).chain(vks.iter().rev().map(|&vk| (vk, true))).collect();
    send_own_keys(&keys);
}

pub fn type_as_if_you_pressed(combo: Combo) {
    let modifiers: Vec<u16> = [(WIN, VK_LWIN), (CTRL, VK_LCONTROL), (ALT, VK_LMENU), (SHIFT, VK_LSHIFT)]
        .iter()
        .filter(|(bit, _)| combo.mods & bit != 0)
        .map(|(_, vk)| vk.0)
        .collect();
    let mut inputs: Vec<INPUT> = modifiers.iter().map(|&vk| key_the_hook_hears(vk, false)).collect();
    inputs.extend([key_the_hook_hears(combo.vk, false), key_the_hook_hears(combo.vk, true)]);
    if releasing_opens_a_menu(combo.mods) {
        inputs.extend([own_key(UNASSIGNED_KEY, false), own_key(UNASSIGNED_KEY, true)]);
    }
    inputs.extend(modifiers.iter().rev().map(|&vk| key_the_hook_hears(vk, true)));
    send_inputs(&inputs);
}

pub fn middle_click() {
    let click = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, dwExtraInfo: DES_K_INPUT_TAG, ..Default::default() } },
    };
    send_inputs(&[click(MOUSEEVENTF_MIDDLEDOWN), click(MOUSEEVENTF_MIDDLEUP)]);
}

fn is_down_now(vk: VIRTUAL_KEY) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    (unsafe { GetAsyncKeyState(vk.0 as i32) }) < 0
}

fn modifiers_held_now() -> u8 {
    [(is_down_now(VK_LWIN) || is_down_now(VK_RWIN), WIN), (is_down_now(VK_CONTROL), CTRL), (is_down_now(VK_MENU), ALT), (is_down_now(VK_SHIFT), SHIFT)]
        .into_iter()
        .filter(|(down, _)| *down)
        .fold(0, |bits, (_, bit)| bits | bit)
}

fn workspace_of_digit(vk: u16) -> Option<usize> {
    match vk {
        v if (b'1' as u16..=b'9' as u16).contains(&v) => Some((v - b'1' as u16) as usize),
        v if (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&v) => Some((v - VK_NUMPAD1.0) as usize),
        _ => None,
    }
}

fn decide(settings: &settings::Settings, combo: Combo) -> Option<(u32, isize, isize)> {
    let lists: [(&[Combo], u32, isize, isize); 12] = [
        (&settings.previous, WM_APP, PREVIOUS, 0),
        (&settings.next, WM_APP, NEXT, 0),
        (&settings.back, WM_BACK, 0, 0),
        (&settings.send_previous, WM_SEND, PREVIOUS, FOLLOW),
        (&settings.send_next, WM_SEND, NEXT, FOLLOW),
        (&settings.send_previous_stay, WM_SEND, PREVIOUS, STAY),
        (&settings.send_next_stay, WM_SEND, NEXT, STAY),
        (&settings.finder, WM_FINDER, 0, 0),
        (&settings.overview, WM_OVERVIEW, 0, 0),
        (&settings.pin, WM_PIN, 0, 0),
        (&settings.hints, WM_HINTS, 0, 0),
        (&settings.pause, WM_PAUSE, 0, 0),
    ];
    let digit_sets = [(settings.jump, WM_JUMP, STAY), (settings.send_to, WM_SEND_TO, FOLLOW), (settings.send_to_stay, WM_SEND_TO, STAY)];
    lists.iter().find(|(list, ..)| list.contains(&combo)).map(|&(_, message, direction, follow)| (message, direction, follow)).or_else(|| {
        let workspace = workspace_of_digit(combo.vk)?;
        digit_sets.iter().find(|(set, ..)| *set == Some(combo.mods)).map(|&(_, message, follow)| (message, workspace as isize, follow))
    })
}

fn is_the_rest_of_a_held_shortcut(vk: u16, up: bool) -> bool {
    match HELD_SHORTCUT_KEY.get() {
        Some(held) if held == vk => {
            if up {
                HELD_SHORTCUT_KEY.set(None);
            }
            true
        }
        Some(_) if !up => {
            HELD_SHORTCUT_KEY.set(None);
            false
        }
        _ => false,
    }
}

fn could_be_a_shortcut(vk: u16, settings: &settings::Settings) -> bool {
    workspace_of_digit(vk).is_some() || settings::LISTS_IN_HOOK_ORDER.iter().any(|list| settings.list(list).iter().any(|combo| combo.vk == vk))
}

fn acts_once_per_press(message: u32) -> bool {
    matches!(message, WM_SEND | WM_SEND_TO | WM_FINDER | WM_OVERVIEW | WM_PIN | WM_HINTS | WM_BACK | WM_PAUSE)
}

fn shortcut(vk: u16, up: bool, settings: &settings::Settings, windows: &impl WindowsCalls) -> bool {
    if is_the_rest_of_a_held_shortcut(vk, up) {
        return SWALLOW;
    }
    if !could_be_a_shortcut(vk, settings) {
        return PASS_ON;
    }
    let combo = Combo { mods: windows.modifiers_held(), vk };
    let Some((message, wparam, follow)) = decide(settings, combo) else {
        return PASS_ON;
    };
    if !des_k_takes(message, PAUSED.load(Ordering::Relaxed)) {
        return PASS_ON;
    }
    if !up {
        if acts_once_per_press(message) {
            HELD_SHORTCUT_KEY.set(Some(vk));
        }
        if releasing_opens_a_menu(combo.mods) {
            windows.type_keys(&TAP_UNASSIGNED_KEY);
        }
        windows.post_to_main(message, wparam as usize, follow);
    }
    SWALLOW
}

fn des_k_takes(message: u32, paused: bool) -> bool {
    !paused || message == WM_PAUSE
}

enum CopilotKeyHeard {
    AnotherKey,
    ItsOwn,
    ItsOwnSoType(Vec<(u16, bool)>),
}

impl CopilotKey {
    fn hear(&mut self, vk: u16, up: bool) -> CopilotKeyHeard {
        if self.pressing {
            return self.hear_while_pressing(vk, up);
        }
        self.track_left_win_and_shift(vk, up);
        if (vk, up) == (F23_FROM_THE_COPILOT_KEY, false) {
            return CopilotKeyHeard::ItsOwnSoType(self.turn_into_right_ctrl());
        }
        CopilotKeyHeard::AnotherKey
    }

    fn hear_while_pressing(&mut self, vk: u16, up: bool) -> CopilotKeyHeard {
        match (vk, up) {
            (F23_FROM_THE_COPILOT_KEY, false) => CopilotKeyHeard::ItsOwn,
            (F23_FROM_THE_COPILOT_KEY, true) => {
                self.f23_released = true;
                CopilotKeyHeard::ItsOwnSoType(vec![(VK_RCONTROL.0, true)])
            }
            (LEFT_WIN | LEFT_SHIFT, false) => CopilotKeyHeard::ItsOwn,
            (LEFT_SHIFT, true) if self.f23_released => CopilotKeyHeard::ItsOwn,
            (LEFT_WIN, true) if self.f23_released => {
                self.pressing = false;
                CopilotKeyHeard::ItsOwn
            }
            _ => CopilotKeyHeard::AnotherKey,
        }
    }

    fn track_left_win_and_shift(&mut self, vk: u16, up: bool) {
        match (vk, up) {
            (LEFT_WIN, false) => {
                self.win_down_before_last_win_press = self.win_down;
                self.win_down = true;
            }
            (LEFT_WIN, true) => self.win_down = false,
            (LEFT_SHIFT, false) => {
                self.shift_down_before_last_shift_press = self.shift_down;
                self.shift_down = true;
            }
            (LEFT_SHIFT, true) => self.shift_down = false,
            _ => {}
        }
    }

    fn turn_into_right_ctrl(&mut self) -> Vec<(u16, bool)> {
        let shift_came_from_copilot = !self.shift_down_before_last_shift_press;
        let win_came_from_copilot = !self.win_down_before_last_win_press;
        let mut keys = TAP_UNASSIGNED_KEY.to_vec();
        if shift_came_from_copilot {
            keys.push((LEFT_SHIFT, true));
            self.shift_down = false;
        }
        if win_came_from_copilot {
            keys.push((LEFT_WIN, true));
            self.win_down = false;
        }
        keys.push((VK_RCONTROL.0, false));
        KEYS_THE_RECORDER_OWNS.with_borrow_mut(|owned| {
            if shift_came_from_copilot {
                owned[LEFT_SHIFT as usize] = false;
            }
            if win_came_from_copilot {
                owned[LEFT_WIN as usize] = false;
            }
        });
        self.pressing = true;
        self.f23_released = false;
        keys
    }
}

fn handle_key(vk: u16, up: bool, settings: &settings::Settings, windows: &impl WindowsCalls) -> bool {
    if !settings.copilot_as_right_ctrl {
        return route(vk, up, settings, windows);
    }
    let mut copilot = COPILOT_KEY.get();
    let heard = copilot.hear(vk, up);
    COPILOT_KEY.set(copilot);
    match heard {
        CopilotKeyHeard::AnotherKey => route(vk, up, settings, windows),
        CopilotKeyHeard::ItsOwn => SWALLOW,
        CopilotKeyHeard::ItsOwnSoType(keys) => {
            windows.type_keys(&keys);
            SWALLOW
        }
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_key_event(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    HOOK_EVENTS_SINCE_CHECK.set(HOOK_EVENTS_SINCE_CHECK.get().wrapping_add(1));
    if code == HC_ACTION as i32 {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let up = matches!(wparam.0 as u32, WM_KEYUP | WM_SYSKEYUP);
        if event.dwExtraInfo != DES_K_INPUT_TAG {
            let swallowed = handle_key(event.vkCode as u16, up, &settings::get(), &RealWindows);
            probe_win_key_state(event.vkCode as u16, up, swallowed, event.time);
            if swallowed {
                return LRESULT(1);
            }
        }
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn probe_win_key_state(vk: u16, up: bool, swallowed: bool, time: u32) {
    if WIN_PROBE.get() != WinProbe::Watching {
        return;
    }
    if vk == VK_LWIN.0 || vk == VK_RWIN.0 {
        let win_down_let_through = !up && !swallowed;
        WIN_LET_THROUGH_AT.set(win_down_let_through.then_some(time));
    } else if !up && another_hook_took_win(WIN_LET_THROUGH_AT.get(), time, || is_down_now(VK_LWIN) || is_down_now(VK_RWIN)) {
        WIN_PROBE.set(WinProbe::FoundWinMissing);
    }
}

fn another_hook_took_win(win_let_through_at: Option<u32>, now: u32, windows_has_win: impl FnOnce() -> bool) -> bool {
    win_let_through_at.is_some_and(|at| now.wrapping_sub(at) < WIN_DOWN_TRUSTED_FOR_MS) && !windows_has_win()
}

fn windows_removed_the_hook(hook_events: u32, raw_keys: u32) -> bool {
    hook_events == 0 && raw_keys >= RAW_KEYS_THAT_PROVE_THE_HOOK_GONE
}

fn install_hook() -> windows::core::Result<HHOOK> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let module = unsafe { GetModuleHandleW(None) }?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key_event), Some(module.into()), 0) }
}

fn reinstall_the_hook() {
    if let Some(old) = HOOK.take() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
        unsafe {
            let _ = UnhookWindowsHookEx(old);
        }
    }
    match install_hook() {
        Ok(new) => {
            HOOK.set(Some(new));
            warn!("keyboard hook: Windows had removed it (it answered too slowly once), installed again");
        }
        Err(error) => error!("keyboard hook: Windows had removed it and it could not be installed again ({error}), trying again in {} s", CHECK_HOOK_EVERY_MS / 1000),
    }
}

fn check_the_hook() {
    if WIN_PROBE.get() == WinProbe::FoundWinMissing {
        WIN_PROBE.set(WinProbe::Logged);
        info!("keys: the hook heard Win held, Windows' key state did not (another app's keyboard hook?)");
    }
    if windows_removed_the_hook(HOOK_EVENTS_SINCE_CHECK.take(), RAW_KEYS_SINCE_CHECK.take()) {
        reinstall_the_hook();
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_watch_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_INPUT => RAW_KEYS_SINCE_CHECK.set(RAW_KEYS_SINCE_CHECK.get().wrapping_add(1)),
        WM_TIMER if wparam.0 == CHECK_HOOK_TIMER => {
            check_the_hook();
            return LRESULT(0);
        }
        _ => {}
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn start_watching_the_hook() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else { return };
    let class = WNDCLASSW { lpfnWndProc: Some(on_watch_message), hInstance: module.into(), lpszClassName: WATCH_CLASS, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&class) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let created = unsafe { CreateWindowExW(Default::default(), WATCH_CLASS, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None) };
    let window = match created {
        Ok(window) => window,
        Err(error) => return warn!("keyboard hook: no watch window, a hook Windows removes stays gone: {error}"),
    };
    WATCH_WINDOW.set(Some(window));
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    count_raw_keys(!is_des_k_window(unsafe { GetForegroundWindow() }));
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let foreground_hook = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_foreground), 0, 0, WINEVENT_OUTOFCONTEXT) };
    if foreground_hook.is_invalid() {
        warn!("keyboard hook: no foreground hook, so Win+Tab over des-k's own windows goes to Windows");
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(window), CHECK_HOOK_TIMER, CHECK_HOOK_EVERY_MS, None) };
}

fn is_des_k_window(window: HWND) -> bool {
    let mut process_id = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    process_id == unsafe { GetCurrentProcessId() }
}

fn count_raw_keys(on: bool) {
    let Some(window) = WATCH_WINDOW.get() else { return };
    if RAW_KEYS_ON.get() == on {
        return;
    }
    let device = if on {
        RAWINPUTDEVICE { usUsagePage: GENERIC_DESKTOP_PAGE, usUsage: KEYBOARD_USAGE, dwFlags: RIDEV_INPUTSINK, hwndTarget: window }
    } else {
        RAWINPUTDEVICE { usUsagePage: GENERIC_DESKTOP_PAGE, usUsage: KEYBOARD_USAGE, dwFlags: RIDEV_REMOVE, hwndTarget: HWND::default() }
    };
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    match unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) } {
        Ok(()) => RAW_KEYS_ON.set(on),
        Err(error) if on => warn!("keyboard hook: no raw input, a hook Windows removes stays gone: {error}"),
        Err(error) => warn!("keyboard hook: raw input stays on, so des-k's own windows let Win+Tab through: {error}"),
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    count_raw_keys(!is_des_k_window(window));
}

pub fn dispatch_this_threads_messages() {
    let mut message = MSG::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { DispatchMessageW(&message) };
    }
}

pub fn spawn(main_thread: u32) {
    MAIN_THREAD.store(main_thread, Ordering::Relaxed);
    let hear_every_key = || {
        HOOK.set(Some(install_hook().expect("keyboard hook")));
        start_watching_the_hook();
        dispatch_this_threads_messages();
    };
    std::thread::Builder::new().name("keyboard".into()).spawn(hear_every_key).expect("keyboard thread");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn combo(mods: u8, vk: u16) -> Combo {
        Combo { mods, vk }
    }

    static ONE_TEST_AT_A_TIME_MAY_RECORD: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn hold_recording() -> std::sync::MutexGuard<'static, ()> {
        ONE_TEST_AT_A_TIME_MAY_RECORD.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    struct WindowsThatDeliversAKeyWhileDesKTypes {
        settings: Settings,
        modifiers: u8,
        arrives_while_typing: Cell<Option<(u16, bool)>>,
        answer_to_the_key_that_arrived: Cell<Option<bool>>,
        typed: RefCell<Vec<(u16, bool)>>,
        told_main: RefCell<Vec<(u32, usize, isize)>>,
    }

    impl WindowsThatDeliversAKeyWhileDesKTypes {
        fn new(copilot_as_right_ctrl: bool, modifiers: u8) -> Self {
            Self {
                settings: Settings { copilot_as_right_ctrl, ..Settings::default() },
                modifiers,
                arrives_while_typing: Cell::new(None),
                answer_to_the_key_that_arrived: Cell::new(None),
                typed: RefCell::default(),
                told_main: RefCell::default(),
            }
        }

        fn key(&self, vk: u16, up: bool) -> bool {
            handle_key(vk, up, &self.settings, self)
        }

        fn key_with_another_arriving(&self, vk: u16, up: bool, arriving: (u16, bool)) -> (bool, Option<bool>) {
            self.arrives_while_typing.set(Some(arriving));
            let answer = self.key(vk, up);
            (answer, self.answer_to_the_key_that_arrived.take())
        }
    }

    impl WindowsCalls for WindowsThatDeliversAKeyWhileDesKTypes {
        fn modifiers_held(&self) -> u8 {
            self.modifiers
        }

        fn type_keys(&self, keys: &[(u16, bool)]) {
            self.typed.borrow_mut().extend_from_slice(keys);
            if let Some((vk, up)) = self.arrives_while_typing.take() {
                self.answer_to_the_key_that_arrived.set(Some(self.key(vk, up)));
            }
        }

        fn post_to_main(&self, message: u32, wparam: usize, lparam: isize) {
            self.told_main.borrow_mut().push((message, wparam, lparam));
        }
    }

    fn on_a_new_hook_thread(scenario: impl FnOnce() + Send) {
        let ran = std::thread::scope(|scope| scope.spawn(scenario).join());
        if let Err(panic) = ran {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn a_second_press_while_des_k_types_its_own_key_switches_too_so_stepping_fast_never_ends_des_k() {
        let _recording = hold_recording();
        on_a_new_hook_thread(|| {
            let windows = WindowsThatDeliversAKeyWhileDesKTypes::new(true, WIN | CTRL);
            assert_eq!(windows.key_with_another_arriving(VK_LEFT.0, false, (VK_LEFT.0, false)), (SWALLOW, Some(SWALLOW)));
            let one_step_back = (WM_APP, PREVIOUS as usize, 0);
            assert_eq!(*windows.told_main.borrow(), [one_step_back, one_step_back]);
        });
    }

    #[test]
    fn a_shortcut_let_go_while_des_k_types_its_own_key_works_on_the_next_press() {
        let _recording = hold_recording();
        on_a_new_hook_thread(|| {
            let windows = WindowsThatDeliversAKeyWhileDesKTypes::new(false, WIN | CTRL);
            let pin_key = b'U' as u16;
            assert_eq!(windows.key_with_another_arriving(pin_key, false, (pin_key, true)), (SWALLOW, Some(SWALLOW)));
            assert_eq!(windows.key(pin_key, false), SWALLOW);
            assert_eq!(*windows.told_main.borrow(), [(WM_PIN, 0, 0), (WM_PIN, 0, 0)]);
        });
    }

    #[test]
    fn the_copilot_keys_own_win_and_shift_stay_swallowed_when_they_arrive_while_des_k_types_right_ctrl() {
        let _recording = hold_recording();
        on_a_new_hook_thread(|| {
            let windows = WindowsThatDeliversAKeyWhileDesKTypes::new(true, 0);
            assert_eq!((windows.key(LEFT_WIN, false), windows.key(LEFT_SHIFT, false)), (PASS_ON, PASS_ON));
            assert_eq!(windows.key_with_another_arriving(F23_FROM_THE_COPILOT_KEY, false, (LEFT_WIN, false)), (SWALLOW, Some(SWALLOW)));
            assert_eq!(windows.key_with_another_arriving(F23_FROM_THE_COPILOT_KEY, true, (LEFT_SHIFT, true)), (SWALLOW, Some(SWALLOW)));
            assert_eq!(windows.key(LEFT_WIN, true), SWALLOW);
            let right_ctrl = VK_RCONTROL.0;
            let turned_into_right_ctrl = [(UNASSIGNED_KEY, false), (UNASSIGNED_KEY, true), (LEFT_SHIFT, true), (LEFT_WIN, true), (right_ctrl, false), (right_ctrl, true)];
            assert_eq!(*windows.typed.borrow(), turned_into_right_ctrl);
            assert_eq!(windows.key(LEFT_WIN, false), PASS_ON, "the next Win is yours again");
        });
    }

    #[test]
    fn a_key_pressed_while_recording_starts_with_win_still_held_is_recorded_though_des_k_types_its_own_key() {
        let _recording = hold_recording();
        RECORDING.store(true, Ordering::Relaxed);
        let ran = std::panic::catch_unwind(|| {
            on_a_new_hook_thread(|| {
                let windows = WindowsThatDeliversAKeyWhileDesKTypes::new(false, 0);
                let recorded = b'K' as u16;
                assert_eq!(windows.key_with_another_arriving(LEFT_WIN, true, (recorded, false)), (PASS_ON, Some(SWALLOW)));
                assert_eq!(*windows.told_main.borrow(), [(WM_RECORDED, recorded as usize, 0)]);
            });
        });
        RECORDING.store(false, Ordering::Relaxed);
        if let Err(panic) = ran {
            std::panic::resume_unwind(panic);
        }
    }

    #[test]
    fn the_default_keys_do_what_the_readme_says_so_no_key_moves_the_wrong_thing() {
        let settings = Settings::default();
        assert_eq!(decide(&settings, combo(WIN | CTRL, VK_LEFT.0)), Some((WM_APP, PREVIOUS, 0)));
        assert_eq!(decide(&settings, combo(WIN | CTRL | SHIFT, VK_RIGHT.0)), Some((WM_SEND, NEXT, FOLLOW)));
        assert_eq!(decide(&settings, combo(WIN | CTRL | ALT, VK_LEFT.0)), Some((WM_SEND, PREVIOUS, STAY)));
        assert_eq!(decide(&settings, combo(WIN, b'3' as u16)), Some((WM_JUMP, 2, STAY)));
        assert_eq!(decide(&settings, combo(WIN | SHIFT, VK_NUMPAD9.0)), Some((WM_SEND_TO, 8, FOLLOW)));
        assert_eq!(decide(&settings, combo(WIN | CTRL, b'1' as u16)), Some((WM_SEND_TO, 0, STAY)));
        assert_eq!(decide(&settings, combo(WIN | CTRL, b'U' as u16)), Some((WM_PIN, 0, 0)));
        assert_eq!(decide(&settings, combo(WIN, VK_BACK.0)), Some((WM_BACK, 0, 0)));
    }

    #[test]
    fn only_win_backspace_goes_back_so_ctrl_backspace_still_deletes_a_word_and_the_quick_skip_keeps_backspace() {
        let settings = Settings::default();
        assert_eq!(decide(&settings, combo(CTRL, VK_BACK.0)), None);
        assert_eq!(decide(&settings, combo(WIN | SHIFT, VK_BACK.0)), None);
        assert!(could_be_a_shortcut(VK_BACK.0, &settings));
    }

    #[test]
    fn combos_des_k_does_not_own_reach_windows_since_an_extra_modifier_is_another_shortcut_and_0_no_workspace() {
        let settings = Settings::default();
        assert_eq!(decide(&settings, combo(WIN | CTRL | SHIFT | ALT, VK_LEFT.0)), None);
        assert_eq!(decide(&settings, combo(CTRL, VK_LEFT.0)), None);
        assert_eq!(decide(&settings, combo(WIN, b'0' as u16)), None);
        assert_eq!(decide(&settings, combo(WIN | ALT, b'1' as u16)), None, "no digit set has Win+Alt");
    }

    #[test]
    fn a_list_on_one_of_a_digit_sets_digits_keeps_that_digit_as_the_settings_page_says() {
        let settings = Settings { finder: vec![combo(WIN, b'2' as u16)], ..Settings::default() };
        assert_eq!(decide(&settings, combo(WIN, b'2' as u16)), Some((WM_FINDER, 0, 0)));
        assert_eq!(decide(&settings, combo(WIN, b'3' as u16)), Some((WM_JUMP, 2, STAY)));
    }

    #[test]
    fn the_hints_key_takes_nothing_from_windows_until_you_set_it() {
        assert_eq!(decide(&Settings::default(), combo(WIN | CTRL, b'H' as u16)), None);
        let settings = Settings { hints: vec![combo(WIN | CTRL, b'H' as u16)], ..Settings::default() };
        assert_eq!(decide(&settings, combo(WIN | CTRL, b'H' as u16)), Some((WM_HINTS, 0, 0)));
    }

    #[test]
    fn the_pause_key_is_des_ks_once_set_and_the_only_one_taken_while_paused_so_it_can_resume() {
        assert_eq!(decide(&Settings::default(), combo(WIN | CTRL, b'P' as u16)), None);
        let settings = Settings { pause: vec![combo(WIN | CTRL, b'P' as u16)], ..Settings::default() };
        assert_eq!(decide(&settings, combo(WIN | CTRL, b'P' as u16)), Some((WM_PAUSE, 0, 0)));
        assert!(des_k_takes(WM_PAUSE, true), "it resumes");
        for message in [WM_APP, WM_SEND, WM_JUMP, WM_SEND_TO, WM_FINDER, WM_OVERVIEW, WM_PIN, WM_HINTS, WM_BACK] {
            assert!(!des_k_takes(message, true), "{message:#x} reaches Windows while paused");
            assert!(des_k_takes(message, false), "{message:#x} is des-k's while running");
        }
    }

    #[test]
    fn only_the_window_recording_can_stop_it_so_a_key_never_lands_in_the_other_window() {
        let _recording = hold_recording();
        let (page, hints) = (HWND(3 as *mut _), HWND(4 as *mut _));
        record(page, true);
        record(hints, true);
        assert_eq!(recording_window(), Some(hints));
        record(page, false);
        assert_eq!((recording_window(), RECORDING.load(Ordering::Relaxed)), (Some(hints), true));
        record(hints, false);
        assert_eq!((recording_window(), RECORDING.load(Ordering::Relaxed)), (None, false));
    }

    #[test]
    fn only_keys_the_hook_never_heard_mean_windows_removed_it_so_a_quiet_keyboard_never_reinstalls_it() {
        assert!(windows_removed_the_hook(0, 3));
        assert!(!windows_removed_the_hook(0, 0), "nobody typed");
        assert!(!windows_removed_the_hook(0, 2), "a key or two can fall between two checks");
        assert!(!windows_removed_the_hook(1, 40), "the hook heard some");
    }

    #[test]
    fn the_probe_flags_only_a_recent_win_windows_lost_never_an_old_one_whose_up_went_unheard() {
        assert!(another_hook_took_win(Some(1_000), 1_200, || false));
        assert!(!another_hook_took_win(Some(1_000), 1_200, || true), "Windows has it too");
        assert!(!another_hook_took_win(None, 1_200, || false), "no Win heard");
        assert!(!another_hook_took_win(Some(1_000), 1_000 + WIN_DOWN_TRUSTED_FOR_MS, || false), "too old to trust");
        assert!(another_hook_took_win(Some(u32::MAX - 100), 100, || false), "the tick count wrapped");
    }

    #[test]
    fn a_digit_set_turned_off_gives_its_digits_back_to_windows() {
        let settings = Settings { jump: None, ..Settings::default() };
        assert_eq!(decide(&settings, combo(WIN, b'1' as u16)), None);
    }
}
