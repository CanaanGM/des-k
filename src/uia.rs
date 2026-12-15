use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    System::{
        Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY},
        Ole::{SafeArrayCreateVector, SafeArrayPutElement},
        Variant::{VARIANT, VT_I4, VT_UNKNOWN},
    },
    UI::{
        Accessibility::*,
        WindowsAndMessaging::{CHILDID_SELF, DefWindowProcW, OBJID_CLIENT, WM_GETOBJECT, WM_NCDESTROY, WM_SHOWWINDOW},
    },
};
use windows::core::{BOOL, BSTR, Error, HRESULT, HSTRING, IUnknown, IUnknownImpl, Interface, Result, implement};

#[implement(IRawElementProviderSimple)]
struct Text {
    hwnd: HWND,
    name: String,
}

fn s_ok_with_nothing() -> Error {
    Error::empty()
}

fn ask_the_window() -> VARIANT {
    VARIANT::default()
}

fn not_available() -> Error {
    Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

fn read_only_to_ui_automation() -> Error {
    Error::from(HRESULT(UIA_E_INVALIDOPERATION as i32))
}

fn host_provider(hwnd: HWND) -> Result<IRawElementProviderSimple> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { UiaHostProviderFromHwnd(hwnd) }
}

fn to_screen(hwnd: HWND, client: POINT) -> POINT {
    let mut p = client;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe {
        let _ = ClientToScreen(hwnd, &mut p);
    }
    p
}

impl IRawElementProviderSimple_Impl for Text_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(s_ok_with_nothing())
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(if id == UIA_NamePropertyId {
            VARIANT::from(BSTR::from(self.name.as_str()))
        } else if id == UIA_ControlTypePropertyId {
            VARIANT::from(UIA_TextControlTypeId.0)
        } else if id == UIA_LiveSettingPropertyId {
            VARIANT::from(Polite.0)
        } else if id == UIA_IsKeyboardFocusablePropertyId {
            VARIANT::from(false)
        } else {
            ask_the_window()
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        host_provider(self.hwnd)
    }
}

pub(crate) fn listening() -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { UiaClientsAreListening() }.as_bool()
}

pub(crate) fn notify(h: HWND, text: &str, who: &str, queue: bool) {
    if !listening() {
        return;
    }
    let p: IRawElementProviderSimple = Text { hwnd: h, name: text.to_string() }.into();
    let how = if queue { NotificationProcessing_All } else { NotificationProcessing_MostRecent };
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let shown = unsafe { UiaRaiseNotificationEvent(&p, NotificationKind_Other, how, &BSTR::from(text), &BSTR::from(who)) };
    if let Err(e) = shown {
        warn!("narrator: {who}'s words were not sent ({e})");
    }
}

thread_local! {
    static ANSWER_OF_WINDOW: RefCell<HashMap<isize, IRawElementProviderSimple>> = RefCell::default();
}

fn answer_of(h: HWND, provider: impl FnOnce() -> IRawElementProviderSimple) -> IRawElementProviderSimple {
    ANSWER_OF_WINDOW.with_borrow_mut(|answers| answers.entry(h.0 as isize).or_insert_with(provider).clone())
}

pub(crate) fn let_go(h: HWND) {
    let Some(answer) = ANSWER_OF_WINDOW.with_borrow_mut(|answers| answers.remove(&(h.0 as isize))) else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    if let Err(e) = unsafe { UiaDisconnectProvider(&answer) } {
        warn!("narrator: a closed window's answer was not let go ({e})");
    }
}

fn hides_or_closes(msg: u32, wp: WPARAM) -> bool {
    msg == WM_NCDESTROY || (msg == WM_SHOWWINDOW && wp.0 == 0)
}

pub(crate) fn let_go_when_gone(h: HWND, msg: u32, wp: WPARAM) {
    if hides_or_closes(msg, wp) {
        let_go(h);
    }
}

fn answer_with(h: HWND, wp: WPARAM, lp: LPARAM, provider: impl FnOnce() -> IRawElementProviderSimple) -> LRESULT {
    if lp.0 as i32 != UiaRootObjectId {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        return unsafe { DefWindowProcW(h, WM_GETOBJECT, wp, lp) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { UiaReturnRawElementProvider(h, wp, lp, &answer_of(h, provider)) }
}

pub(crate) fn answer(h: HWND, wp: WPARAM, lp: LPARAM, text: String) -> LRESULT {
    answer_with(h, wp, lp, || Text { hwnd: h, name: text }.into())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Node {
    pub(crate) role: UIA_CONTROLTYPE_ID,
    pub(crate) name: String,
    pub(crate) rect: RECT,
    pub(crate) selected: Option<bool>,
    pub(crate) kids: Vec<Node>,
    pub(crate) help: String,
    pub(crate) greyed: bool,
    pub(crate) focusable: bool,
    pub(crate) focused: bool,
    pub(crate) toggled: Option<bool>,
    pub(crate) value: Option<String>,
}

pub(crate) type Tree = Arc<Mutex<Node>>;

fn read_without_waiting<R>(tree: &Tree, path: &[usize], f: impl FnOnce(&Node) -> R) -> Result<R> {
    let root = tree.try_lock().map_err(|_| not_available())?;
    let mut n = &*root;
    for &i in path {
        n = n.kids.get(i).ok_or_else(not_available)?;
    }
    Ok(f(n))
}

fn provider_for(hwnd: HWND, tree: &Tree, path: Vec<usize>) -> IRawElementProviderFragment {
    if path.is_empty() { Root { hwnd, tree: tree.clone() }.into() } else { Elem { hwnd, tree: tree.clone(), path }.into() }
}

fn deepest_under(n: &Node, x: i32, y: i32, path: &mut Vec<usize>) {
    for (i, k) in n.kids.iter().enumerate() {
        let r = k.rect;
        if x >= r.left && x < r.right && y >= r.top && y < r.bottom {
            path.push(i);
            return deepest_under(k, x, y, path);
        }
    }
}

fn property(n: &Node, id: UIA_PROPERTY_ID) -> VARIANT {
    if id == UIA_NamePropertyId {
        VARIANT::from(BSTR::from(n.name.as_str()))
    } else if id == UIA_ControlTypePropertyId {
        VARIANT::from(n.role.0)
    } else if id == UIA_HelpTextPropertyId && !n.help.is_empty() {
        VARIANT::from(BSTR::from(n.help.as_str()))
    } else if id == UIA_IsEnabledPropertyId {
        VARIANT::from(!n.greyed)
    } else if id == UIA_IsKeyboardFocusablePropertyId {
        VARIANT::from(n.focusable)
    } else if id == UIA_HasKeyboardFocusPropertyId {
        VARIANT::from(n.focused)
    } else {
        ask_the_window()
    }
}

fn focus_path(n: &Node, path: &mut Vec<usize>) -> bool {
    if n.focused {
        return true;
    }
    for (i, k) in n.kids.iter().enumerate() {
        path.push(i);
        if focus_path(k, path) {
            return true;
        }
        path.pop();
    }
    false
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    hwnd: HWND,
    tree: Tree,
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        Err(s_ok_with_nothing())
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        read_without_waiting(&self.tree, &[], |n| property(n, id))
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        host_provider(self.hwnd)
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let kids = read_without_waiting(&self.tree, &[], |n| n.kids.len())?;
        let to = if kids == 0 {
            return Err(s_ok_with_nothing());
        } else if d == NavigateDirection_FirstChild {
            0
        } else if d == NavigateDirection_LastChild {
            kids - 1
        } else {
            return Err(s_ok_with_nothing());
        };
        Ok(provider_for(self.hwnd, &self.tree, vec![to]))
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd, tree: self.tree.clone() }.into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let origin = to_screen(self.hwnd, POINT::default());
        let mut path = vec![];
        read_without_waiting(&self.tree, &[], |n| deepest_under(n, x as i32 - origin.x, y as i32 - origin.y, &mut path))?;
        Ok(provider_for(self.hwnd, &self.tree, path))
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let mut path = vec![];
        match read_without_waiting(&self.tree, &[], |n| focus_path(n, &mut path))? {
            true if !path.is_empty() => Ok(provider_for(self.hwnd, &self.tree, path)),
            _ => Err(s_ok_with_nothing()),
        }
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, ISelectionItemProvider, ISelectionProvider, IToggleProvider, IValueProvider)]
struct Elem {
    hwnd: HWND,
    tree: Tree,
    path: Vec<usize>,
}

impl Elem_Impl {
    fn parent(&self) -> IRawElementProviderFragment {
        provider_for(self.hwnd, &self.tree, self.path[..self.path.len() - 1].to_vec())
    }
}

impl IRawElementProviderSimple_Impl for Elem_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let (item, list, toggle, value) = read_without_waiting(&self.tree, &self.path, |n| (n.selected.is_some(), n.kids.iter().any(|k| k.selected.is_some()), n.toggled.is_some(), n.value.is_some()))?;
        let me: IRawElementProviderSimple = self.to_interface();
        let has = (id == UIA_SelectionItemPatternId && item) || (id == UIA_SelectionPatternId && list) || (id == UIA_TogglePatternId && toggle) || (id == UIA_ValuePatternId && value);
        if has { me.cast() } else { Err(s_ok_with_nothing()) }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        read_without_waiting(&self.tree, &self.path, |n| property(n, id))
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        Err(s_ok_with_nothing())
    }
}

impl IRawElementProviderFragment_Impl for Elem_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (up, last) = self.path.split_at(self.path.len() - 1);
        let siblings = read_without_waiting(&self.tree, up, |n| n.kids.len())?;
        let kids = read_without_waiting(&self.tree, &self.path, |n| n.kids.len())?;
        let with = |i: usize| [up, &[i]].concat();
        let down = |i: usize| [&self.path[..], &[i]].concat();
        let to = if d == NavigateDirection_Parent {
            return Ok(self.parent());
        } else if d == NavigateDirection_NextSibling && last[0] + 1 < siblings {
            with(last[0] + 1)
        } else if d == NavigateDirection_PreviousSibling && last[0] > 0 {
            with(last[0] - 1)
        } else if d == NavigateDirection_FirstChild && kids > 0 {
            down(0)
        } else if d == NavigateDirection_LastChild && kids > 0 {
            down(kids - 1)
        } else {
            return Err(s_ok_with_nothing());
        };
        Ok(provider_for(self.hwnd, &self.tree, to))
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let path_counted_from_one = self.path.iter().map(|&i| i as i32 + 1);
        let ids: Vec<i32> = std::iter::once(UiaAppendRuntimeId as i32).chain(path_counted_from_one).collect();
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        let a = unsafe { SafeArrayCreateVector(VT_I4, 0, ids.len() as u32) };
        for (i, v) in ids.iter().enumerate() {
            // why unsafe: https://canaangm.github.io/des-k/code.html#com
            unsafe { SafeArrayPutElement(a, &(i as i32), (v as *const i32).cast())? };
        }
        Ok(a)
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = read_without_waiting(&self.tree, &self.path, |n| n.rect)?;
        let p = to_screen(self.hwnd, POINT { x: r.left, y: r.top });
        Ok(UiaRect { left: p.x as f64, top: p.y as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { hwnd: self.hwnd, tree: self.tree.clone() }.into())
    }
}

impl ISelectionItemProvider_Impl for Elem_Impl {
    fn Select(&self) -> Result<()> {
        Err(read_only_to_ui_automation())
    }

    fn AddToSelection(&self) -> Result<()> {
        Err(read_only_to_ui_automation())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(read_only_to_ui_automation())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        read_without_waiting(&self.tree, &self.path, |n| BOOL::from(n.selected == Some(true)))
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        self.parent().cast()
    }
}

impl IToggleProvider_Impl for Elem_Impl {
    fn Toggle(&self) -> Result<()> {
        Err(read_only_to_ui_automation())
    }

    fn ToggleState(&self) -> Result<ToggleState> {
        read_without_waiting(&self.tree, &self.path, |n| if n.toggled == Some(true) { ToggleState_On } else { ToggleState_Off })
    }
}

impl IValueProvider_Impl for Elem_Impl {
    fn SetValue(&self, _: &windows::core::PCWSTR) -> Result<()> {
        Err(read_only_to_ui_automation())
    }

    fn Value(&self) -> Result<BSTR> {
        read_without_waiting(&self.tree, &self.path, |n| BSTR::from(n.value.as_deref().unwrap_or("")))
    }

    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(BOOL(1))
    }
}

impl ISelectionProvider_Impl for Elem_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let chosen = read_without_waiting(&self.tree, &self.path, |n| n.kids.iter().position(|k| k.selected == Some(true)))?;
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        let a = unsafe { SafeArrayCreateVector(VT_UNKNOWN, 0, chosen.is_some() as u32) };
        if let Some(i) = chosen {
            let p: IUnknown = provider_for(self.hwnd, &self.tree, [&self.path[..], &[i]].concat()).cast()?;
            // why unsafe: https://canaangm.github.io/des-k/code.html#com
            unsafe { SafeArrayPutElement(a, &0, p.as_raw())? };
        }
        Ok(a)
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(BOOL(0))
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}

pub(crate) fn raise(h: HWND, tree: &Tree, path: &[usize], event: UIA_EVENT_ID, who: &str) {
    if !listening() {
        return;
    }
    let raised = provider_for(h, tree, path.to_vec()).cast::<IRawElementProviderSimple>().and_then(|p| {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe { UiaRaiseAutomationEvent(&p, event) }
    });
    if let Err(e) = raised {
        warn!("narrator: {who}'s event {} was not sent ({e})", event.0);
    }
}

pub(crate) fn focus_moved(h: HWND, tree: &Tree, who: &str) {
    let mut path = vec![];
    if tree.try_lock().is_ok_and(|n| focus_path(&n, &mut path)) && !path.is_empty() {
        raise(h, tree, &path, UIA_AutomationFocusChangedEventId, who);
    }
}

pub(crate) fn answer_tree(h: HWND, wp: WPARAM, lp: LPARAM, tree: &Tree) -> LRESULT {
    answer_with(h, wp, lp, || Root { hwnd: h, tree: tree.clone() }.into())
}

pub(crate) fn name_control(h: HWND, name: &str) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let named = unsafe { CoCreateInstance::<_, IAccPropServices>(&CLSID_AccPropServices, None, CLSCTX_INPROC_SERVER) }.and_then(|s| {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe { s.SetHwndPropStr(h, OBJID_CLIENT.0 as u32, CHILDID_SELF, PROPID_ACC_NAME, &HSTRING::from(name)) }
    });
    if let Err(e) = named {
        warn!("narrator: could not name the text box \"{name}\" ({e})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(raw: isize) -> HWND {
        HWND(raw as *mut _)
    }

    fn fresh(raw: isize) -> IRawElementProviderSimple {
        Text { hwnd: window(raw), name: format!("window {raw}") }.into()
    }

    #[test]
    fn a_window_hands_out_one_answer_until_it_lets_go_so_clients_never_pile_up_answers() {
        let first = answer_of(window(0x10), || fresh(0x10));
        let again = answer_of(window(0x10), || fresh(0x10));
        assert_eq!(first.as_raw(), again.as_raw(), "a second question gets the same answer");
        let_go(window(0x10));
        let after = answer_of(window(0x10), || fresh(0x10));
        assert_ne!(first.as_raw(), after.as_raw(), "after letting go, the window answers anew");
        let_go(window(0x10));
    }

    #[test]
    fn each_window_keeps_its_own_answer() {
        let one = answer_of(window(0x20), || fresh(0x20));
        let other = answer_of(window(0x30), || fresh(0x30));
        assert_ne!(one.as_raw(), other.as_raw());
        let_go(window(0x20));
        assert_eq!(answer_of(window(0x30), || fresh(0x30)).as_raw(), other.as_raw(), "letting one window go leaves the other's answer");
        let_go(window(0x30));
    }

    #[test]
    fn a_window_lets_go_when_it_hides_or_closes_and_not_when_it_shows() {
        assert!(hides_or_closes(WM_NCDESTROY, WPARAM(0)));
        assert!(hides_or_closes(WM_SHOWWINDOW, WPARAM(0)));
        assert!(!hides_or_closes(WM_SHOWWINDOW, WPARAM(1)));
        assert!(!hides_or_closes(WM_GETOBJECT, WPARAM(0)));
    }
}
