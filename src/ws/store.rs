use super::*;

pub fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into()));
        let dir = base.join("des-k");
        if is_link(&dir) {
            warn!("the des-k data folder is a link, not a folder: removed, a real folder takes its place");
            let _ = std::fs::remove_dir(&dir);
        }
        let old = base.join("pdesk");
        if !dir.exists() && old.is_dir() && !is_link(&old) && let Err(e) = std::fs::rename(&old, &dir) {
            warn!("could not move the old pdesk data folder to des-k: {e}");
        }
        let _ = std::fs::create_dir_all(&dir);
        dir
    })
    .clone()
}

pub(super) fn is_link(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    std::fs::symlink_metadata(path).is_ok_and(|monitor| monitor.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

pub fn create_fresh(path: &Path) -> std::io::Result<std::fs::File> {
    let _ = std::fs::remove_file(path);
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

pub fn write_new(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    create_fresh(path)?.write_all(text.as_bytes())
}

pub fn append_to(path: &Path) -> std::io::Result<std::fs::File> {
    if is_link(path) {
        return create_fresh(path);
    }
    std::fs::OpenOptions::new().append(true).create(true).open(path)
}

pub(super) fn state_file() -> PathBuf {
    data_dir().join("state.txt")
}

pub(super) fn save(state: &mut State) {
    if let Err(e) = try_save(state) {
        error!("state.txt not saved: {e}");
    }
}

pub(super) fn try_save(state: &mut State) -> Result<(), String> {
    let flashed = std::mem::take(&mut state.flashed_while_hidden);
    if settings::get().attention_enabled {
        state.flashed_while_hidden = flashed.into_iter().filter(|&raw| hidden_on(state, raw).is_some()).collect();
    }
    let hidden_by_rule = std::mem::take(&mut state.hidden_by_rule);
    state.hidden_by_rule = hidden_by_rule.into_iter().filter(|&(raw, _)| hidden_on(state, raw).is_some() || held_on(state, raw).is_some()).collect();
    for monitor in state.monitors.values_mut() {
        for list in &mut monitor.held {
            list.retain(|&(raw, pid)| still_open_as(raw, pid));
        }
    }
    state.shown_once_while_rules_exist.retain(|&(raw, pid)| still_open_as(raw, pid));
    save_lines(state, true)
}

pub(super) fn list_then_save(state: &mut State, list: &[(String, usize, isize)]) -> Result<(), String> {
    if list.is_empty() {
        return Ok(());
    }
    list_only_there(state, list);
    try_save(state).inspect_err(|e| {
        for (_, _, raw) in list {
            unlist(state, *raw);
        }
        error!("state.txt not saved, nothing hidden: {e}");
        CANT_SAVE.fetch_max(1, Ordering::Relaxed);
    })
}

pub(super) fn list_only_there(state: &mut State, list: &[(String, usize, isize)]) {
    for (id, ws, raw) in list.iter().rev() {
        unlist(state, *raw);
        monitor_mut(state, id).hidden[*ws].insert(0, *raw);
    }
}

pub(super) fn unlist(state: &mut State, raw: isize) {
    for monitor in state.monitors.values_mut() {
        for list in &mut monitor.hidden {
            list.retain(|&listed| listed != raw);
        }
    }
}

pub(super) static CANT_SAVE: AtomicU32 = AtomicU32::new(0);

pub fn cant_save_due() -> bool {
    CANT_SAVE.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed).is_ok()
}

pub(super) fn save_lines(state: &mut State, fingerprints: bool) -> Result<(), String> {
    write_state(state_text(state, fingerprints))
}

struct Fingerprints {
    cached_app_names: HashMap<(RawWindow, Pid), String>,
    still_listed_app_names: HashMap<(RawWindow, Pid), String>,
    restore_on: bool,
}

impl Fingerprints {
    fn of(&mut self, window: HWND, pid: Pid) -> String {
        let key = (window.0 as isize, pid);
        let app = self.cached_app_names.remove(&key).unwrap_or_else(|| crate::restore::app(window, pid));
        let store_app_id_not_read_yet = app.is_empty() || app == "applicationframehost.exe";
        if !store_app_id_not_read_yet {
            self.still_listed_app_names.insert(key, app.clone());
        }
        fp_text(&Fp { app, class: crate::restore::clean(&class_name(window)), title: crate::restore::clean(&title(window)) }, self.restore_on)
    }
}

pub(super) fn state_text(state: &mut State, fingerprints: bool) -> String {
    let mut out = String::new();
    if let Some((id, time)) = state.logon {
        out += &format!("L {id:x} {time}\n");
    }
    if state.paused {
        out += "Z\n";
    }
    let restore_on = settings::get().restore_enabled;
    let mut fingerprint = Fingerprints { cached_app_names: std::mem::take(&mut state.cached_app_names), still_listed_app_names: HashMap::new(), restore_on };
    state.pinned.retain(|&raw| win::is_window(Some(HWND(raw as *mut _))).as_bool());
    for (id, monitor) in &state.monitors {
        let area = monitor.last_work_area;
        out += &format!("M {id} {} {} {} {} {}\t{}\n", monitor.active, area.left, area.top, area.right, area.bottom, crate::restore::clean(&monitor.name));
        if fingerprints {
            out += &window_lines(state, id, monitor, &mut fingerprint);
        }
    }
    for (&raw, away) in &state.away {
        out += &format!("A {} {} {raw} {} {} {}{}", away.home, away.ws, away.pid, away.spot.text(), away.pinned as u8, fingerprint.of(HWND(raw as *mut _), away.pid));
    }
    if let Some(restore) = state.running_restore.as_ref().filter(|_| fingerprints) {
        out += &waiting_restore_lines(restore, state.paused, restore_on);
    }
    state.cached_app_names = fingerprint.still_listed_app_names;
    out
}

fn window_lines(state: &State, id: &str, monitor: &Monitor, fingerprint: &mut Fingerprints) -> String {
    let mut out = String::new();
    let spot_at_last_check = |raw: RawWindow| state.spots.get(&raw).map_or_else(|| spot_of(HWND(raw as *mut _)), |(_, spot)| *spot).text();
    for (workspace, list) in monitor.hidden.iter().enumerate() {
        for &raw in list {
            let window = HWND(raw as *mut _);
            let pid = pid_of(window);
            out += &format!("W {id} {workspace} {raw} {pid} {}{}", spot_at_last_check(raw), fingerprint.of(window, pid));
        }
    }
    for (workspace, list) in monitor.held.iter().enumerate() {
        for &(raw, pid) in list {
            out += &held_line(id, workspace, raw, pid, &spot_at_last_check(raw), &fingerprint.of(HWND(raw as *mut _), pid));
        }
    }
    let Some(hmonitor) = hmonitor_of(state, id) else { return out };
    let listed: HashSet<RawWindow> = state.monitors.values().flat_map(|monitor| monitor.hidden.iter().flatten().copied()).collect();
    let held: HashSet<RawWindow> = state.monitors.values().flat_map(|monitor| monitor.held.iter().flatten().map(|&(raw, _)| raw)).collect();
    for window in app_windows_on(hmonitor).into_iter().filter(|window| needs_view_line(state, window.0 as isize, &listed, &held)) {
        let (raw, pid) = (window.0 as isize, pid_of(window));
        if state.pinned.contains(&raw) {
            out += &format!("P {id} {raw} {pid} {}{}", spot_at_last_check(raw), fingerprint.of(window, pid));
        } else {
            out += &format!("V {id} {}{}", spot_at_last_check(raw), fingerprint.of(window, pid));
        }
    }
    out
}

fn waiting_restore_lines(restore: &Restore, paused: bool, restore_on: bool) -> String {
    let mut out = String::new();
    for entry in restore.pending.iter().map(|&index| &restore.saved[index]) {
        let spot_text = entry.spot.unwrap_or(Spot { rect: RECT::default(), state: 'n' }).text();
        let fingerprint = fp_text(&entry.fp, restore_on);
        match (entry.away, entry.ws, entry.pin) {
            (true, Some(ws), pin) => out += &format!("A {} {ws} 0 0 {spot_text} {}{}", entry.screen_id, pin as u8, fingerprint),
            (_, Some(ws), _) => out += &format!("{} {} {ws} 0 0 {spot_text}{}", if paused { 'H' } else { 'W' }, entry.screen_id, fingerprint),
            (_, None, true) => out += &format!("P {} 0 0 {spot_text}{}", entry.screen_id, fingerprint),
            (_, None, false) => out += &format!("V {} {spot_text}{}", entry.screen_id, fingerprint),
        }
    }
    out
}

pub(super) fn held_line(id: &str, ws: usize, raw: isize, pid: u32, spot: &str, fp: &str) -> String {
    format!("H {id} {ws} {raw} {pid} {spot}{fp}")
}

pub(super) fn needs_view_line(state: &State, raw: isize, listed: &HashSet<isize>, held: &HashSet<isize>) -> bool {
    !state.away.contains_key(&raw) && !listed.contains(&raw) && !held.contains(&raw)
}

pub(super) fn fp_text(fingerprint: &Fp, restore_on: bool) -> String {
    format!("\t{}\t{}\t{}\n", fingerprint.app, fingerprint.class, if restore_on { fingerprint.title.as_str() } else { "" })
}

#[derive(Debug, PartialEq)]
pub(super) enum Line {
    L(u64, i64),
    Z,
    M { id: String, active: usize, area: RECT, name: String },
    W { id: String, ws: usize, raw: isize, pid: u32, spot: Option<Spot>, fp: Option<Fp> },
    P { id: String, raw: isize, pid: u32, spot: Option<Spot>, fp: Option<Fp> },
    V { id: String, spot: Option<Spot>, fp: Option<Fp> },
    A { raw: isize, away: Away, fp: Option<Fp> },
    H { id: String, ws: usize, raw: isize, pid: u32, spot: Option<Spot>, fp: Option<Fp> },
}

pub(super) fn parse_state(text: &str, upgrade: impl Fn(&str) -> Option<String>) -> Vec<Line> {
    text.lines().filter_map(|line| parse_line(line, &upgrade)).collect()
}

pub(super) fn clamp_lines(lines: &mut [Line], count_of: impl Fn(&str) -> usize) {
    for line in lines {
        match line {
            Line::W { id, ws, .. } | Line::H { id, ws, .. } => *ws = home_ws(*ws, count_of(id)),
            Line::A { away, .. } => away.ws = home_ws(away.ws, count_of(&away.home)),
            _ => {}
        }
    }
}

pub(super) fn parse_line(line: &str, upgrade: &dyn Fn(&str) -> Option<String>) -> Option<Line> {
    let (head, tail) = line.split_once('\t').unwrap_or((line, ""));
    let fp = match tail.splitn(3, '\t').collect::<Vec<_>>().as_slice() {
        [app, class, title] => Some(Fp { app: crate::restore::program(app), class: class.to_string(), title: title.to_string() }),
        _ => None,
    };
    let number = |v: &str| v.parse::<i64>().ok();
    Some(match head.split(' ').collect::<Vec<_>>().as_slice() {
        ["L", id, time] => Line::L(u64::from_str_radix(id, 16).ok()?, time.parse().ok()?),
        ["Z"] => Line::Z,
        ["H", id, ws, raw, pid, spot @ ..] if spot.len() == 5 => {
            Line::H { id: id.to_string(), ws: ws.parse().ok()?, raw: raw.parse().ok()?, pid: pid.parse().ok()?, spot: Spot::parse(spot), fp }
        }
        ["M", id, active, left, top, right, bottom] => {
            let area = RECT { left: number(left)? as i32, top: number(top)? as i32, right: number(right)? as i32, bottom: number(bottom)? as i32 };
            Line::M { id: id.to_string(), active: active.parse().ok()?, area, name: tail.to_string() }
        }
        ["M", device, active] => Line::M { id: upgrade(device)?, active: active.parse().ok()?, area: RECT::default(), name: String::new() },
        ["W", id, ws, raw, pid, spot @ ..] if spot.len() == 5 || spot.is_empty() => {
            let id = if spot.is_empty() { upgrade(id).unwrap_or(id.to_string()) } else { id.to_string() };
            Line::W { id, ws: ws.parse().ok()?, raw: raw.parse().ok()?, pid: pid.parse().ok()?, spot: Spot::parse(spot), fp }
        }
        ["P", id, raw, pid, spot @ ..] if spot.len() == 5 || spot.is_empty() => {
            let id = if spot.is_empty() { upgrade(id)? } else { id.to_string() };
            Line::P { id, raw: raw.parse().ok()?, pid: pid.parse().ok()?, spot: Spot::parse(spot), fp }
        }
        ["V", id, spot @ ..] if spot.len() == 5 || spot.is_empty() => {
            let id = if spot.is_empty() { upgrade(id)? } else { id.to_string() };
            Line::V { id, spot: Spot::parse(spot), fp }
        }
        ["A", home, ws, raw, pid, left, top, width, height, state_letter, pinned] => {
            let away = Away { home: home.to_string(), ws: ws.parse().ok()?, spot: Spot::parse(&[left, top, width, height, state_letter])?, pinned: *pinned == "1", pid: pid.parse().ok()? };
            Line::A { raw: raw.parse().ok()?, away, fp }
        }
        _ => return None,
    })
}

pub(super) fn write_state(text: String) -> Result<(), String> {
    let temporary_file = data_dir().join("state.tmp");
    write_new(&temporary_file, &text).and_then(|()| std::fs::rename(&temporary_file, state_file())).map_err(|e| e.to_string())
}

pub fn rescue() {
    let Ok(text) = std::fs::read_to_string(state_file()) else { return info!("no saved layout, nothing to show") };
    let desktop_manager = win::co_create_instance::<IVirtualDesktopManager>(&VirtualDesktopManager, CLSCTX_ALL).ok();
    let Some(shell) = shell_for_exit() else { return };
    let (out, shown, left) = rescued(&text, |raw, pid| {
        let window = HWND(raw as *mut _);
        let on_this_windows_desktop = desktop_manager.as_ref().is_some_and(|manager| win::is_window_on_current_virtual_desktop(manager, window).is_ok_and(|on| on.as_bool()));
        let still_hidden_by_des_k = still_open_as(raw, pid) && cloaked(window) == CLOAKED_BY_THE_SHELL && on_this_windows_desktop;
        if !still_hidden_by_des_k {
            return None;
        }
        if crate::cloak::layout_unknown() {
            return Some(false);
        }
        Some(shell.uncloak(window).inspect_err(|e| if !crate::cloak::layout_unknown() { error!("could not show saved window {raw:#x}: {e}") }).is_ok())
    });
    info!("des-k was not running: {shown} hidden window(s) shown, {left} could not be");
    if let Err(e) = write_state(out) {
        error!("state.txt not saved: {e}");
    }
}

pub(super) fn rescued(text: &str, mut show: impl FnMut(isize, u32) -> Option<bool>) -> (String, usize, usize) {
    let (mut out, mut shown, mut left) = (String::new(), 0, 0);
    let paused = text.lines().any(|line| line == "Z");
    for line in text.lines() {
        let (head, tail) = line.split_once('\t').map_or((line, String::new()), |(h, t)| (h, format!("\t{t}")));
        match head.split(' ').collect::<Vec<_>>().as_slice() {
            ["L", ..] | ["Z"] => out += &format!("{line}\n"),
            ["M", ..] if paused => out += &format!("{line}\n"),
            ["H", _, _, raw, pid, ..] | ["A", _, _, raw, pid, ..] => {
                out += &format!("{line}\n");
                if let (Ok(raw), Ok(pid)) = (raw.parse::<isize>(), pid.parse::<u32>())
                    && raw != 0
                {
                    match show(raw, pid) {
                        Some(true) => shown += 1,
                        Some(false) => left += 1,
                        None => {}
                    }
                }
            }
            ["M", id, _, rest @ ..] => out += &format!("M {id} 0{}{tail}\n", rest.iter().map(|v| format!(" {v}")).collect::<String>()),
            ["W", _, _, raw, pid, ..] => {
                let (Ok(raw), Ok(pid)) = (raw.parse::<isize>(), pid.parse::<u32>()) else { continue };
                match (raw != 0).then(|| show(raw, pid)).flatten() {
                    Some(true) => shown += 1,
                    Some(false) => {
                        left += 1;
                        out += &format!("{line}\n");
                    }
                    None => {}
                }
            }
            _ => {}
        }
    }
    (out, shown, left)
}

#[cfg(test)]
mod tests;
