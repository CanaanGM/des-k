use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants, UIA_ListItemControlTypeId};

const TILE_NAME_START: &str = "Workspace ";
const TASKBAR_BUTTON_CLASS: &str = "Taskbar.TaskListButtonAutomationPeer";
const APP_ID_START: &str = "Appid: ";

fn is_workspace_tile(element: &IUIAutomationElement) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let role = unsafe { element.CurrentControlType() }.unwrap_or_default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let name = unsafe { element.CurrentName() }.map(|name| name.to_string()).unwrap_or_default();
    role == UIA_ListItemControlTypeId && name.starts_with(TILE_NAME_START)
}

fn center_of(element: &IUIAutomationElement) -> POINT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let rect = unsafe { element.CurrentBoundingRectangle() }.expect("a workspace tile has no place on screen");
    POINT { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 }
}

fn place_of(element: &IUIAutomationElement) -> Option<RECT> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { element.CurrentBoundingRectangle() }.ok()
}

fn is_taskbar_button(element: &IUIAutomationElement) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { element.CurrentClassName() }.is_ok_and(|class| class == TASKBAR_BUTTON_CLASS)
}

fn app_id_of(element: &IUIAutomationElement) -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let id = unsafe { element.CurrentAutomationId() }.map(|id| id.to_string()).unwrap_or_default();
    id.strip_prefix(APP_ID_START).unwrap_or(&id).to_string()
}

fn name_of(element: &IUIAutomationElement) -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { element.CurrentName() }.map(|name| name.to_string()).unwrap_or_default()
}

pub fn app_ids_and_names_of_taskbar_buttons_left_to_right(taskbar: HWND) -> Vec<(String, String)> {
    let mut buttons: Vec<(i32, (String, String))> = parts_of(taskbar)
        .iter()
        .filter(|part| is_taskbar_button(part))
        .filter_map(|button| Some((place_of(button)?.left, (app_id_of(button), name_of(button)))))
        .collect();
    buttons.sort();
    buttons.into_iter().map(|(_, button)| button).collect()
}

pub fn workspace_tile_centers(window: HWND) -> Vec<POINT> {
    parts_of(window).iter().filter(|part| is_workspace_tile(part)).map(center_of).collect()
}

fn parts_of(window: HWND) -> Vec<IUIAutomationElement> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.expect("UI Automation is not available");
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let root = unsafe { automation.ElementFromHandle(window) }.expect("the window does not answer UI Automation");
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let everything = unsafe { automation.CreateTrueCondition() }.expect("UI Automation made no condition");
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let found = unsafe { root.FindAll(TreeScope_Descendants, &everything) }.expect("the window's parts could not be listed");
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let count = unsafe { found.Length() }.expect("the list of parts has no length");
    (0..count)
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        .filter_map(|index| unsafe { found.GetElement(index) }.ok())
        .collect()
}
