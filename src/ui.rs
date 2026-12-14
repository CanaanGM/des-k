use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::thread::LocalKey;
use windows::Win32::{
    Foundation::{COLORREF, ERROR_SUCCESS, HWND, LPARAM, POINT, SIZE, WPARAM},
    Graphics::{
        Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
            DwmSetWindowAttribute,
        },
        Gdi::*,
        GdiPlus as gp,
    },
    System::{
        LibraryLoader::GetModuleHandleW,
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegGetValueW},
        Threading::GetCurrentThreadId,
    },
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        WindowsAndMessaging::*,
    },
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::settings::Accent;

pub(crate) mod canvas;
pub(crate) mod color;
pub(crate) mod fonts;

use color::{contrast, cref, hue, mix};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Theme {
    pub(crate) dark: bool,
    pub(crate) hc: bool,
    pub(crate) b: LookB,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LookB {
    pub(crate) bg: u32,
    pub(crate) card: u32,
    pub(crate) line: u32,
    pub(crate) tx: u32,
    pub(crate) tx2: u32,
    pub(crate) tx3: u32,
    pub(crate) acc: u32,
    pub(crate) on_acc: u32,
    pub(crate) acc_a: u32,
    pub(crate) acc_b: u32,
    pub(crate) on_acc_b: u32,
    pub(crate) track: u32,
    pub(crate) hi: u32,
    pub(crate) warn: u32,
    pub(crate) good: u32,
    pub(crate) band: u32,
    pub(crate) key: u32,
    pub(crate) key_edge: u32,
    pub(crate) popup_edge: u32,
    pub(crate) bar_unlit: u32,
    pub(crate) ws: [u32; 9],
    pub(crate) on_ws: [u32; 9],
    pub(crate) marks_on_ws: [u32; 9],
    pub(crate) ws_edge: f32,
    pub(crate) bar_edge: f32,
    pub(crate) popup_opacity: f32,
    pub(crate) held: u32,
    pub(crate) logo: [u32; 4],
    pub(crate) bezel: u32,
    pub(crate) stand: u32,
    pub(crate) link: u32,
    pub(crate) grid: u32,
    pub(crate) hint: u32,
}

const LOGO: [u32; 4] = [0xB93C87, 0xE53935, 0x8E3FD9, 0xB93C87];

pub(crate) const WS: [u32; 9] = [0x79A4F3, 0xDDB43C, 0x36BE9C, 0xBB8DE3, 0xE68A4E, 0x27B5DC, 0xDF80B8, 0xB99F88, 0xF97676];

const ACC_A: u32 = 0x413FD9;
const ACC_B: u32 = 0xD93FD7;
const ON_ACC_B: u32 = 0x14141A;
const ON_WS: [u32; 9] = [0x14141A; 9];

const B_LIGHT: LookB = LookB {
    bg: 0xF3F3F3,
    card: 0xFFFFFF,
    line: 0xE3E3E3,
    tx: 0x1A1A1A,
    tx2: 0x5C5C5C,
    tx3: 0x7A7A7A,
    acc: 0x8E3FD9,
    on_acc: 0xFFFFFF,
    acc_a: ACC_A,
    acc_b: ACC_B,
    on_acc_b: ON_ACC_B,
    track: 0xF0F0F0,
    hi: 0xFFFFFF,
    warn: 0x9D5D00,
    good: 0x0F7B0F,
    band: 0xEBEBEB,
    key: 0xFFFFFF,
    key_edge: 0xD1D1D1,
    popup_edge: 0xE6E6E6,
    bar_unlit: 0x949494,
    ws: WS,
    on_ws: ON_WS,
    marks_on_ws: [0xFFFFFF; 9],
    ws_edge: 0.10,
    bar_edge: 0.30,
    popup_opacity: 0.92,
    held: 0xF1E8FA,
    logo: LOGO,
    bezel: 0x3A3A3A,
    stand: 0xC8C8C8,
    link: 0x8E3FD9,
    grid: 0xD0D0D0,
    hint: 0x767676,
};

const B_DARK: LookB = LookB {
    bg: 0x202020,
    card: 0x2B2B2B,
    line: 0x3A3A3A,
    tx: 0xF5F5F5,
    tx2: 0xC5C5C5,
    tx3: 0x9A9A9A,
    acc: 0x8E3FD9,
    on_acc: 0xFFFFFF,
    acc_a: ACC_A,
    acc_b: ACC_B,
    on_acc_b: ON_ACC_B,
    track: 0x232323,
    hi: 0x3F3F3F,
    warn: 0xFCE100,
    good: 0x6CCB5F,
    band: 0x1B1B1B,
    key: 0x353535,
    key_edge: 0x4C4C4C,
    popup_edge: 0x404040,
    bar_unlit: 0x9A9A9A,
    ws: WS,
    on_ws: ON_WS,
    marks_on_ws: [0xFFFFFF; 9],
    ws_edge: 0.0,
    bar_edge: 0.0,
    popup_opacity: 0.92,
    held: 0x3F2F4E,
    logo: LOGO,
    bezel: 0x0A0A0A,
    stand: 0x454545,
    link: 0xB27CE5,
    grid: 0x4A4A4A,
    hint: 0x9E9E9E,
};

pub(crate) const DARK: Theme = Theme {
    dark: true,
    hc: false,
    b: B_DARK,
};

pub(crate) const LIGHT: Theme = Theme {
    dark: false,
    hc: false,
    b: B_LIGHT,
};

pub(crate) fn high_contrast(system_colors: [u32; 5]) -> Theme {
    let [bg, fg, hl, hl_fg, gray] = system_colors;
    let light = (bg >> 16 & 0xFF) + (bg >> 8 & 0xFF) + (bg & 0xFF) > 3 * 128;
    Theme {
        dark: !light,
        hc: true,
        b: LookB {
            bg,
            card: bg,
            line: fg,
            tx: fg,
            tx2: fg,
            tx3: gray,
            acc: hl,
            on_acc: hl_fg,
            acc_a: hl,
            acc_b: hl,
            on_acc_b: hl_fg,
            track: bg,
            hi: hl,
            warn: fg,
            good: fg,
            band: bg,
            key: bg,
            key_edge: fg,
            popup_edge: fg,
            bar_unlit: fg,
            ws: [hl; 9],
            on_ws: [hl_fg; 9],
            marks_on_ws: [hl_fg; 9],
            ws_edge: 0.0,
            bar_edge: 0.0,
            popup_opacity: 1.0,
            held: hl_fg,
            logo: [fg; 4],
            bezel: fg,
            stand: fg,
            link: hl,
            grid: fg,
            hint: gray,
        },
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Look {
    pub(crate) apps_light: bool,
    pub(crate) system_light: bool,
    pub(crate) transparency: bool,
    pub(crate) hc: Option<[u32; 5]>,
    pub(crate) accent: Option<[u32; ACCENT_SHADES]>,
}

const ACCENT_SHADES: usize = 8;
const BYTES_PER_SHADE: usize = 4;
const LIGHT2: usize = 1;
const DARK1: usize = 4;

thread_local! {
    static LOOK: Cell<Option<Look>> = const { Cell::new(None) };
    static PALETTE_WAS_UNREADABLE: Cell<bool> = const { Cell::new(false) };
}

fn palette_of(bytes: &[u8]) -> Option<[u32; ACCENT_SHADES]> {
    (bytes.len() == ACCENT_SHADES * BYTES_PER_SHADE).then(|| {
        std::array::from_fn(|i| {
            let shade = &bytes[BYTES_PER_SHADE * i..];
            u32::from(shade[0]) << 16 | u32::from(shade[1]) << 8 | u32::from(shade[2])
        })
    })
}

fn read_palette_or(last: Option<[u32; ACCENT_SHADES]>) -> Option<[u32; ACCENT_SHADES]> {
    let mut buffer = [0u8; ACCENT_SHADES * BYTES_PER_SHADE];
    let mut size = buffer.len() as u32;
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent");
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)) };
    let read = if result == ERROR_SUCCESS { palette_of(&buffer[..(size as usize).min(buffer.len())]) } else { None };
    if read.is_none() != PALETTE_WAS_UNREADABLE.get() {
        PALETTE_WAS_UNREADABLE.set(read.is_none());
        match read {
            None => warn!("ui: can't read Windows' accent color ({result:?}), keeping the last one"),
            Some(_) => info!("ui: Windows' accent color can be read again"),
        }
    }
    read.or(last)
}

fn personalize_dword(name: PCWSTR, default: u32) -> u32 {
    let (mut value, mut size) = (default, 4u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast()), Some(&mut size)) };
    if result == ERROR_SUCCESS { value } else { default }
}

pub(crate) fn system_color_rgb(index: SYS_COLOR_INDEX) -> u32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let bgr = unsafe { GetSysColor(index) };
    (bgr & 0xFF) << 16 | (bgr & 0xFF00) | (bgr >> 16 & 0xFF)
}

fn high_contrast_colors() -> Option<[u32; 5]> {
    let mut high_contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, high_contrast.cbSize, Some((&mut high_contrast as *mut HIGHCONTRASTW).cast()), Default::default()) };
    let on = read.is_ok() && high_contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0;
    on.then(|| [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_GRAYTEXT].map(system_color_rgb))
}

fn read_look() -> Look {
    Look {
        apps_light: personalize_dword(w!("AppsUseLightTheme"), 1) != 0,
        system_light: personalize_dword(w!("SystemUsesLightTheme"), 0) != 0,
        transparency: personalize_dword(w!("EnableTransparency"), 1) != 0,
        hc: high_contrast_colors(),
        accent: read_palette_or(LOOK.get().and_then(|look| look.accent)),
    }
}

pub(crate) fn look() -> Look {
    LOOK.get().unwrap_or_else(|| {
        let look = read_look();
        LOOK.set(Some(look));
        look
    })
}

pub(crate) fn refresh() -> bool {
    let look = read_look();
    LOOK.replace(Some(look)) != Some(look)
}

pub(crate) fn repaint_all() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn ask_to_repaint(window: HWND, _: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe { let _ = PostMessageW(Some(window), WM_SYSCOLORCHANGE, WPARAM(0), LPARAM(0)); }
        BOOL(1)
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { let _ = EnumThreadWindows(GetCurrentThreadId(), Some(ask_to_repaint), LPARAM(0)); }
}

fn theme_of(light: bool, look: Look) -> Theme {
    let settings = crate::settings::get();
    resolve(light, look, settings.accent, settings.ws_colors)
}

const MIN_TEXT_CONTRAST: f32 = 4.5;

fn readable_link(accent: u32, card: u32, light: bool) -> u32 {
    let start = if light { accent } else { mix(accent, 0xFFFFFF, 0.28) };
    let toward = if light { 0x000000 } else { 0xFFFFFF };
    (0..=20).map(|step| mix(start, toward, step as f32 * 0.05)).find(|&c| contrast(c, card) >= MIN_TEXT_CONTRAST).unwrap_or(toward)
}

fn window_marks_on(ws: u32) -> u32 {
    if contrast(0xFFFFFF, ws) >= 1.6 { 0xFFFFFF } else { mix(ws, 0x14141A, 0.55) }
}

fn resolve(light: bool, look: Look, accent: Accent, ws: [Option<u32>; 9]) -> Theme {
    let mut t = match look.hc {
        Some(system_colors) => return high_contrast(system_colors),
        None if light => LIGHT,
        None => DARK,
    };
    if !look.transparency {
        t.b.popup_opacity = 1.0;
    }
    let b = &mut t.b;
    b.acc = match accent {
        Accent::Rgb(c) => c,
        Accent::Windows => look.accent.map_or(b.acc, |shades| shades[if light { DARK1 } else { LIGHT2 }]),
    };
    (b.acc_a, b.acc_b) = (hue(b.acc, -30.0), hue(b.acc, 30.0));
    (b.on_acc, b.on_acc_b) = (ink(b.acc), ink(b.acc_b));
    b.link = readable_link(b.acc, b.card, light);
    b.held = mix(b.card, b.acc, if light { 0.12 } else { 0.20 });
    for i in 0..9 {
        b.ws[i] = ws[i].unwrap_or(WS[i]);
        b.on_ws[i] = ink(b.ws[i]);
        b.marks_on_ws[i] = window_marks_on(b.ws[i]);
    }
    t
}

pub(crate) const PRESETS: [u32; 12] = [0x79A4F3, 0xDDB43C, 0x36BE9C, 0xBB8DE3, 0xE68A4E, 0x27B5DC, 0xDF80B8, 0xB99F88, 0xF97676, 0x8E3FD9, 0x92BF4F, 0x92A7BD];

pub(crate) fn theme_preview(light: bool, look: Look, ws: Option<usize>, color: u32) -> Theme {
    let settings = crate::settings::get();
    let (mut accent, mut colors) = (settings.accent, settings.ws_colors);
    match ws {
        Some(i) => colors[i] = Some(color),
        None => accent = Accent::Rgb(color),
    }
    resolve(light, look, accent, colors)
}

pub(crate) fn ink(bg: u32) -> u32 {
    const DARK_INK: u32 = 0x14141A;
    if contrast(DARK_INK, bg) >= contrast(0xFFFFFF, bg) { DARK_INK } else { 0xFFFFFF }
}

pub(crate) fn theme() -> Theme {
    let look = look();
    theme_of(look.apps_light, look)
}

pub(crate) fn system_theme() -> Theme {
    let look = look();
    theme_of(look.system_light, look)
}

pub(crate) fn motion_ms(base: u32) -> u32 {
    if crate::settings::get().fastest { 0 } else { base }
}

pub(crate) fn transitions(window: HWND, popup: bool) {
    let off = BOOL((popup || crate::settings::get().fastest) as i32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &off as *const BOOL as _, size_of::<BOOL>() as u32); }
}

pub(crate) fn work_area_under_the_mouse() -> windows::Win32::Foundation::RECT {
    let (monitor, _) = crate::ws::switch::under_mouse();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
    info.rcWork
}

pub(crate) fn transitions_all() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn follow_fastest_unless_popup(window: HWND, _: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let ex_style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
        if ex_style & WS_EX_TOOLWINDOW.0 == 0 {
            transitions(window, false);
        }
        BOOL(1)
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { let _ = EnumThreadWindows(GetCurrentThreadId(), Some(follow_fastest_unless_popup), LPARAM(0)); }
}

pub(crate) fn popup(class: PCWSTR, proc: WNDPROC, ex: WINDOW_EX_STYLE, layered: bool) -> Option<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let instance = unsafe { GetModuleHandleW(None) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
    let class_info = WNDCLASSW { lpfnWndProc: proc, hInstance: instance.into(), lpszClassName: class, hCursor: arrow, ..Default::default() };
    let ex = ex | WS_EX_TOOLWINDOW | if layered { WS_EX_LAYERED } else { WINDOW_EX_STYLE(0) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let window = unsafe {
        RegisterClassW(&class_info);
        CreateWindowExW(ex, class, w!(""), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    }
    .ok()?;
    let round = DWMWCP_ROUND;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, size_of_val(&round) as u32); }
    transitions(window, true);
    Some(window)
}

pub(crate) fn border(window: HWND, color: u32) {
    let color = cref(color);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = DwmSetWindowAttribute(window, DWMWA_BORDER_COLOR, &color as *const COLORREF as _, size_of::<COLORREF>() as u32); }
}

pub(crate) fn dark_title(window: HWND, t: &Theme) {
    let on = BOOL(t.dark as i32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const BOOL as _, size_of::<BOOL>() as u32); }
}

pub(crate) fn get<T: 'static, R>(key: &'static LocalKey<RefCell<Option<T>>>, who: &str, f: impl FnOnce(&T) -> R) -> Option<R> {
    key.with(|cell| match cell.try_borrow() {
        Ok(state) => state.as_ref().map(f),
        Err(_) => {
            warn!("{who}: skipped, the window's state is already borrowed (a message came back in)");
            None
        }
    })
}

pub(crate) fn set<T: 'static, R>(key: &'static LocalKey<RefCell<Option<T>>>, who: &str, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    key.with(|cell| match cell.try_borrow_mut() {
        Ok(mut state) => state.as_mut().map(f),
        Err(_) => {
            warn!("{who}: skipped, the window's state is already borrowed (a message came back in)");
            None
        }
    })
}

#[cfg(test)]
pub(crate) mod tests;
