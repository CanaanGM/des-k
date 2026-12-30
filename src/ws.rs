use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::{
        Dwm::DWMWA_CLOAKED,
        Gdi::{HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW},
    },
    System::Com::CLSCTX_ALL,
    UI::{
        Shell::{IVirtualDesktopManager, VirtualDesktopManager},
        WindowsAndMessaging::*,
    },
};
use windows::core::BOOL;

use crate::cloak::Shell;
use crate::indicator::{self, Card, Line as Says};
use crate::restore::{Entry, Fp, Pick};
use crate::{keys, settings};

pub(crate) mod alone;
mod buttons;
pub(crate) mod focus;
pub(crate) mod moves;
pub(crate) mod pause;
pub(crate) mod rearrange;
pub(crate) mod restore;
pub(crate) mod rules;
pub(crate) mod screens;
pub(crate) mod store;
pub(crate) mod switch;
pub(crate) mod views;
mod win;

use buttons::*;
use focus::*;
use moves::*;
use pause::*;
use restore::*;
use rules::*;
use screens::*;
use store::*;
use switch::*;
use views::*;

const FOLLOW_COOLDOWN_MS: u64 = 1000;
const IGNORE_FOCUS_OF_RESTORED_WINDOW_FOR: Duration = Duration::from_secs(2);
const GONE_CHECKS: u32 = 10;
const WAKE_GONE_CHECKS: u32 = 30;
const WAKE_GRACE: Duration = Duration::from_secs(30);
const BACK_CHECKS: u32 = 2;
const RETURN_TRIES: u32 = 10;
const SETTLE_CHECKS: u32 = 3;
const WATCH_RULE_MOVED_WINDOW_FOR: Duration = Duration::from_secs(2);
const MOST_PUT_BACKS_OF_RULE_MOVED_WINDOW: u8 = 3;
const TASKBAR_AS_DES_K_LEFT_IT_FOR: Duration = Duration::from_millis(700);
const HOLD_FOR: Duration = Duration::from_secs(10);
const RECLOAKS: u8 = 3;
const NEW_RETRY: Duration = Duration::from_millis(15);
const NEW_TRIES: u32 = 66;

type ScreenId = String;
type RawWindow = isize;
type Pid = u32;
type WindowsTopFirst = Vec<RawWindow>;
type HeldPerWorkspace = Vec<Vec<(RawWindow, Pid)>>;

struct Monitor {
    active: usize,
    hidden: Vec<WindowsTopFirst>,
    held: HeldPerWorkspace,
    last_follow: Option<Instant>,
    last_switch: Option<(Instant, usize)>,
    minimized_by_show_desktop: WindowsTopFirst,
    device: Option<String>,
    last_work_area: RECT,
    name: String,
}

impl Monitor {
    fn empty_for(id: &str) -> Self {
        Self::with_workspaces(settings::get().count_for(id))
    }

    fn with_workspaces(count: usize) -> Self {
        Monitor {
            active: 0,
            hidden: vec![Vec::new(); count],
            held: vec![Vec::new(); count],
            last_follow: None,
            last_switch: None,
            minimized_by_show_desktop: Vec::new(),
            device: None,
            last_work_area: RECT::default(),
            name: String::new(),
        }
    }

    fn back_target(&self, count: usize) -> Option<usize> {
        self.last_switch.map(|(_, workspace_left)| workspace_left).filter(|&workspace| workspace < count && workspace != self.active)
    }

    fn of_present(screen: &Screen) -> Self {
        Monitor { device: Some(screen.device.clone()), last_work_area: screen.area, name: screen.name.clone(), ..Self::empty_for(&screen.id) }
    }

    fn set_workspace_count(&mut self, count: usize) -> WindowsTopFirst {
        self.move_held_of_removed_workspaces_to_last(count);
        if self.hidden.len() <= count {
            self.hidden.resize(count, Vec::new());
            return vec![];
        }
        let last = count - 1;
        let hidden_on_removed: Vec<RawWindow> = self.hidden.drain(count..).flatten().collect();
        self.last_switch = self.last_switch.filter(|&(_, workspace_left)| workspace_left < count);
        if self.active < count {
            self.hidden[last].extend(hidden_on_removed);
            return vec![];
        }
        self.active = last;
        shown_changed();
        self.hidden[last].drain(..).chain(hidden_on_removed).collect()
    }

    fn move_held_of_removed_workspaces_to_last(&mut self, count: usize) {
        if self.held.len() > count {
            let held_on_removed: Vec<(RawWindow, Pid)> = self.held.drain(count..).flatten().collect();
            self.held[count - 1].extend(held_on_removed);
        }
        self.held.resize(count, Vec::new());
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Spot {
    pub rect: RECT,
    pub state: char,
}

impl Spot {
    fn text(&self) -> String {
        let rect = self.rect;
        format!("{} {} {} {} {}", rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top, self.state)
    }

    fn parse(fields: &[&str]) -> Option<Spot> {
        let [left, top, width, height, state_letter] = fields else { return None };
        let number = |text: &str| text.parse::<i32>().ok();
        let (left, top, width, height) = (number(left)?, number(top)?, number(width)?, number(height)?);
        let state = state_letter.chars().next().filter(|letter| state_letter.len() == 1 && "nxm".contains(*letter))?;
        let written_with_a_size = width > 0 || height > 0;
        written_with_a_size.then_some(Spot { rect: RECT { left, top, right: left + width, bottom: top + height }, state })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Away {
    home: ScreenId,
    ws: usize,
    spot: Spot,
    pinned: bool,
    pid: Pid,
}

#[derive(Default)]
struct State {
    monitors: HashMap<ScreenId, Monitor>,
    logon: Option<(u64, i64)>,
    running_restore: Option<Restore>,
    hidden_by_restore_at: HashMap<RawWindow, Instant>,
    last_stay_send: Option<(RawWindow, Instant)>,
    gone_for_checks: HashMap<ScreenId, u32>,
    present: Vec<Screen>,
    present_at_last_check: HashSet<ScreenId>,
    away: HashMap<RawWindow, Away>,
    spots: HashMap<RawWindow, (ScreenId, Spot)>,
    returning: HashMap<ScreenId, (u32, usize)>,
    layout_at_last_check: Vec<(ScreenId, RECT)>,
    checks_layout_held: u32,
    spots_read_at_last_check: bool,
    pinned: HashSet<RawWindow>,
    cached_app_names: HashMap<(RawWindow, Pid), String>,
    taskbar_order: Vec<RawWindow>,
    flashed_while_hidden: HashSet<RawWindow>,
    shown_once_while_rules_exist: HashSet<(RawWindow, Pid)>,
    moved_by_rule: HashMap<RawWindow, RuleMoved>,
    hidden_by_rule: HashMap<RawWindow, RuleHidden>,
    last_acted_on: Option<ScreenId>,
    paused: bool,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn monitor_mut<'a>(state: &'a mut State, id: &str) -> &'a mut Monitor {
    let screen = state.present.iter().find(|screen| screen.id == id);
    state.monitors.entry(id.to_string()).or_insert_with(|| screen.map_or_else(|| Monitor::empty_for(id), Monitor::of_present))
}

fn screen_id_of(state: &mut State, device: &str) -> ScreenId {
    if !state.present.iter().any(|screen| screen.device == device) {
        state.present = screen_ids();
        shown_changed();
    }
    state.present.iter().find(|screen| screen.device == device).map_or_else(|| device.to_string(), |screen| screen.id.clone())
}

fn hmonitor_of(state: &State, id: &str) -> Option<HMONITOR> {
    state.present.iter().find(|screen| screen.id == id).and_then(|screen| monitor_named(&screen.device))
}

fn label(state: &State, id: &str) -> String {
    label_by(&settings::get(), state, id)
}

fn label_by(current: &settings::Settings, state: &State, id: &str) -> String {
    if let Some(rename) = current.screen_rename(id) {
        return rename.to_string();
    }
    let Some(screen) = state.present.iter().find(|screen| screen.id == id) else {
        return state.monitors.get(id).map_or_else(|| id.to_string(), |monitor| monitor.name.clone());
    };
    let name = windows_name(screen);
    let twins_left_to_right: Vec<&Screen> = state.present.iter().filter(|other| other.name == screen.name && current.screen_rename(&other.id).is_none()).collect();
    match twins_left_to_right.iter().position(|twin| twin.id == screen.id) {
        Some(place) if twins_left_to_right.len() > 1 => format!("{name} #{}", place + 1),
        _ => name,
    }
}

fn lock_state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests;
