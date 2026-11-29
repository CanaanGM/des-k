use super::*;
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QUERY_DISPLAY_CONFIG_FLAGS, QueryDisplayConfig,
};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, MONITOR_FROM_FLAGS, MonitorFromPoint, MonitorFromRect, MonitorFromWindow};
use windows::Win32::System::Com::{CLSCTX, CoCreateInstance};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MONITOR_DPI_TYPE};

pub(super) fn is_window(window: Option<HWND>) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindow(window) }
}

pub(super) fn is_iconic(window: HWND) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsIconic(window) }
}

pub(super) fn is_zoomed(window: HWND) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsZoomed(window) }
}

pub(super) fn is_window_visible(window: HWND) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindowVisible(window) }
}

pub(super) fn is_hung_app_window(window: HWND) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsHungAppWindow(window) }
}

pub(super) fn get_ancestor(window: HWND, flags: GET_ANCESTOR_FLAGS) -> HWND {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { GetAncestor(window, flags) }
}

pub(super) fn get_window(window: HWND, cmd: GET_WINDOW_CMD) -> windows::core::Result<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { GetWindow(window, cmd) }
}

pub(super) fn get_shell_window() -> HWND {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetShellWindow() }
}

pub(super) fn get_window_long_ptr(window: HWND, index: WINDOW_LONG_PTR_INDEX) -> isize {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { GetWindowLongPtrW(window, index) }
}

pub(super) fn get_window_thread_process_id(window: HWND, pid: Option<&mut u32>) -> u32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowThreadProcessId(window, pid.map(|p| p as *mut u32)) }
}

pub(super) fn get_window_text(window: HWND, text: &mut [u16]) -> i32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowTextW(window, text) }
}

pub(super) fn get_window_text_length(window: HWND) -> i32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { GetWindowTextLengthW(window) }
}

pub(super) fn get_class_name(window: HWND, text: &mut [u16]) -> i32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetClassNameW(window, text) }
}

pub(super) fn get_window_rect(window: HWND, rect: &mut RECT) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowRect(window, rect) }
}

pub(super) fn get_window_placement(window: HWND, placement: &mut WINDOWPLACEMENT) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowPlacement(window, placement) }
}

pub(super) fn set_window_placement(window: HWND, placement: &WINDOWPLACEMENT) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { SetWindowPlacement(window, placement) }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn set_window_pos(window: HWND, after: Option<HWND>, x: i32, y: i32, width: i32, height: i32, flags: SET_WINDOW_POS_FLAGS) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetWindowPos(window, after, x, y, width, height, flags) }
}

pub(super) fn show_window(window: HWND, cmd: SHOW_WINDOW_CMD) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { ShowWindow(window, cmd) }
}

pub(super) fn dwm_get_window_attribute(window: HWND, attr: DWMWINDOWATTRIBUTE, value: &mut u32) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { DwmGetWindowAttribute(window, attr, value as *mut u32 as *mut _, size_of::<u32>() as u32) }
}

pub(super) fn enum_windows() -> Vec<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn push(hwnd: HWND, out: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
        BOOL(1)
    }
    let mut all = Vec::new();
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { let _ = EnumWindows(Some(push), LPARAM(&mut all as *mut _ as isize)); }
    all
}

pub(super) fn get_foreground_window() -> HWND {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetForegroundWindow() }
}

pub(super) fn set_foreground_window(window: HWND) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { SetForegroundWindow(window) }
}

pub(super) fn monitor_from_window(window: HWND, flags: MONITOR_FROM_FLAGS) -> HMONITOR {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { MonitorFromWindow(window, flags) }
}

pub(super) fn monitor_from_point(point: POINT, flags: MONITOR_FROM_FLAGS) -> HMONITOR {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { MonitorFromPoint(point, flags) }
}

pub(super) fn monitor_from_rect(rect: &RECT, flags: MONITOR_FROM_FLAGS) -> HMONITOR {
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { MonitorFromRect(rect, flags) }
}

pub(super) fn get_monitor_info(hmonitor: HMONITOR, info: &mut MONITORINFO) -> BOOL {
    info.cbSize = size_of::<MONITORINFO>() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetMonitorInfoW(hmonitor, info) }
}

pub(super) fn get_monitor_info_ex(hmonitor: HMONITOR, info: &mut MONITORINFOEXW) -> BOOL {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetMonitorInfoW(hmonitor, info as *mut MONITORINFOEXW as *mut MONITORINFO) }
}

pub(super) fn enum_display_monitors() -> Vec<(HMONITOR, RECT)> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn push(hmonitor: HMONITOR, _: HDC, rect: *mut RECT, out: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { (*(out.0 as *mut Vec<(HMONITOR, RECT)>)).push((hmonitor, *rect)) };
        BOOL(1)
    }
    let mut all = Vec::new();
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(push), LPARAM(&mut all as *mut _ as isize)); }
    all
}

pub(super) fn get_cursor_pos(point: &mut POINT) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetCursorPos(point) }
}

pub(super) fn get_dpi_for_monitor(hmonitor: HMONITOR, kind: MONITOR_DPI_TYPE, dpi_x: &mut u32, dpi_y: &mut u32) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetDpiForMonitor(hmonitor, kind, dpi_x, dpi_y) }
}

pub(super) fn get_display_config_buffer_sizes(flags: QUERY_DISPLAY_CONFIG_FLAGS, path_count: &mut u32, mode_count: &mut u32) -> WIN32_ERROR {
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetDisplayConfigBufferSizes(flags, path_count, mode_count) }
}

pub(super) fn query_display_config(
    flags: QUERY_DISPLAY_CONFIG_FLAGS,
    path_count: &mut u32,
    paths: &mut [DISPLAYCONFIG_PATH_INFO],
    mode_count: &mut u32,
    modes: &mut [DISPLAYCONFIG_MODE_INFO],
) -> WIN32_ERROR {
    *path_count = (*path_count).min(paths.len() as u32);
    *mode_count = (*mode_count).min(modes.len() as u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { QueryDisplayConfig(flags, path_count, paths.as_mut_ptr(), mode_count, modes.as_mut_ptr(), None) }
}

pub(super) fn display_config_get_source_name(name: &mut DISPLAYCONFIG_SOURCE_DEVICE_NAME) -> i32 {
    name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
    name.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { DisplayConfigGetDeviceInfo(&mut name.header) }
}

pub(super) fn display_config_get_target_name(name: &mut DISPLAYCONFIG_TARGET_DEVICE_NAME) -> i32 {
    name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    name.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { DisplayConfigGetDeviceInfo(&mut name.header) }
}

pub(super) fn co_create_instance<T: windows::core::Interface>(clsid: &windows::core::GUID, ctx: CLSCTX) -> windows::core::Result<T> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { CoCreateInstance(clsid, None, ctx) }
}

pub(super) fn is_window_on_current_virtual_desktop(manager: &IVirtualDesktopManager, window: HWND) -> windows::core::Result<BOOL> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { manager.IsWindowOnCurrentVirtualDesktop(window) }
}

pub(super) fn get_tick_count() -> u32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetTickCount() }
}

pub(super) fn last_input() -> Option<u32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
}
