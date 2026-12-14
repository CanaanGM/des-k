use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants, UIA_ListItemControlTypeId};

const TILE_NAME_START: &str = "Workspace ";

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

pub fn workspace_tile_centers(window: HWND) -> Vec<POINT> {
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
        .filter(is_workspace_tile)
        .map(|tile| center_of(&tile))
        .collect()
}
