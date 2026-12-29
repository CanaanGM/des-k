use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, AtomicU8, AtomicU32, Ordering};
use windows::{
    Win32::{
        Foundation::{E_NOINTERFACE, E_NOTIMPL, E_UNEXPECTED, HWND},
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, IServiceProvider},
            SystemInformation::GetTickCount,
        },
        UI::{
            Shell::{ITaskbarList, TaskbarList},
            WindowsAndMessaging::IsWindow,
        },
    },
    core::{Error, GUID, HRESULT, IUnknown, Interface, Result},
};

static CLOAKED_BY_US: Mutex<Vec<isize>> = Mutex::new(Vec::new());

pub fn adopt_cloaked(window: HWND) {
    remember_cloak(window, true);
}

pub fn cloaked_by_us() -> Vec<isize> {
    CLOAKED_BY_US.try_lock().map(|windows| windows.clone()).unwrap_or_default()
}

fn remember_cloak(window: HWND, cloaked: bool) {
    let mut windows = CLOAKED_BY_US.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    windows.retain(|&listed| listed != window.0 as isize && still_open(listed));
    if cloaked {
        windows.push(window.0 as isize);
    }
}

fn still_open(raw_window: isize) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindow(Some(HWND(raw_window as *mut _))) }.as_bool()
}

static SET_CLOAK_CALLS: AtomicU32 = AtomicU32::new(0);
static LAYOUT_MISMATCHES: AtomicU32 = AtomicU32::new(0);
const MISMATCHES_THAT_MEAN_SET_CLOAK_IS_REFUSED: u32 = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HidingOff {
    UnknownLayout(RefusedId, HRESULT),
    LayoutCheckKeepsFailing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RefusedId {
    ViewCollection,
    View,
}

pub fn why_hiding_is_off() -> Option<HidingOff> {
    let never_cloaked = SET_CLOAK_CALLS.load(Ordering::Relaxed) == 0;
    let mismatches = LAYOUT_MISMATCHES.load(Ordering::Relaxed);
    match LAYOUT.state() {
        UNKNOWN_COLLECTION => Some(HidingOff::UnknownLayout(RefusedId::ViewCollection, LAYOUT.refusal())),
        UNKNOWN_VIEW => Some(HidingOff::UnknownLayout(RefusedId::View, LAYOUT.refusal())),
        _ if never_cloaked && mismatches >= MISMATCHES_THAT_MEAN_SET_CLOAK_IS_REFUSED => Some(HidingOff::LayoutCheckKeepsFailing),
        _ => None,
    }
}

pub fn layout_unknown() -> bool {
    matches!(LAYOUT.state(), UNKNOWN_COLLECTION | UNKNOWN_VIEW)
}

pub fn check_at_start(windows: &[HWND]) {
    let shell = match Shell::new() {
        Ok(shell) => shell,
        Err(error) => return info!("cloak: shell not ready ({error}), the first hide checks the layout"),
    };
    if layout_unknown() || LAYOUT.state() == KNOWN {
        return;
    }
    if !windows.iter().any(|&window| shell.application_view(window).is_ok() || layout_unknown()) {
        info!("cloak: no window to check the layout on yet, the first hide checks it");
    }
}

#[cfg(debug_assertions)]
pub fn pretend_layout_unknown() {
    settle_layout_and_log(UNKNOWN_VIEW, E_NOINTERFACE);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum IdAnswer {
    Known,
    Unknown,
    TryAgain,
}

fn what_id_answer_means(answer: HRESULT) -> IdAnswer {
    match answer {
        _ if answer.is_ok() => IdAnswer::Known,
        E_NOINTERFACE | E_NOTIMPL => IdAnswer::Unknown,
        _ => IdAnswer::TryAgain,
    }
}

const UNCHECKED: u8 = 0;
const KNOWN: u8 = 1;
const UNKNOWN_COLLECTION: u8 = 2;
const UNKNOWN_VIEW: u8 = 3;

const NO_COLLECTION_REFUSAL_YET: u32 = 0;
const MS_BETWEEN_COLLECTION_REFUSALS: u32 = 1000;

struct Layout {
    state: AtomicU8,
    refusal: AtomicI32,
    first_collection_refusal_tick: AtomicU32,
}

impl Layout {
    const fn new() -> Self {
        Self {
            state: AtomicU8::new(UNCHECKED),
            refusal: AtomicI32::new(0),
            first_collection_refusal_tick: AtomicU32::new(NO_COLLECTION_REFUSAL_YET),
        }
    }

    fn state(&self) -> u8 {
        self.state.load(Ordering::Acquire)
    }

    fn refusal(&self) -> HRESULT {
        HRESULT(self.refusal.load(Ordering::Acquire))
    }

    fn settle_once(&self, to: u8, answer: HRESULT) -> bool {
        if self.state() != UNCHECKED {
            return false;
        }
        if to != KNOWN {
            self.refusal.store(answer.0, Ordering::Release);
        }
        self.state.compare_exchange(UNCHECKED, to, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    fn collection_refused_at(&self, answer: HRESULT, tick: u32) -> bool {
        let first = self.first_collection_refusal_tick.load(Ordering::Relaxed);
        if first == NO_COLLECTION_REFUSAL_YET {
            self.first_collection_refusal_tick.store(tick.max(1), Ordering::Relaxed);
            return false;
        }
        tick.wrapping_sub(first) >= MS_BETWEEN_COLLECTION_REFUSALS && self.settle_once(UNKNOWN_COLLECTION, answer)
    }

    fn collection_answered(&self) {
        self.first_collection_refusal_tick.store(NO_COLLECTION_REFUSAL_YET, Ordering::Relaxed);
    }
}

static LAYOUT: Layout = Layout::new();

fn settle_layout_and_log(to: u8, answer: HRESULT) -> bool {
    let settled = LAYOUT.settle_once(to, answer);
    if settled {
        log_layout();
    }
    settled
}

fn log_layout() {
    let build = crate::log::windows_build();
    match why_hiding_is_off() {
        Some(HidingOff::UnknownLayout(refused, answer)) => {
            let what = if refused == RefusedId::View { "view" } else { "view collection" };
            error!("cloak: {build} refused the {what} id ({:#010X}): des-k does not know this Windows, switching hides nothing until des-k is updated", answer.0 as u32);
        }
        _ => info!("cloak: {build} confirmed the view id, hiding is on"),
    }
}

fn unknown_layout_error() -> Error {
    Error::new(E_NOINTERFACE, "unknown Windows layout")
}

fn ticks_now() -> u32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { GetTickCount() }
}

const CLSID_IMMERSIVE_SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const IID_VIEW_COLLECTION: GUID = GUID::from_u128(0x1841C6D7_4F9D_42C0_AF41_8747538F10E5);
const IID_APPLICATION_VIEW: GUID = GUID::from_u128(0x372E1D3B_38D3_42E4_A15B_8AB2B178F513);

const SLOT_COLLECTION_GET_VIEW_FOR_HWND: usize = 6;
const SLOT_VIEW_GET_THUMBNAIL_WINDOW: usize = 9;
const SLOT_VIEW_SET_CLOAK: usize = 12;
const SLOT_VIEW_SET_SHOW_IN_SWITCHERS: usize = 28;

const CLOAK_TYPE_DEFAULT: u32 = 1;
const CLOAK_ON: i32 = 2;
const CLOAK_OFF: i32 = 0;
const OUT_OF_SWITCHERS: i32 = 0;

// why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
unsafe fn vtable_slot(object: *mut c_void, index: usize) -> *const c_void {
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    unsafe { *(*(object as *const *const *const c_void)).add(index) }
}

fn view_for_window(collection: &IUnknown, window: HWND) -> Result<IUnknown> {
    let mut view = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    unsafe {
        let get_view_for_hwnd: extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT =
            std::mem::transmute(vtable_slot(collection.as_raw(), SLOT_COLLECTION_GET_VIEW_FOR_HWND));
        get_view_for_hwnd(collection.as_raw(), window, &mut view).ok()?;
        Ok(IUnknown::from_raw(view))
    }
}

fn thumbnail_window_is(view: &IUnknown, window: HWND) -> bool {
    let mut thumbnail_window = HWND::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    let answer = unsafe {
        let get_thumbnail_window: extern "system" fn(*mut c_void, *mut HWND) -> HRESULT =
            std::mem::transmute(vtable_slot(view.as_raw(), SLOT_VIEW_GET_THUMBNAIL_WINDOW));
        get_thumbnail_window(view.as_raw(), &mut thumbnail_window)
    };
    answer.is_ok() && thumbnail_window == window
}

fn call_set_cloak(view: &IUnknown, cloak: i32) -> Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    unsafe {
        let set_cloak: extern "system" fn(*mut c_void, u32, i32) -> HRESULT =
            std::mem::transmute(vtable_slot(view.as_raw(), SLOT_VIEW_SET_CLOAK));
        set_cloak(view.as_raw(), CLOAK_TYPE_DEFAULT, cloak).ok()
    }
}

fn call_set_show_in_switchers(view: &IUnknown, show: i32) -> HRESULT {
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    unsafe {
        let set_show_in_switchers: extern "system" fn(*mut c_void, i32) -> HRESULT =
            std::mem::transmute(vtable_slot(view.as_raw(), SLOT_VIEW_SET_SHOW_IN_SWITCHERS));
        set_show_in_switchers(view.as_raw(), show)
    }
}

fn leave_alt_tab_until_shown(view: &IUnknown, window: HWND) {
    let answer = call_set_show_in_switchers(view, OUT_OF_SWITCHERS);
    let left_with_its_cloak_as_ordinary_windows_do = answer == E_NOTIMPL;
    if answer.is_err() && !left_with_its_cloak_as_ordinary_windows_do {
        warn!("cloak: {:?} may stay in Alt+Tab while hidden ({:#010X})", window.0, answer.0 as u32);
    }
}

pub struct Shell {
    view_collection: Option<IUnknown>,
    taskbar: ITaskbarList,
}

impl Shell {
    pub fn new() -> Result<Self> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        let service_provider: IServiceProvider = unsafe { CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_ALL)? };
        let view_collection = if layout_unknown() { None } else { open_view_collection(&service_provider)? };
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        let taskbar: ITaskbarList = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_ALL)? };
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe { taskbar.HrInit()? };
        Ok(Self { view_collection, taskbar })
    }

    pub fn cloak(&self, window: HWND) -> Result<()> {
        self.set_cloak_and_taskbar_button(window, true)
    }

    pub fn adopt_cloaked(&self, window: HWND) {
        adopt_cloaked(window);
        match self.view_with_known_slots(window) {
            Ok(view) => leave_alt_tab_until_shown(&view, window),
            Err(_) if layout_unknown() => {}
            Err(error) => warn!("cloak: {:?} may stay in Alt+Tab while hidden: {error}", window.0),
        }
    }

    pub fn uncloak(&self, window: HWND) -> Result<()> {
        self.set_cloak_and_taskbar_button(window, false)
    }

    fn set_cloak_and_taskbar_button(&self, window: HWND, cloak: bool) -> Result<()> {
        self.set_cloak(window, cloak)?;
        remember_cloak(window, cloak);
        self.update_taskbar_button(window, cloak)
    }

    fn update_taskbar_button(&self, window: HWND, cloaked: bool) -> Result<()> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        unsafe {
            if cloaked { self.taskbar.DeleteTab(window) } else { self.taskbar.AddTab(window) }
        }
    }

    fn set_cloak(&self, window: HWND, cloak: bool) -> Result<()> {
        let view = self.view_with_known_slots(window)?;
        SET_CLOAK_CALLS.fetch_add(1, Ordering::Relaxed);
        call_set_cloak(&view, if cloak { CLOAK_ON } else { CLOAK_OFF })?;
        if cloak {
            leave_alt_tab_until_shown(&view, window);
        }
        Ok(())
    }

    fn view_with_known_slots(&self, window: HWND) -> Result<IUnknown> {
        let view = self.application_view(window)?;
        if !thumbnail_window_is(&view, window) {
            LAYOUT_MISMATCHES.fetch_add(1, Ordering::Relaxed);
            return Err(Error::new(E_UNEXPECTED, "IApplicationView layout mismatch"));
        }
        Ok(view)
    }

    fn application_view(&self, window: HWND) -> Result<IUnknown> {
        let Some(collection) = self.view_collection.as_ref().filter(|_| !layout_unknown()) else {
            return Err(unknown_layout_error());
        };
        let view = view_for_window(collection, window)?;
        let mut application_view = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
        let answer = unsafe { view.query(&IID_APPLICATION_VIEW, &mut application_view) };
        match what_id_answer_means(answer) {
            IdAnswer::Known if !application_view.is_null() => {
                settle_layout_and_log(KNOWN, answer);
                // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
                Ok(unsafe { IUnknown::from_raw(application_view) })
            }
            IdAnswer::Unknown if settle_layout_and_log(UNKNOWN_VIEW, answer) || layout_unknown() => Err(unknown_layout_error()),
            IdAnswer::Unknown => {
                LAYOUT_MISMATCHES.fetch_add(1, Ordering::Relaxed);
                Err(Error::new(answer, "this window's view refused the IApplicationView id"))
            }
            _ => Err(answer.into()),
        }
    }
}

fn open_view_collection(service_provider: &IServiceProvider) -> Result<Option<IUnknown>> {
    let mut collection = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
    let answer = unsafe {
        (service_provider.vtable().QueryService)(service_provider.as_raw(), &IID_VIEW_COLLECTION, &IID_VIEW_COLLECTION, &mut collection)
    };
    match what_id_answer_means(answer) {
        IdAnswer::Known if !collection.is_null() => {
            LAYOUT.collection_answered();
            // why unsafe: https://canaangm.github.io/des-k/code.html#undocumented-view
            Ok(Some(unsafe { IUnknown::from_raw(collection) }))
        }
        IdAnswer::Unknown if LAYOUT.collection_refused_at(answer, ticks_now()) => {
            log_layout();
            Ok(None)
        }
        _ => Err(Error::from(answer)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_VIEW_YET: HRESULT = HRESULT(0x8002802Bu32 as i32);
    const CLASS_NOT_REGISTERED_WHILE_EXPLORER_IS_DOWN: HRESULT = HRESULT(0x80040154u32 as i32);

    #[test]
    fn only_a_refused_id_turns_hiding_off_so_a_passing_failure_never_does() {
        assert_eq!(what_id_answer_means(HRESULT(0)), IdAnswer::Known);
        assert_eq!(what_id_answer_means(E_NOINTERFACE), IdAnswer::Unknown, "a known service asked for an id it lacks");
        assert_eq!(what_id_answer_means(E_NOTIMPL), IdAnswer::Unknown, "QueryService for a service id it never heard of");
        let passing_failures = [NO_VIEW_YET, CLASS_NOT_REGISTERED_WHILE_EXPLORER_IS_DOWN, HRESULT(0x80004005u32 as i32), HRESULT(0x800706BAu32 as i32)];
        for answer in passing_failures {
            assert_eq!(what_id_answer_means(answer), IdAnswer::TryAgain, "{:#010X}", answer.0 as u32);
        }
    }

    #[test]
    fn the_layout_is_decided_once_so_one_odd_window_never_turns_hiding_off() {
        let known = Layout::new();
        assert!(known.settle_once(KNOWN, HRESULT(0)));
        assert!(!known.settle_once(UNKNOWN_VIEW, E_NOINTERFACE));
        assert!(!known.collection_refused_at(E_NOTIMPL, 1000) && !known.collection_refused_at(E_NOTIMPL, 5000));
        assert_eq!(known.state(), KNOWN);
        let unknown = Layout::new();
        assert!(unknown.settle_once(UNKNOWN_VIEW, E_NOINTERFACE));
        assert!(!unknown.settle_once(KNOWN, HRESULT(0)));
        assert!(!unknown.settle_once(UNKNOWN_COLLECTION, E_NOTIMPL));
        assert_eq!((unknown.state(), unknown.refusal()), (UNKNOWN_VIEW, E_NOINTERFACE));
    }

    #[test]
    fn the_collection_must_be_refused_twice_a_second_apart_so_a_slow_explorer_is_not_a_new_windows() {
        let refused_twice = Layout::new();
        assert!(!refused_twice.collection_refused_at(E_NOTIMPL, 10_000));
        assert!(!refused_twice.collection_refused_at(E_NOTIMPL, 10_999));
        assert_eq!(refused_twice.state(), UNCHECKED);
        assert!(refused_twice.collection_refused_at(E_NOTIMPL, 11_000));
        assert_eq!((refused_twice.state(), refused_twice.refusal()), (UNKNOWN_COLLECTION, E_NOTIMPL));
        let answered_in_between = Layout::new();
        assert!(!answered_in_between.collection_refused_at(E_NOTIMPL, 10_000));
        answered_in_between.collection_answered();
        assert!(!answered_in_between.collection_refused_at(E_NOTIMPL, 12_000));
        assert_eq!(answered_in_between.state(), UNCHECKED);
        let across_tick_count_wrap = Layout::new();
        assert!(!across_tick_count_wrap.collection_refused_at(E_NOTIMPL, u32::MAX - 500));
        assert!(across_tick_count_wrap.collection_refused_at(E_NOTIMPL, 600));
    }

    #[test]
    fn interface_ids_are_written_twice_so_a_slip_that_would_strand_hidden_windows_fails() {
        let view = GUID::from_values(0x372E1D3B, 0x38D3, 0x42E4, [0xA1, 0x5B, 0x8A, 0xB2, 0xB1, 0x78, 0xF5, 0x13]);
        let collection = GUID::from_values(0x1841C6D7, 0x4F9D, 0x42C0, [0xAF, 0x41, 0x87, 0x47, 0x53, 0x8F, 0x10, 0xE5]);
        assert_eq!(IID_APPLICATION_VIEW, view);
        assert_eq!(IID_VIEW_COLLECTION, collection);
    }
}
