use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
    System::{
        Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        Variant::VARIANT,
    },
    UI::{
        Accessibility::*,
        WindowsAndMessaging::{EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect, WS_EX_LAYOUTRTL},
    },
};
use windows::core::{BOOL, BSTR, Result};

const MAIN_TASKBAR: &str = "Shell_TrayWnd";
const OTHER_TASKBAR: &str = "Shell_SecondaryTrayWnd";
const BUTTON_CLASS: &str = "Taskbar.TaskListButtonAutomationPeer";
const APP_ID_PREFIX: &str = "Appid: ";
const WAIT_FOR_A_READING: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button {
    pub app_id: String,
    pub name: String,
}

struct Ask {
    monitor: isize,
    answer: Sender<Result<Vec<Button>>>,
}

pub struct Reading {
    answer: Receiver<Result<Vec<Button>>>,
    asked_at: Instant,
}

static STILL_READING: AtomicBool = AtomicBool::new(false);

pub fn start() {
    let _ = ask(HMONITOR::default());
}

pub fn ask(monitor: HMONITOR) -> Option<Reading> {
    if STILL_READING.swap(true, Ordering::AcqRel) {
        info!("taskbar: the last reading is not back yet, the buttons keep the order known so far");
        return None;
    }
    let (answer, waits) = channel();
    let sent = reader().is_some_and(|reader| reader.send(Ask { monitor: monitor.0 as isize, answer }).is_ok());
    if !sent {
        STILL_READING.store(false, Ordering::Release);
        return None;
    }
    Some(Reading { answer: waits, asked_at: Instant::now() })
}

impl Reading {
    pub fn wait(self) -> Option<Vec<Button>> {
        let left = WAIT_FOR_A_READING.saturating_sub(self.asked_at.elapsed());
        match self.answer.recv_timeout(left) {
            Ok(Ok(buttons)) => Some(buttons),
            Ok(Err(e)) => {
                warn!("taskbar: could not read its buttons ({e}), they keep the order known so far");
                None
            }
            Err(_) => {
                info!("taskbar: not read within {} ms, its buttons keep the order known so far", WAIT_FOR_A_READING.as_millis());
                None
            }
        }
    }
}

fn reader() -> Option<&'static Sender<Ask>> {
    static READER: OnceLock<Option<Sender<Ask>>> = OnceLock::new();
    READER
        .get_or_init(|| {
            let (asks, asked) = channel();
            let started = std::thread::Builder::new().name("taskbar".into()).spawn(move || answer_until_des_k_ends(&asked));
            started.inspect_err(|e| warn!("taskbar: no thread to read it, its buttons may come back in another order: {e}")).ok().map(|_| asks)
        })
        .as_ref()
}

fn answer_until_des_k_ends(asked: &Receiver<Ask>) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut automation = None;
    while let Ok(Ask { monitor, answer }) = asked.recv() {
        let read = buttons_on(HMONITOR(monitor as *mut _), &mut automation);
        STILL_READING.store(false, Ordering::Release);
        let _ = answer.send(read);
    }
}

fn buttons_on(monitor: HMONITOR, automation: &mut Option<Finder>) -> Result<Vec<Button>> {
    let Some(taskbar) = taskbar_of(monitor) else { return Ok(Vec::new()) };
    let finder = match automation {
        Some(finder) => finder,
        None => automation.insert(Finder::new()?),
    };
    let mut placed = finder.buttons_in(taskbar)?;
    let direction = direction_of(taskbar);
    placed.sort_by_key(|(place, _)| direction.position(place));
    Ok(placed.into_iter().map(|(_, button)| button).collect())
}

fn taskbar_of(monitor: HMONITOR) -> Option<HWND> {
    let taskbars: Vec<(HWND, String)> = top_level().into_iter().map(|window| (window, class_of(window))).filter(|(_, class)| class == MAIN_TASKBAR || class == OTHER_TASKBAR).collect();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let on_this_screen = taskbars.iter().find(|(window, _)| unsafe { MonitorFromWindow(*window, MONITOR_DEFAULTTONEAREST) } == monitor);
    on_this_screen.or_else(|| taskbars.iter().find(|(_, class)| class == MAIN_TASKBAR)).map(|&(window, _)| window)
}

fn top_level() -> Vec<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe extern "system" fn push(window: HWND, found: LPARAM) -> BOOL {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { (*(found.0 as *mut Vec<HWND>)).push(window) };
        BOOL(1)
    }
    let mut found = Vec::new();
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let _ = unsafe { EnumWindows(Some(push), LPARAM(&mut found as *mut _ as isize)) };
    found
}

fn class_of(window: HWND) -> String {
    let mut utf16 = [0u16; 64];
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let length = unsafe { GetClassNameW(window, &mut utf16) };
    String::from_utf16_lossy(&utf16[..length.max(0) as usize])
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Direction {
    LeftToRight,
    RightToLeft,
    TopDown,
}

impl Direction {
    fn position(self, place: &RECT) -> i32 {
        match self {
            Direction::LeftToRight => place.left,
            Direction::RightToLeft => -place.right,
            Direction::TopDown => place.top,
        }
    }
}

fn direction_of(taskbar: HWND) -> Direction {
    let mut area = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let _ = unsafe { GetWindowRect(taskbar, &mut area) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let mirrored = unsafe { GetWindowLongPtrW(taskbar, GWL_EXSTYLE) } as u32 & WS_EX_LAYOUTRTL.0 != 0;
    match () {
        _ if area.bottom - area.top > area.right - area.left => Direction::TopDown,
        _ if mirrored => Direction::RightToLeft,
        _ => Direction::LeftToRight,
    }
}

struct Finder {
    automation: IUIAutomation,
    is_a_button: IUIAutomationCondition,
    name_id_and_place: IUIAutomationCacheRequest,
}

impl Finder {
    fn new() -> Result<Self> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe {
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let is_a_button = automation.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(BSTR::from(BUTTON_CLASS)))?;
            let name_id_and_place = automation.CreateCacheRequest()?;
            for property in [UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId] {
                name_id_and_place.AddProperty(property)?;
            }
            name_id_and_place.SetAutomationElementMode(AutomationElementMode_None)?;
            Ok(Finder { automation, is_a_button, name_id_and_place })
        }
    }

    fn buttons_in(&self, taskbar: HWND) -> Result<Vec<(RECT, Button)>> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe {
            let root = self.automation.ElementFromHandle(taskbar)?;
            let found = match root.FindAllBuildCache(TreeScope_Descendants, &self.is_a_button, &self.name_id_and_place) {
                Err(e) if e.code().is_ok() => return Ok(Vec::new()),
                answer => answer?,
            };
            let mut buttons = Vec::new();
            for index in 0..found.Length()? {
                let element = found.GetElement(index)?;
                let place = element.CachedBoundingRectangle()?;
                if place.right > place.left {
                    let id = element.CachedAutomationId()?.to_string();
                    buttons.push((place, Button { app_id: id.strip_prefix(APP_ID_PREFIX).unwrap_or_default().to_string(), name: element.CachedName()?.to_string() }));
                }
            }
            Ok(buttons)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub raw: isize,
    pub app_id: String,
    pub title: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Order {
    pub on_the_taskbar: Vec<isize>,
    pub not_found: Vec<isize>,
}

pub fn order_of(windows: &[Window], buttons: &[Button]) -> Order {
    let mut taken = vec![false; buttons.len()];
    let mut place_of: Vec<Option<usize>> = vec![None; windows.len()];
    let mut longest_title_first: Vec<usize> = (0..windows.len()).collect();
    longest_title_first.sort_by_key(|&at| std::cmp::Reverse(windows[at].title.len()));
    for at in longest_title_first {
        let window = &windows[at];
        let says_its_title = |button: &Button| !window.title.trim().is_empty() && button.name.trim().starts_with(window.title.trim());
        let of_its_app = own_buttons(window, buttons);
        let own = (0..buttons.len()).filter(|index| of_its_app.is_empty() || of_its_app.contains(index));
        if let Some(index) = own.into_iter().find(|&index| !taken[index] && says_its_title(&buttons[index])) {
            taken[index] = true;
            place_of[at] = Some(index);
        }
    }
    for (at, window) in windows.iter().enumerate().filter(|(at, _)| place_of[*at].is_none()).collect::<Vec<_>>() {
        let of_its_app = own_buttons(window, buttons);
        let free = of_its_app.iter().copied().find(|&index| !taken[index]);
        if let Some(index) = free {
            taken[index] = true;
        }
        place_of[at] = free.or(of_its_app.last().copied());
    }
    let mut placed: Vec<(usize, isize)> = windows.iter().zip(&place_of).filter_map(|(window, place)| Some(((*place)?, window.raw))).collect();
    placed.sort_by_key(|&(place, _)| place);
    Order {
        on_the_taskbar: placed.into_iter().map(|(_, raw)| raw).collect(),
        not_found: windows.iter().zip(&place_of).filter(|(_, place)| place.is_none()).map(|(window, _)| window.raw).collect(),
    }
}

fn own_buttons(window: &Window, buttons: &[Button]) -> Vec<usize> {
    if window.app_id.is_empty() {
        return Vec::new();
    }
    (0..buttons.len()).filter(|&index| buttons[index].app_id.to_lowercase() == window.app_id.to_lowercase()).collect()
}

#[cfg(test)]
mod tests;
