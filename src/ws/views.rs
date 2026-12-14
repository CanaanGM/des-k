use super::*;

pub(crate) static SHOWN: AtomicU64 = AtomicU64::new(0);

pub(super) fn shown_changed() {
    SHOWN.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn shown() -> Vec<(RECT, String, usize)> {
    let state = lock_state();
    state.present.iter().map(|screen| (screen.full, screen.id.clone(), state.monitors.get(&screen.id).map_or(0, |monitor| monitor.active))).collect()
}

pub(super) fn names_of(id: &str, count: usize) -> Vec<String> {
    (0..count).map(|workspace| ws_name(id, workspace)).collect()
}

pub(crate) fn id(device: &str) -> String {
    screen_id_of(&mut lock_state(), device)
}

pub fn names(device: &str) -> Vec<String> {
    let mut state = lock_state();
    let id = screen_id_of(&mut state, device);
    let count = settings::get().count_for(&id);
    if state.present.iter().any(|screen| screen.id == id) { names_of(&id, count) } else { vec![String::new(); count] }
}

pub fn count(device: &str) -> usize {
    let id = screen_id_of(&mut lock_state(), device);
    settings::get().count_for(&id)
}

pub(super) fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    win::get_window_thread_process_id(hwnd, Some(&mut pid));
    pid
}

pub(crate) fn title(hwnd: HWND) -> String {
    let mut utf16 = [0u16; 256];
    let length = win::get_window_text(hwnd, &mut utf16);
    match length {
        1.. => String::from_utf16_lossy(&utf16[..length as usize]),
        _ => "(no title)".into(),
    }
}

pub(super) fn still_open_as(raw: RawWindow, pid: Pid) -> bool {
    let window = HWND(raw as *mut _);
    win::is_window(Some(window)).as_bool() && pid_of(window) == pid
}

pub(super) const CLOAKED_BY_THE_SHELL: u32 = 2;

pub(super) fn cloaked(hwnd: HWND) -> u32 {
    let mut cloak_state = 0u32;
    let _ = win::dwm_get_window_attribute(hwnd, DWMWA_CLOAKED, &mut cloak_state);
    cloak_state
}

pub(crate) fn class_name(hwnd: HWND) -> String {
    let mut utf16 = [0u16; 64];
    let length = win::get_class_name(hwnd, &mut utf16);
    String::from_utf16_lossy(&utf16[..length.max(0) as usize])
}

pub(crate) fn who(hwnd: HWND) -> String {
    let mut pid = 0;
    win::get_window_thread_process_id(hwnd, Some(&mut pid));
    crate::restore::exe_path(pid)
        .and_then(|path| Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| format!("window {:#X}", hwnd.0 as usize))
}

pub(super) fn app_windows_on(mon: HMONITOR) -> Vec<HWND> {
    app_windows().into_iter().filter(|&window| win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST) == mon).collect()
}

pub(crate) fn app_windows() -> Vec<HWND> {
    top_level().into_iter().filter(|&window| app_window(window).is_ok()).collect()
}

pub fn left_alone() -> Vec<isize> {
    top_level().into_iter().filter(|&window| app_window(window) == Err("left alone")).map(|window| window.0 as isize).collect()
}

pub(super) fn top_level() -> Vec<HWND> {
    win::enum_windows()
}

pub(crate) fn app_window(window: HWND) -> Result<(), &'static str> {
    let extended_style = win::get_window_long_ptr(window, GWL_EXSTYLE) as u32;
    let why = match () {
        _ if !win::is_window_visible(window).as_bool() => "not visible",
        _ if win::get_window(window, GW_OWNER).is_ok_and(|o| !o.is_invalid()) => "owned by another window",
        _ if extended_style & WS_EX_TOOLWINDOW.0 != 0 => "a tool window",
        _ if win::get_window_text_length(window) == 0 => "no title",
        _ if cloaked(window) != 0 => "cloaked",
        _ if window == win::get_shell_window() || matches!(class_name(window).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") => "the shell",
        _ if pid_of(window) == std::process::id() => "des-k's own",
        _ if alone::listed(window) => "left alone",
        _ => return Ok(()),
    };
    Err(why)
}

pub struct Place {
    pub hwnd: HWND,
    pub device: String,
    pub workspace: usize,
    pub on_screen: bool,
    pub screen: String,
    pub pinned: bool,
    pub unplugged: bool,
    pub ws_name: String,
}

pub fn windows() -> Vec<Place> {
    windows_in(&mut lock_state())
}

pub(super) fn windows_in(state: &mut State) -> Vec<Place> {
    let mut out: Vec<Place> = app_windows()
        .into_iter()
        .map(|window| {
            let device = device_name(win::monitor_from_window(window, MONITOR_DEFAULTTONEAREST));
            let id = screen_id_of(state, &device);
            let workspace = monitor_mut(state, &id).active;
            let pinned = state.pinned.contains(&(window.0 as isize));
            let ws_name = if pinned { String::new() } else { ws_name(&id, workspace) };
            Place { hwnd: window, device, workspace, on_screen: true, screen: label(state, &id), pinned, unplugged: false, ws_name }
        })
        .collect();
    let mut screens: Vec<(String, &String, &Monitor)> = state.monitors.iter().map(|(id, monitor)| (monitor.device.clone().unwrap_or_else(|| id.clone()), id, monitor)).collect();
    screens.sort_by(|a, b| a.0.cmp(&b.0));
    for (device, id, monitor) in screens {
        let (screen_label, unplugged) = (label(state, id), !state.present.iter().any(|screen| &screen.id == id));
        for (workspace, list) in monitor.hidden.iter().enumerate() {
            for &raw in list {
                let window = HWND(raw as *mut _);
                if win::is_window(Some(window)).as_bool() {
                    out.push(Place { hwnd: window, device: device.clone(), workspace, on_screen: false, screen: screen_label.clone(), pinned: false, unplugged, ws_name: ws_name(id, workspace) });
                }
            }
        }
    }
    out
}

pub(super) fn ws_name(id: &str, workspace: usize) -> String {
    settings::get().ws_name(id, workspace).unwrap_or_default().to_string()
}

pub fn present() -> (usize, String) {
    let state = lock_state();
    let main = state.present.iter().find(|screen| screen.primary).map_or_else(String::new, |screen| label(&state, &screen.id));
    (state.present.len(), main)
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrayScreen {
    pub name: String,
    pub rect: RECT,
    pub active: usize,
    pub main: bool,
    pub ws_name: String,
}

pub fn tray_screens() -> Vec<TrayScreen> {
    let full_rects = screens();
    let state = lock_state();
    state.present
        .iter()
        .map(|screen| {
            let active = state.monitors.get(&screen.id).map_or(0, |monitor| monitor.active);
            TrayScreen {
                name: label(&state, &screen.id),
                rect: full_rects.iter().find(|(d, _)| *d == screen.device).map_or(screen.area, |(_, r)| *r),
                active,
                main: screen.primary,
                ws_name: ws_name(&screen.id, active),
            }
        })
        .collect()
}

pub fn screens() -> Vec<(String, RECT)> {
    win::enum_display_monitors().into_iter().map(|(monitor, r)| (device_name(monitor), r)).collect()
}

pub fn active(device: &str) -> usize {
    let mut state = lock_state();
    let id = screen_id_of(&mut state, device);
    state.monitors.get(&id).map_or(0, |monitor| monitor.active)
}

pub fn screen_order() -> Vec<String> {
    in_order(screens())
}

pub(super) fn in_order(mut all: Vec<(String, RECT)>) -> Vec<String> {
    all.sort_by_key(|(_, r)| (r.left, r.top));
    all.into_iter().map(|(device, _)| device).collect()
}

#[derive(Clone, PartialEq)]
pub struct ScreenInfo {
    pub device: String,
    pub number: usize,
    pub name: String,
    pub rect: RECT,
    pub scale: u32,
}

pub fn screen_info() -> Vec<ScreenInfo> {
    use windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI;
    let names = display_names();
    let ids: HashMap<String, String> = screen_ids().into_iter().map(|screen| (screen.device, screen.id)).collect();
    let current = settings::get();
    let mut all = screens();
    all.sort_by_key(|(_, r)| (r.left, r.top));
    all.into_iter()
        .enumerate()
        .map(|(position, (device, rect))| {
            let (mut dpi_x, mut dpi_y) = (96, 96);
            if let Some(mon) = monitor_named(&device) {
                let _ = win::get_dpi_for_monitor(mon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            }
            let rename = ids.get(&device).and_then(|id| current.screen_rename(id));
            let name = rename.or(names.get(&device).map(String::as_str).filter(|n| !n.is_empty())).unwrap_or(&device).to_string();
            ScreenInfo { device, number: position + 1, name, rect, scale: dpi_x * 100 / 96 }
        })
        .collect()
}

#[derive(Clone, PartialEq, Default)]
pub struct View {
    pub active: Vec<(String, usize)>,
    pub windows: Vec<(String, usize, RECT)>,
    pub names: Vec<(String, String)>,
    pub removals: Vec<Vec<Moved>>,
    pub waiting: Vec<Waiting>,
    pub present: Vec<Present>,
    pub open: Vec<(isize, String, usize)>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Present {
    pub id: String,
    pub device: String,
    pub name: String,
    pub windows_name: String,
    pub full: RECT,
    pub work: RECT,
}

pub type Ask<'a> = &'a dyn Fn(&str) -> Option<usize>;

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Waiting {
    pub id: String,
    pub name: String,
    pub windows_name: String,
    pub windows: Vec<usize>,
}

pub fn view(asks: &[Ask]) -> Option<View> {
    let mut state = match STATE.try_lock() {
        Ok(guard) => guard,
        Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    let places = windows_in(&mut state);
    let windows = places.iter().map(|place| (place.device.clone(), place.workspace, real_rect(place.hwnd))).collect();
    let open = places.iter().map(|place| (place.hwnd.0 as isize, place.device.clone(), place.workspace)).collect();
    let active = state.monitors.values().filter_map(|monitor| Some((monitor.device.clone()?, monitor.active))).collect();
    let names = state.present.iter().map(|screen| (screen.device.clone(), label(&state, &screen.id))).collect();
    let removals = asks.iter().map(|ask| moved(&state, *ask, label)).collect();
    let present = state.present.iter().map(|screen| Present { id: screen.id.clone(), device: screen.device.clone(), name: label(&state, &screen.id), windows_name: windows_name(screen), full: screen.full, work: screen.area }).collect();
    Some(View { active, windows, names, removals, waiting: waiting(&state), present, open })
}

pub(super) fn waiting(state: &State) -> Vec<Waiting> {
    let mut out: Vec<Waiting> = state
        .monitors
        .iter()
        .filter(|(id, monitor)| monitor.device.is_none() && !state.present.iter().any(|screen| &screen.id == *id))
        .map(|(id, monitor)| {
            let mut windows = vec![0; monitor.hidden.len()];
            for away in state.away.values().filter(|away| &away.home == id) {
                if away.ws >= windows.len() {
                    windows.resize(away.ws + 1, 0);
                }
                windows[away.ws] += 1;
            }
            Waiting { id: id.clone(), name: label(state, id), windows_name: monitor.name.clone(), windows }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

pub(super) fn hung(window: HWND) -> bool {
    let hung = win::is_hung_app_window(window).as_bool();
    if hung {
        warn!("{} is not responding, left as it is", who(window));
    }
    hung
}

pub fn hidden_count() -> Option<usize> {
    let state = STATE.try_lock().ok()?;
    Some(state.monitors.values().flat_map(|monitor| &monitor.hidden).map(Vec::len).sum())
}

#[cfg(test)]
mod tests;
