use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Screen {
    pub(super) device: String,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) area: RECT,
    pub(super) full: RECT,
    pub(super) primary: bool,
}

pub(super) struct Note {
    pub(super) device: String,
    pub(super) id: String,
    pub(super) active: usize,
    pub(super) line: Says,
    pub(super) text: String,
}

pub(super) static WOKE: Mutex<Option<Instant>> = Mutex::new(None);

pub fn woke() {
    *WOKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

pub(super) fn gone_checks() -> u32 {
    let recent = WOKE.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|woke_at| woke_at.elapsed() < WAKE_GRACE);
    if recent { WAKE_GONE_CHECKS } else { GONE_CHECKS }
}

pub(super) fn claim(state: &mut State, raw: isize, why: &str) {
    state.moved_by_rule.remove(&raw);
    if let Some(away) = state.away.remove(&raw) {
        let name = state.monitors.get(&away.home).map_or(away.home.clone(), |monitor| monitor.name.clone());
        info!("{} stays where it is when {name} returns: {why}", who(HWND(raw as *mut _)));
    }
}

pub(super) fn words(count: usize) -> String {
    if count == 1 { "1 window".into() } else { format!("{count} windows") }
}

pub(crate) fn device_name(hmonitor: HMONITOR) -> String {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let _ = win::get_monitor_info_ex(hmonitor, &mut info);
    let length = info.szDevice.iter().position(|&shown_card| shown_card == 0).unwrap_or(0);
    String::from_utf16_lossy(&info.szDevice[..length]).replace(r"\\.\", "")
}

pub(super) fn screen_ids() -> Vec<Screen> {
    type Ids = HashMap<String, String>;
    static KNOWN: LazyLock<Mutex<(Ids, Ids)>> = LazyLock::new(Default::default);
    let all: Vec<HMONITOR> = win::enum_display_monitors().into_iter().map(|(hmonitor, _)| hmonitor).collect();
    let targets = targets();
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<Screen> = all
        .into_iter()
        .map(|hmonitor| {
            let device = device_name(hmonitor);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = win::get_monitor_info(hmonitor, &mut info);
            let target = targets.iter().find(|target| target.device == device);
            let read = match target {
                Some(target) if target.internal => Some("internal".to_string()),
                Some(target) => known.0.get(&target.path).cloned().or_else(|| {
                    let id = clean_id(&crate::restore::edid_id(&target.path)?);
                    known.0.insert(target.path.clone(), id.clone());
                    Some(id)
                }),
                None => None,
            };
            let id = read.or_else(|| known.1.get(&device).cloned()).unwrap_or_else(|| clean_id(&device));
            known.1.insert(device.clone(), id.clone());
            let name = target.map_or(String::new(), |target| if target.internal { "Built-in display".into() } else { target.friendly.clone() });
            Screen { device, id, name, area: info.rcWork, full: info.rcMonitor, primary: info.dwFlags & MONITORINFOF_PRIMARY != 0 }
        })
        .collect();
    out.sort_by_key(|screen| (screen.area.left, screen.area.top));
    number_twins(&mut out);
    for (position, screen) in out.iter_mut().enumerate() {
        if screen.name.is_empty() {
            screen.name = format!("Screen {}", position + 1);
        }
    }
    out
}

pub(super) fn clean_id(id: &str) -> String {
    id.chars().map(|shown_card| if shown_card.is_ascii_alphanumeric() || "-_.#".contains(shown_card) { shown_card } else { '_' }).collect()
}

pub(super) fn number_twins(list: &mut [Screen]) {
    let ids: Vec<String> = list.iter().map(|screen| screen.id.clone()).collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for screen in list.iter_mut() {
        if ids.iter().filter(|i| **i == screen.id).count() > 1 {
            let twin_number = seen.entry(screen.id.clone()).or_default();
            *twin_number += 1;
            screen.id = format!("{}#{twin_number}", screen.id);
        }
    }
}

pub(super) fn log_screens(list: &[Screen]) {
    for screen in list {
        info!("screen {}: {} \"{}\"{}", screen.id, screen.device, screen.name, if screen.primary { ", main display" } else { "" });
    }
}

pub(super) fn monitor_named(name: &str) -> Option<HMONITOR> {
    win::enum_display_monitors().into_iter().map(|(hmonitor, _)| hmonitor).find(|&hmonitor| device_name(hmonitor) == name)
}

pub(super) fn moves(state: &State, count_of: &dyn Fn(&str) -> Option<usize>) -> Vec<String> {
    let order = screen_order();
    let mut out = Vec::new();
    for moved_screen in moved(state, count_of, |state, id| state.monitors.get(id).map_or_else(|| id.to_string(), |moved_screen| moved_screen.name.clone())).into_iter().filter(|moved_screen| moved_screen.windows > 0) {
        let name = moved_screen.device.and_then(|d| order.iter().position(|o| *o == d)).map_or(moved_screen.name, |i| format!("Screen {}", i + 1));
        let from: Vec<String> = moved_screen.from.iter().map(|workspace| (workspace + 1).to_string()).collect();
        let (win, go) = if moved_screen.windows == 1 { ("window", "moves") } else { ("windows", "move") };
        out.push(format!("{name}: {} {win} from {} {go} to {}", moved_screen.windows, from.join(", "), moved_screen.count));
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
pub struct Moved {
    pub id: String,
    pub name: String,
    pub device: Option<String>,
    pub unplugged: bool,
    pub windows: usize,
    pub from: Vec<usize>,
    pub count: usize,
}

pub(super) fn moved(state: &State, count_of: &dyn Fn(&str) -> Option<usize>, name: fn(&State, &str) -> String) -> Vec<Moved> {
    let order = screen_order();
    let at = |monitor: &Monitor| monitor.device.as_ref().and_then(|d| order.iter().position(|o| o == d));
    let mut ids: Vec<&String> = state.monitors.keys().collect();
    ids.sort_by_key(|id| (at(&state.monitors[*id]).unwrap_or(usize::MAX), id.to_string()));
    let live = |raw: isize| win::is_window(Some(HWND(raw as *mut _))).as_bool();
    let mut out = Vec::new();
    for id in ids {
        let Some(count) = count_of(id) else { continue };
        let monitor = &state.monitors[id];
        let unplugged = !state.present.iter().any(|screen| &screen.id == id);
        let mut windows_per_workspace = vec![0; monitor.hidden.len().max(count)];
        for (workspace, list) in monitor.hidden.iter().enumerate() {
            windows_per_workspace[workspace] = if workspace == monitor.active && !unplugged {
                hmonitor_of(state, id).map_or(0, |hmonitor| app_windows_on(hmonitor).iter().filter(|window| !state.away.contains_key(&(window.0 as isize))).count())
            } else {
                list.iter().filter(|&&raw| live(raw) && !state.away.contains_key(&raw)).count()
            };
        }
        for (raw, away) in &state.away {
            if &away.home == id && live(*raw) {
                if away.ws >= windows_per_workspace.len() {
                    windows_per_workspace.resize(away.ws + 1, 0);
                }
                windows_per_workspace[away.ws] += 1;
            }
        }
        let from: Vec<usize> = (count..windows_per_workspace.len()).filter(|&workspace| windows_per_workspace[workspace] > 0).collect();
        let windows = from.iter().map(|&workspace| windows_per_workspace[workspace]).sum();
        out.push(Moved { id: id.clone(), name: name(state, id), device: monitor.device.clone(), unplugged, windows, from, count });
    }
    out
}

pub(super) struct Resized {
    pub id: String,
    pub old: usize,
    pub new: usize,
    pub show: Vec<isize>,
}

pub(super) fn resize_lists(state: &mut State, count_of: impl Fn(&str) -> usize) -> Vec<Resized> {
    let mut out = Vec::new();
    let mut ids: Vec<String> = state.monitors.keys().cloned().collect();
    ids.sort();
    for id in ids {
        let new = count_of(&id);
        let monitor = state.monitors.get_mut(&id).expect("listed above");
        let old = monitor.hidden.len();
        if old == new {
            continue;
        }
        let show = monitor.set_workspace_count(new);
        for away in state.away.values_mut().filter(|away| away.home == id) {
            away.ws = home_ws(away.ws, new);
        }
        out.push(Resized { id, old, new, show });
    }
    out
}

pub fn resize() -> Vec<String> {
    let current = settings::get();
    let mut state = lock_state();
    let changed: Vec<(String, usize)> = state.monitors.iter().map(|(id, monitor)| (id.clone(), monitor.hidden.len(), current.count_for(id))).filter(|(_, old, new)| old != new).map(|(id, _, new)| (id, new)).collect();
    if changed.is_empty() {
        return vec![];
    }
    let said: Vec<(String, String)> = changed
        .iter()
        .map(|(id, n)| {
            let one = |at: &str| (at == id).then_some(*n);
            (id.clone(), moves(&state, &one).join("; "))
        })
        .collect();
    let done = resize_lists(&mut state, |id| current.count_for(id));
    let shell = Shell::new();
    let mut lines = Vec::new();
    for resized in done {
        let what = said.iter().find(|(id, _)| *id == resized.id).map(|(_, w)| w.as_str()).filter(|w| !w.is_empty()).unwrap_or("nothing moves");
        lines.push(format!("on {} {} -> {}: {what}", resized.id, resized.old, resized.new));
        if resized.show.is_empty() {
            continue;
        }
        let monitor = state.monitors.get_mut(&resized.id).expect("resized above");
        let Ok(shell) = &shell else {
            error!("shell unavailable, {}: {} windows stay hidden", resized.id, resized.show.len());
            monitor.hidden[resized.new - 1] = resized.show;
            continue;
        };
        let (_, stuck) = show_all(resized.show, |raw| uncloak(shell, raw));
        monitor.hidden[resized.new - 1] = stuck;
    }
    save(&mut state);
    lines
}

pub(super) fn home_ws(workspace: usize, home_count: usize) -> usize {
    workspace.min(home_count - 1)
}

pub(super) fn fold_ws(workspace: usize, main_count: usize) -> usize {
    workspace.min(main_count - 1)
}

pub(super) struct Target {
    pub(super) device: String,
    pub(super) internal: bool,
    pub(super) friendly: String,
    pub(super) path: String,
}

pub(super) fn targets() -> Vec<Target> {
    use windows::Win32::Devices::Display::*;
    let mut out = Vec::new();
    let (mut path_count, mut mode_count) = (0u32, 0u32);
    if win::get_display_config_buffer_sizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).is_err() {
        return out;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
    if win::query_display_config(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut paths, &mut mode_count, &mut modes).is_err() {
        return out;
    }
    let text = |w: &[u16]| String::from_utf16_lossy(&w[..w.iter().position(|&shown_card| shown_card == 0).unwrap_or(w.len())]);
    for path_info in &paths[..path_count as usize] {
        let mut source_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME { header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path_info.sourceInfo.adapterId,
            id: path_info.sourceInfo.id,
        }, ..Default::default() };
        if win::display_config_get_source_name(&mut source_name) != 0 {
            continue;
        }
        let device = text(&source_name.viewGdiDeviceName).replace(r"\\.\", "");
        let output_technology = path_info.targetInfo.outputTechnology;
        let internal = [DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED].contains(&output_technology);
        let mut target_name = DISPLAYCONFIG_TARGET_DEVICE_NAME { header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path_info.targetInfo.adapterId,
            id: path_info.targetInfo.id,
        }, ..Default::default() };
        let (friendly, path) = if win::display_config_get_target_name(&mut target_name) == 0 {
            (text(&target_name.monitorFriendlyDeviceName), text(&target_name.monitorDevicePath))
        } else {
            (String::new(), String::new())
        };
        if !out.iter().any(|target: &Target| target.device == device) {
            out.push(Target { device, internal, friendly, path });
        }
    }
    out
}

pub(super) fn display_names() -> HashMap<String, String> {
    targets().into_iter().map(|target| (target.device, if target.internal { "Built-in display".to_string() } else { target.friendly })).collect()
}

pub(super) fn windows_name(screen: &Screen) -> String {
    if screen.name.is_empty() { screen.device.trim_start_matches(r"\\.\").to_string() } else { screen.name.clone() }
}

pub fn forget(id: &str) {
    let mut state = lock_state();
    if state.present.iter().any(|screen| screen.id == id) || state.monitors.get(id).is_none_or(|monitor| monitor.device.is_some()) {
        return warn!("forget: {id} is not a remembered screen, nothing forgotten");
    }
    let before = state.away.len();
    state.away.retain(|_, away| away.home != id);
    let name = state.monitors.remove(id).map_or(id.to_string(), |monitor| monitor.name);
    info!("{name} ({id}) forgotten: {} stay where they are", words(before - state.away.len()));
    save(&mut state);
}

pub fn real_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    if win::is_iconic(hwnd).as_bool() {
        return normal_rect(hwnd);
    }
    let _ = win::get_window_rect(hwnd, &mut rect);
    rect
}

pub(super) fn normal_rect(hwnd: HWND) -> RECT {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let _ = win::get_window_placement(hwnd, &mut placement);
    shift(placement.rcNormalPosition, 1)
}

pub(super) fn shift(rect: RECT, sign: i32) -> RECT {
    let primary = work_area(win::monitor_from_point(POINT::default(), MONITOR_DEFAULTTOPRIMARY));
    RECT { left: rect.left + sign * primary.left, top: rect.top + sign * primary.top, right: rect.right + sign * primary.left, bottom: rect.bottom + sign * primary.top }
}

pub(super) fn spot_of(window: HWND) -> Spot {
    let (min, max) = (win::is_iconic(window).as_bool(), win::is_zoomed(window).as_bool());
    let state = if min { 'm' } else if max { 'x' } else { 'n' };
    let rect = if state == 'n' { real_rect(window) } else { normal_rect(window) };
    Spot { rect, state }
}

pub(super) fn count_gone(gone: &mut HashMap<String, u32>, missing: &[String], tick: bool, limit: u32) -> Vec<(String, u32)> {
    for id in gone.keys().filter(|d| !missing.contains(*d)) {
        info!("{id} is back: its workspaces were kept");
    }
    gone.retain(|d, _| missing.contains(d));
    let mut due = Vec::new();
    for id in missing {
        let checks = gone.entry(id.clone()).or_insert_with(|| {
            info!("{id} disconnected: its windows fold onto the main display if it stays gone {limit} s");
            0
        });
        if tick {
            *checks += 1;
        }
        if *checks >= limit {
            due.push((id.clone(), *checks));
        }
    }
    due
}

pub fn check_screens(tick: bool) {
    let present = screen_ids();
    let notes = check_in(&mut lock_state(), present, tick);
    if notes.is_empty() {
        return;
    }
    let lines: Vec<String> = notes.iter().map(|n| n.text.clone()).collect();
    let last = notes.last().expect("not empty");
    if let Some(hmonitor) = monitor_named(&last.device) {
        let mut shown_card = card(&lock_state(), &last.id, last.active, settings::get().count_for(&last.id));
        for note in &notes {
            let mut line = note.line.clone();
            match &mut line {
                Says::ScreenGone { to, .. } if note.device == last.device => *to = None,
                Says::ScreenBack { here, .. } => *here = note.device == last.device,
                _ => {}
            }
            shown_card = shown_card.with(line);
        }
        indicator::show(hmonitor, shown_card);
    }
    crate::tray::screens_changed(&lines);
}

pub(super) fn check_in(state: &mut State, present: Vec<Screen>, tick: bool) -> Vec<Note> {
    let mut notes = Vec::new();
    let now: HashSet<String> = present.iter().map(|screen| screen.id.clone()).collect();
    if now != state.present_at_last_check {
        log_screens(&present);
    }
    let layout = layout_of(&present);
    state.checks_layout_held = count_calm(state.checks_layout_held, layout == state.layout_at_last_check, tick);
    state.layout_at_last_check = layout;
    let settled = state.checks_layout_held >= SETTLE_CHECKS;
    if state.present.iter().map(|screen| (&screen.id, screen.full)).ne(present.iter().map(|screen| (&screen.id, screen.full))) {
        shown_changed();
    }
    state.present = present;
    for screen in &state.present {
        if let Some(monitor) = state.monitors.get_mut(&screen.id) {
            monitor.device = Some(screen.device.clone());
            monitor.name = screen.name.clone();
        }
    }
    let mut dirty = settled && state.spots_read_at_last_check && claims(state, &now);
    let before = state.away.len();
    state.away.retain(|&raw, away| {
        let open = win::is_window(Some(HWND(raw as *mut _))).as_bool() && pid_of(HWND(raw as *mut _)) == away.pid;
        if !open {
            info!("a window waiting for {} closed", away.home);
        }
        open
    });
    dirty |= state.away.len() != before;

    let missing: Vec<String> = state.monitors.iter().filter(|(id, monitor)| monitor.device.is_some() && !now.contains(*id)).map(|(id, _)| id.clone()).collect();
    let known: HashSet<String> = state.gone_for_checks.keys().cloned().collect();
    let due = count_gone(&mut state.gone_for_checks, &missing, tick, gone_checks());
    for id in missing.iter().filter(|id| !known.contains(*id)) {
        dirty |= mark_away(state, id) > 0;
    }
    for (id, _) in due {
        fold(state, &id, &mut notes);
        dirty = true;
    }

    let homes: HashSet<String> = state.away.values().map(|away| away.home.clone()).collect();
    state.returning.retain(|id, _| now.contains(id) && homes.contains(id));
    for id in homes.into_iter().filter(|id| now.contains(id)) {
        let returning = state.returning.entry(id.clone()).or_insert((0, 0));
        if tick && settled {
            returning.0 += 1;
        }
        if settled && let Some(last) = try_return(returning.0) {
            dirty |= give_back(state, &id, last, &mut notes);
        }
    }

    let pending: HashSet<String> = state.running_restore.as_ref().map_or_else(HashSet::new, |r| r.pending.iter().map(|&i| r.saved[i].screen_id.clone()).collect());
    let forget: Vec<String> = state
        .monitors
        .iter()
        .filter(|(id, monitor)| monitor.device.is_none() && !now.contains(*id) && !pending.contains(*id) && !state.away.values().any(|away| &away.home == *id) && monitor.held.iter().all(Vec::is_empty))
        .map(|(id, _)| id.clone())
        .collect();
    for id in forget {
        let name = state.monitors.remove(&id).map_or(String::new(), |monitor| monitor.name);
        info!("{name} ({id}) forgotten: no window waits for it any more");
        dirty = true;
    }

    if settled {
        refresh_spots(state, &now);
        for screen in &state.present {
            if let Some(monitor) = state.monitors.get_mut(&screen.id)
                && !state.away.values().any(|away| away.home == screen.id)
            {
                monitor.last_work_area = screen.area;
            }
        }
    }
    state.spots_read_at_last_check = settled;
    state.present_at_last_check = now;
    if dirty {
        save(state);
    }
    notes
}

pub(super) fn try_return(checks_back: u32) -> Option<bool> {
    (BACK_CHECKS..BACK_CHECKS + RETURN_TRIES).contains(&checks_back).then_some(checks_back == BACK_CHECKS + RETURN_TRIES - 1)
}

pub(super) fn layout_of(present: &[Screen]) -> Vec<(String, RECT)> {
    present.iter().map(|screen| (screen.id.clone(), screen.area)).collect()
}

pub(super) fn count_calm(calm: u32, same: bool, tick: bool) -> u32 {
    if !same { 0 } else if tick { calm.saturating_add(1) } else { calm }
}

pub(super) fn is_claim(prev: &str, cur: &str, home: &str, seen: &HashSet<String>, now: &HashSet<String>) -> bool {
    cur != prev && cur != home && seen.contains(prev) && now.contains(prev) && now.contains(cur)
}

pub(super) fn screen_now(state: &State, raw: isize) -> Option<String> {
    if let Some((id, _)) = hidden_on(state, raw) {
        return Some(id);
    }
    let window = HWND(raw as *mut _);
    let hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONULL);
    if hmonitor.is_invalid() {
        return None;
    }
    let device = device_name(hmonitor);
    state.present.iter().find(|screen| screen.device == device).map(|screen| screen.id.clone())
}

pub(super) fn claims(state: &mut State, now: &HashSet<String>) -> bool {
    let list: Vec<(isize, String)> = state.away.iter().map(|(&raw, away)| (raw, away.home.clone())).collect();
    let mut any = false;
    for (raw, home) in list {
        let (Some((prev, _)), Some(cur)) = (state.spots.get(&raw).cloned(), screen_now(state, raw)) else { continue };
        if is_claim(&prev, &cur, &home, &state.present_at_last_check, now) {
            let name = state.present.iter().find(|screen| screen.id == cur).map_or(cur.clone(), |screen| screen.name.clone());
            claim(state, raw, &format!("you moved it to {name}"));
            any = true;
        }
    }
    let held: Vec<(isize, String)> = state.monitors.iter().flat_map(|(id, monitor)| monitor.held.iter().flatten().map(move |&(raw, _)| (raw, id.clone()))).collect();
    for (raw, home) in held {
        let (Some((prev, _)), Some(cur)) = (state.spots.get(&raw).cloned(), screen_now(state, raw)) else { continue };
        if is_claim(&prev, &cur, &home, &state.present_at_last_check, now) {
            for monitor in state.monitors.values_mut() {
                monitor.held.iter_mut().for_each(|l| l.retain(|&(w, _)| w != raw));
            }
            info!("{} stays in view after the resume: you moved it to another screen", who(HWND(raw as *mut _)));
            any = true;
        }
    }
    any
}

pub(super) fn mark_away(state: &mut State, id: &str) -> usize {
    let Some(monitor) = state.monitors.get(id) else { return 0 };
    let hidden: HashSet<isize> = monitor.hidden.iter().flatten().copied().collect();
    let held: HashMap<isize, usize> = monitor.held.iter().enumerate().flat_map(|(workspace, l)| l.iter().map(move |&(raw, _)| (raw, workspace))).collect();
    let active = monitor.active;
    let list: Vec<(isize, Spot)> = state.spots.iter().filter(|(raw, (hidden_on_id, _))| hidden_on_id == id && !hidden.contains(raw)).map(|(&raw, &(_, sp))| (raw, sp)).collect();
    let mut marked = 0;
    for (raw, spot) in list {
        let window = HWND(raw as *mut _);
        if !win::is_window(Some(window)).as_bool() || state.away.contains_key(&raw) {
            continue;
        }
        let pinned = state.pinned.contains(&raw);
        state.away.insert(raw, Away { home: id.to_string(), ws: held.get(&raw).copied().unwrap_or(active), spot, pinned, pid: pid_of(window) });
        marked += 1;
    }
    if marked > 0 {
        info!("{id} disconnected: {} that were in view go back to it when it returns", words(marked));
    }
    marked
}

pub(super) fn fold(state: &mut State, id: &str, notes: &mut Vec<Note>) {
    let Some(main) = state.present.iter().find(|screen| screen.primary).cloned() else {
        return warn!("{id} unplugged, and no main display to take its windows: trying again next check");
    };
    let Ok(shell) = Shell::new() else { return warn!("shell unavailable: {id}'s windows fold at the next check") };
    let (count, main_count) = (settings::get().count_for(id), settings::get().count_for(&main.id));
    let Some(gone) = state.monitors.get_mut(id) else { return };
    let lists = std::mem::replace(&mut gone.hidden, vec![Vec::new(); count]);
    let held = std::mem::replace(&mut gone.held, vec![Vec::new(); count]);
    gone.device = None;
    gone.minimized_by_show_desktop.clear();
    let (from, name) = (gone.last_work_area, gone.name.clone());
    state.gone_for_checks.remove(id);
    let main_active = monitor_mut(state, &main.id).active;
    let (mut show, mut n) = (Vec::new(), 0);
    for (workspace, list) in lists.into_iter().enumerate() {
        for raw in list {
            let window = HWND(raw as *mut _);
            if !win::is_window(Some(window)).as_bool() {
                continue;
            }
            let spot = fold_spot(state.spots.get(&raw), id, || spot_of(window));
            state.away.entry(raw).or_insert(Away { home: id.to_string(), ws: workspace, spot, pinned: false, pid: pid_of(window) });
            if !hung(window)
                && let Err(e) = put(window, Spot { rect: remap(from, main.area, spot.rect), state: spot.state })
            {
                warn!("fold: could not move {}: {e}", who(window));
            }
            state.spots.insert(raw, (main.id.clone(), spot_of(window)));
            match fold_to(workspace, main_count, main_active) {
                FoldTo::Show(_) => show.push(raw),
                FoldTo::Hide(workspace) => monitor_mut(state, &main.id).hidden[workspace].push(raw),
            }
            n += 1;
        }
    }
    let open = |raw: isize, pid: u32| win::is_window(Some(HWND(raw as *mut _))).as_bool() && pid_of(HWND(raw as *mut _)) == pid;
    let spots = &state.spots;
    let aways = held_aways(id, held, open, |raw| fold_spot(spots.get(&raw), id, || spot_of(HWND(raw as *mut _))));
    for (raw, away) in aways {
        state.away.entry(raw).or_insert(away);
        n += 1;
    }
    let (_, stuck) = show_all(show, |raw| uncloak(&shell, raw));
    monitor_mut(state, &main.id).hidden[main_active].extend(stuck);
    let waiting = state.away.values().filter(|away| away.home == id).count();
    info!("{name} ({id}) unplugged: {} it hid moved to {} ({}), {} wait for it", words(n), main.name, main.id, words(waiting));
    if waiting > 0 {
        notes.push(Note {
            device: main.device.clone(),
            id: main.id.clone(),
            active: main_active,
            line: Says::ScreenGone { name: label(state, id), moved: waiting, to: Some(label(state, &main.id)) },
            text: format!("{} unplugged: {} moved here", label(state, id), words(waiting)),
        });
    }
}

pub(super) fn held_aways(id: &str, held: Vec<Vec<(isize, u32)>>, open: impl Fn(isize, u32) -> bool, mut spot: impl FnMut(isize) -> Spot) -> Vec<(isize, Away)> {
    let mut out = Vec::new();
    for (workspace, list) in held.into_iter().enumerate() {
        for (raw, pid) in list.into_iter().filter(|&(raw, pid)| open(raw, pid)) {
            out.push((raw, Away { home: id.to_string(), ws: workspace, spot: spot(raw), pinned: false, pid }));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum FoldTo {
    Show(usize),
    Hide(usize),
}

pub(super) fn fold_to(workspace: usize, main_count: usize, main_active: usize) -> FoldTo {
    let workspace = fold_ws(workspace, main_count);
    if workspace == main_active { FoldTo::Show(workspace) } else { FoldTo::Hide(workspace) }
}

pub(super) fn fold_spot(stored: Option<&(String, Spot)>, id: &str, read: impl FnOnce() -> Spot) -> Spot {
    match stored {
        Some((hidden_on_id, sp)) if hidden_on_id == id => *sp,
        _ => read(),
    }
}

pub(super) fn give_back(state: &mut State, id: &str, last: bool, notes: &mut Vec<Note>) -> bool {
    let Some(screen) = state.present.iter().find(|screen| screen.id == id).cloned() else { return false };
    let Ok(shell) = Shell::new() else {
        warn!("shell unavailable: {}'s windows go back at the next check", screen.name);
        return false;
    };
    let count = settings::get().count_for(id);
    let (saved, active) = {
        let monitor = monitor_mut(state, id);
        (monitor.last_work_area, monitor.active)
    };
    let focused = win::get_foreground_window();
    let unknown = crate::cloak::layout_unknown();
    let allowed = hiding_allowed(state);
    let hold = allowed.is_none();
    let going_home: Vec<GoingHome> = state
        .away
        .iter()
        .filter(|&(&raw, away)| away.home == id && !hung(HWND(raw as *mut _)))
        .map(|(&raw, away)| {
            let (workspace, in_view) = goes_in_view(away, count, active, unknown || hold);
            GoingHome { raw, away: away.clone(), workspace, in_view, hidden: hidden_on(state, raw) }
        })
        .collect();
    let list: Vec<(String, usize, isize)> = going_home.iter().filter(|window| !window.in_view && window.hidden.is_none()).map(|window| (id.to_string(), window.workspace, window.raw)).collect();
    if list_then_save(state, &list).is_err() {
        return false;
    }
    let (mut moved, mut changed, mut focused_hidden) = (0, !list.is_empty(), false);
    for GoingHome { raw, away, workspace, in_view, hidden } in going_home {
        let window = HWND(raw as *mut _);
        let to = home_spot(&away, saved, screen.area);
        let way = way_home(in_view, hidden.is_some(), || screen_now(state, raw).as_deref() == Some(id) && spot_of(window) == to);
        let done = match (way, hidden) {
            (Way::InPlace, _) => Some(false),
            (Way::Move, _) => put_home(window, to).then_some(true),
            (Way::MoveShow, Some((hidden_on_id, hidden_workspace))) => {
                let ok = put_home(window, to) && uncloak(&shell, raw) == Some(true);
                if ok {
                    state.monitors.get_mut(&hidden_on_id).expect("listed").hidden[hidden_workspace].retain(|&x| x != raw);
                }
                ok.then_some(true)
            }
            (Way::MoveRelist, Some((hidden_on_id, hidden_workspace))) => {
                let ok = put_home(window, to);
                if ok {
                    state.monitors.get_mut(&hidden_on_id).expect("listed").hidden[hidden_workspace].retain(|&x| x != raw);
                    monitor_mut(state, id).hidden[workspace].push(raw);
                }
                ok.then_some(true)
            }
            (Way::MoveShow | Way::MoveRelist, None) => None,
            (Way::HideMove, _) => {
                let Some(allowed) = allowed else { continue };
                if let Err(e) = allowed.hide(&shell, window) {
                    if shown_after_failed_hide(&shell, window) {
                        unlist(state, raw);
                    }
                    warn!("return: could not hide {}: {e}", who(window));
                    None
                } else if let Err(e) = put(window, to) {
                    warn!("return: could not move {}: {e}", who(window));
                    if shell.uncloak(window).is_err() {
                        Some(true)
                    } else {
                        unlist(state, raw);
                        None
                    }
                } else {
                    focused_hidden |= window == focused;
                    Some(true)
                }
            }
        };
        if let Some(did) = done {
            let landed = spot_of(window);
            if did {
                info!("return: {} to {}, landed at {}", who(window), to.text(), landed.text());
            }
            state.away.remove(&raw);
            state.spots.insert(raw, (id.to_string(), landed));
            if away.pinned {
                state.pinned.insert(raw);
            } else if hold {
                for monitor in state.monitors.values_mut() {
                    monitor.held.iter_mut().for_each(|l| l.retain(|&(w, _)| w != raw));
                }
                monitor_mut(state, id).held[workspace].push((raw, away.pid));
            }
            moved += did as usize;
            changed = true;
        }
    }
    if focused_hidden {
        let next = app_windows().first().copied().unwrap_or(win::get_shell_window());
        let _ = win::set_foreground_window(next);
    }
    let returning = state.returning.get_mut(id).expect("counted by check_in");
    returning.1 += moved;
    let total = returning.1;
    let left = state.away.values().filter(|away| away.home == id).count();
    if left == 0 || last {
        returning.0 = BACK_CHECKS + RETURN_TRIES;
        let stuck = if left > 0 { format!(", {left} could not be moved") } else { String::new() };
        info!("{} ({id}) is back: {} returned{stuck}", screen.name, words(total));
        if total > 0 || left > 0 {
            notes.push(Note {
                device: screen.device.clone(),
                id: screen.id.clone(),
                active,
                line: Says::ScreenBack { name: label(state, &screen.id), moved: total, left, here: true },
                text: format!("{} is back: {} returned{stuck}", label(state, &screen.id), words(total)),
            });
        }
    }
    changed
}

struct GoingHome {
    raw: RawWindow,
    away: Away,
    workspace: usize,
    in_view: bool,
    hidden: Option<(ScreenId, usize)>,
}

fn put_home(window: HWND, to: Spot) -> bool {
    put(window, to).inspect_err(|e| warn!("return: could not move {}: {e}", who(window))).is_ok()
}

pub(super) fn goes_in_view(away: &Away, count: usize, active: usize, unknown: bool) -> (usize, bool) {
    let workspace = home_ws(away.ws, count);
    (workspace, away.pinned || workspace == active || unknown)
}

pub(super) fn home_spot(away: &Away, saved: RECT, now: RECT) -> Spot {
    Spot { rect: if saved == now { away.spot.rect } else { remap(saved, now, away.spot.rect) }, state: away.spot.state }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Way {
    InPlace,
    Move,
    MoveShow,
    MoveRelist,
    HideMove,
}

pub(super) fn way_home(in_view: bool, hidden: bool, in_place: impl FnOnce() -> bool) -> Way {
    match (in_view, hidden) {
        (true, false) if in_place() => Way::InPlace,
        (true, false) => Way::Move,
        (true, true) => Way::MoveShow,
        (false, true) => Way::MoveRelist,
        (false, false) => Way::HideMove,
    }
}

pub(super) fn remap(from: RECT, to: RECT, rect: RECT) -> RECT {
    if from.right > from.left && from.bottom > from.top { map_rect(from, to, rect) } else { map_rect(to, to, rect) }
}

pub(super) fn refresh_spots(state: &mut State, now: &HashSet<String>) {
    let mut found: Vec<(isize, String)> = Vec::new();
    for window in app_windows() {
        let hmonitor = win::monitor_from_window(window, MONITOR_DEFAULTTONULL);
        if hmonitor.is_invalid() {
            continue;
        }
        let device = device_name(hmonitor);
        if let Some(screen) = state.present.iter().find(|screen| screen.device == device) {
            found.push((window.0 as isize, screen.id.clone()));
        }
    }
    let in_view: HashSet<isize> = found.iter().map(|&(raw, _)| raw).collect();
    for (id, monitor) in &state.monitors {
        found.extend(monitor.hidden.iter().flatten().map(|&raw| (raw, id.clone())));
        found.extend(monitor.held.iter().flatten().filter(|(raw, _)| !in_view.contains(raw)).map(|&(raw, _)| (raw, id.clone())));
    }
    let mut fresh = HashMap::new();
    for (raw, id) in found {
        let old = state.spots.remove(&raw);
        let spot = next_spot(old, id, now, state.away.contains_key(&raw), || spot_of(HWND(raw as *mut _)));
        fresh.insert(raw, spot);
    }
    for (raw, old) in std::mem::take(&mut state.spots) {
        if state.away.contains_key(&raw) && win::is_window(Some(HWND(raw as *mut _))).as_bool() {
            fresh.entry(raw).or_insert(old);
        }
    }
    state.spots = fresh;
}

pub(super) fn next_spot(old: Option<(String, Spot)>, id: String, now: &HashSet<String>, away: bool, read: impl FnOnce() -> Spot) -> (String, Spot) {
    match old {
        Some(old) if !now.contains(&old.0) && !away => old,
        _ => (id, read()),
    }
}

#[cfg(test)]
mod tests;
