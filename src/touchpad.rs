use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::{
    Devices::HumanInterfaceDevice::*,
    Foundation::{HANDLE, HWND, LPARAM, LRESULT, NTSTATUS, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::*, WindowsAndMessaging::*},
};
use windows::core::{PCWSTR, w};

use crate::settings::{self, Motion};

pub const WM_GESTURE: u32 = WM_APP + 8;
pub const WM_TOUCHPADS_CHANGED: u32 = WM_APP + 9;
const CLASS: PCWSTR = w!("des-k-touchpad");
const TAP_ENDS_WITHIN: Duration = Duration::from_millis(250);
const TAP_MOVES_AT_MOST_MM: f64 = 3.0;
const GESTURE_FINGERS: RangeInclusive<usize> = 3..=4;
const SECOND_GO_TIMER: usize = 1;
const WM_DROP_WAITING_GESTURE: u32 = WM_APP + 1;
const ASSUMED_WIDTH_MM: f64 = 100.0;
const ASSUMED_HEIGHT_MM: f64 = 60.0;

const GENERIC_DESKTOP: u16 = 0x01;
const X_POSITION: u16 = 0x30;
const Y_POSITION: u16 = 0x31;
const BUTTON: u16 = 0x09;
const DIGITIZER: u16 = 0x0D;
const TOUCH_PAD: u16 = 0x05;
const TIP_SWITCH: u16 = 0x42;
const CONFIDENCE: u16 = 0x47;
const CONTACT_COUNT: u16 = 0x54;
const SCAN_TIME: u16 = 0x56;
const CENTIMETERS: u32 = 1;
const INCHES: u32 = 3;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static READER_WINDOW: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy)]
struct WaitingForSecondGo {
    fingers: usize,
    motion: Motion,
    once_rule: Option<settings::Gesture>,
}

#[derive(Clone, Copy)]
struct Axis {
    logical_min: i32,
    mm_per_unit: f64,
}

impl Axis {
    fn to_mm(self, units: u32) -> f64 {
        (units as i32 - self.logical_min) as f64 * self.mm_per_unit
    }
}

#[derive(Default)]
struct FrameAcrossReports {
    scan_time: u32,
    contacts_expected: usize,
    contacts_read: usize,
    fingers_down_mm: Vec<(f64, f64)>,
    button_pressed: bool,
}

#[derive(Default)]
struct Touch {
    most_fingers: usize,
    fingers_last_frame: usize,
    mean_last_frame_mm: (f64, f64),
    start_mm: (f64, f64),
    swiped: bool,
    first_finger_at: Option<Instant>,
    drifted_past_a_tap: bool,
    button_pressed: bool,
}

struct Pad {
    report_description: Vec<u8>,
    finger_slot_collections: Vec<u16>,
    x: Axis,
    y: Axis,
    frame: FrameAcrossReports,
    touch: Touch,
}

struct HidReports {
    kind: u32,
    device: HANDLE,
    count: usize,
    size_each: usize,
}

thread_local! {
    static PADS_SEEN: RefCell<HashMap<isize, Option<Pad>>> = RefCell::default();
    static RAW_INPUT_IN_U64S: RefCell<Vec<u64>> = RefCell::default();
    static WAITING_GESTURE: Cell<Option<WaitingForSecondGo>> = const { Cell::new(None) };
}

fn succeeded(status: NTSTATUS) -> bool {
    status == HIDP_STATUS_SUCCESS
}

fn description_pointer(report_description: &[u8]) -> PHIDP_PREPARSED_DATA {
    PHIDP_PREPARSED_DATA(report_description.as_ptr() as isize)
}

fn usage_value(description: PHIDP_PREPARSED_DATA, report: &mut [u8], page: u16, collection: u16, usage: u16) -> Option<u32> {
    let mut value = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    succeeded(unsafe { HidP_GetUsageValue(HidP_Input, page, Some(collection), usage, &mut value, description, report) }).then_some(value)
}

fn mm_per_unit(caps: &HIDP_VALUE_CAPS) -> Option<f64> {
    let exponent = match (caps.UnitsExp & 0xF) as i32 {
        nibble if nibble >= 8 => nibble - 16,
        nibble => nibble,
    };
    let mm_per_unit_of_system = match caps.Units & 0xF {
        CENTIMETERS => 10.0,
        INCHES => 25.4,
        _ => return None,
    };
    let (logical, physical) = (caps.LogicalMax - caps.LogicalMin, caps.PhysicalMax - caps.PhysicalMin);
    (logical > 0 && physical > 0).then(|| physical as f64 * 10f64.powi(exponent) * mm_per_unit_of_system / logical as f64)
}

fn device_info(device: HANDLE) -> RID_DEVICE_INFO {
    let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut size = info.cbSize;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_DEVICEINFO, Some((&mut info as *mut RID_DEVICE_INFO).cast()), &mut size) };
    info
}

fn report_description(device: HANDLE) -> Option<Vec<u8>> {
    let mut size = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut size) };
    let mut description = vec![0u8; size as usize];
    if size == 0 {
        return None;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let wrote = unsafe { GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, Some(description.as_mut_ptr().cast()), &mut size) };
    (wrote != u32::MAX).then_some(description)
}

fn value_caps(report_description: &[u8]) -> Option<Vec<HIDP_VALUE_CAPS>> {
    let description = description_pointer(report_description);
    let mut caps = HIDP_CAPS::default();
    let mut count = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    if succeeded(unsafe { HidP_GetCaps(description, &mut caps) }) {
        count = caps.NumberInputValueCaps;
    }
    let mut value_caps = vec![HIDP_VALUE_CAPS::default(); count as usize];
    if count == 0 {
        return None;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    if !succeeded(unsafe { HidP_GetValueCaps(HidP_Input, value_caps.as_mut_ptr(), &mut count, description) }) {
        return None;
    }
    value_caps.truncate(count as usize);
    Some(value_caps)
}

fn finger_slots_and_axes(value_caps: &[HIDP_VALUE_CAPS]) -> (Vec<u16>, Option<&HIDP_VALUE_CAPS>, Option<&HIDP_VALUE_CAPS>) {
    let mut finger_slot_collections = vec![];
    let (mut x, mut y) = (None, None);
    for caps in value_caps {
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let usage = unsafe { if caps.IsRange { caps.Anonymous.Range.UsageMin } else { caps.Anonymous.NotRange.Usage } };
        match (caps.UsagePage, usage) {
            (GENERIC_DESKTOP, X_POSITION) => {
                finger_slot_collections.push(caps.LinkCollection);
                x = Some(caps);
            }
            (GENERIC_DESKTOP, Y_POSITION) => y = Some(caps),
            _ => {}
        }
    }
    finger_slot_collections.sort();
    finger_slot_collections.dedup();
    (finger_slot_collections, x, y)
}

fn read_pad(device: HANDLE) -> Result<Pad, String> {
    let info = device_info(device);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let (vendor, product) = unsafe { (info.Anonymous.hid.dwVendorId, info.Anonymous.hid.dwProductId) };
    let Some(report_description) = report_description(device) else {
        return Err(format!("touchpad {vendor:04x}:{product:04x}: no report description, no gestures from it"));
    };
    let Some(value_caps) = value_caps(&report_description) else {
        return Err(format!("touchpad {vendor:04x}:{product:04x}: unreadable report description, no gestures from it"));
    };
    let (finger_slot_collections, x, y) = finger_slots_and_axes(&value_caps);
    let (Some(x), Some(y)) = (x, y) else {
        return Err(format!("touchpad {vendor:04x}:{product:04x}: reports no finger positions, no gestures from it"));
    };
    if x.LogicalMax <= x.LogicalMin || y.LogicalMax <= y.LogicalMin {
        return Err(format!("touchpad {vendor:04x}:{product:04x}: empty position range, no gestures from it"));
    }
    let (width_units, height_units) = ((x.LogicalMax - x.LogicalMin) as f64, (y.LogicalMax - y.LogicalMin) as f64);
    let (x_mm, y_mm) = match (mm_per_unit(x), mm_per_unit(y)) {
        (Some(x_mm), Some(y_mm)) => (x_mm, y_mm),
        _ => {
            info!("touchpad {vendor:04x}:{product:04x}: no usable size in its description, assuming 100 × 60 mm");
            (ASSUMED_WIDTH_MM / width_units, ASSUMED_HEIGHT_MM / height_units)
        }
    };
    info!("touchpad {vendor:04x}:{product:04x}, {:.0} × {:.0} mm, {} finger slots", width_units * x_mm, height_units * y_mm, finger_slot_collections.len());
    Ok(Pad {
        report_description,
        finger_slot_collections,
        x: Axis { logical_min: x.LogicalMin, mm_per_unit: x_mm },
        y: Axis { logical_min: y.LogicalMin, mm_per_unit: y_mm },
        frame: FrameAcrossReports::default(),
        touch: Touch::default(),
    })
}

fn read_the_first_time(pads: &mut HashMap<isize, Option<Pad>>, device: HANDLE) {
    pads.entry(device.0 as isize).or_insert_with(|| read_pad(device).map_err(|why| warn!("{why}")).ok());
}

fn is_precision_touchpad(device: HANDLE) -> bool {
    let info = device_info(device);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let (page, usage) = unsafe { (info.Anonymous.hid.usUsagePage, info.Anonymous.hid.usUsage) };
    page == DIGITIZER && usage == TOUCH_PAD
}

fn precision_touchpads() -> Vec<HANDLE> {
    let entry_size = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetRawInputDeviceList(None, &mut count, entry_size) };
    let mut devices = vec![RAWINPUTDEVICELIST::default(); count as usize];
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    if unsafe { GetRawInputDeviceList(Some(devices.as_mut_ptr()), &mut count, entry_size) } == u32::MAX {
        count = 0;
    }
    devices.iter().take(count as usize).filter(|device| device.dwType == RIM_TYPEHID).map(|device| device.hDevice).filter(|&device| is_precision_touchpad(device)).collect()
}

pub fn present() -> bool {
    !precision_touchpads().is_empty()
}

fn read_every_touchpad() {
    let devices = precision_touchpads();
    if devices.is_empty() {
        info!("no precision touchpad found: no touchpad gestures");
    }
    PADS_SEEN.with_borrow_mut(|pads| {
        for device in devices {
            read_the_first_time(pads, device);
        }
    });
}

impl FrameAcrossReports {
    fn start_new_frame(&mut self, scan_time: u32, contacts: usize) {
        self.scan_time = scan_time;
        self.contacts_expected = contacts;
        self.contacts_read = 0;
        self.fingers_down_mm.clear();
        self.button_pressed = false;
    }

    fn continues_at(&self, scan_time: u32) -> bool {
        self.contacts_read < self.contacts_expected && self.scan_time == scan_time
    }
}

fn button_pressed(description: PHIDP_PREPARSED_DATA, report: &mut [u8]) -> bool {
    let mut buttons = [0u16; 4];
    let mut count = buttons.len() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    succeeded(unsafe { HidP_GetUsages(HidP_Input, BUTTON, Some(0), buttons.as_mut_ptr(), &mut count, description, report) }) && count > 0
}

fn touching_finger_mm(description: PHIDP_PREPARSED_DATA, report: &mut [u8], collection: u16, x: Axis, y: Axis) -> Option<(f64, f64)> {
    let mut usages = [0u16; 8];
    let mut count = usages.len() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    if !succeeded(unsafe { HidP_GetUsages(HidP_Input, DIGITIZER, Some(collection), usages.as_mut_ptr(), &mut count, description, report) }) {
        return None;
    }
    let on = &usages[..(count as usize).min(usages.len())];
    let touching_and_not_a_palm = on.contains(&TIP_SWITCH) && on.contains(&CONFIDENCE);
    if !touching_and_not_a_palm {
        return None;
    }
    let (Some(x_units), Some(y_units)) = (usage_value(description, report, GENERIC_DESKTOP, collection, X_POSITION), usage_value(description, report, GENERIC_DESKTOP, collection, Y_POSITION)) else {
        return None;
    };
    Some((x.to_mm(x_units), y.to_mm(y_units)))
}

impl Pad {
    fn read_report(&mut self, report: &mut [u8]) -> Option<(usize, Motion)> {
        let description = description_pointer(&self.report_description);
        let contact_count = usage_value(description, report, DIGITIZER, 0, CONTACT_COUNT).unwrap_or(0) as usize;
        let scan_time = usage_value(description, report, DIGITIZER, 0, SCAN_TIME).unwrap_or(0);
        let frame = &mut self.frame;
        if contact_count > 0 {
            frame.start_new_frame(scan_time, contact_count);
        } else if !frame.continues_at(scan_time) {
            return None;
        }
        frame.button_pressed |= button_pressed(description, report);
        let slots_with_live_contacts = self.finger_slot_collections.len().min(frame.contacts_expected - frame.contacts_read);
        for &collection in &self.finger_slot_collections[..slots_with_live_contacts] {
            frame.contacts_read += 1;
            if let Some(finger) = touching_finger_mm(description, report, collection, self.x, self.y) {
                frame.fingers_down_mm.push(finger);
            }
        }
        if frame.contacts_read < frame.contacts_expected {
            return None;
        }
        self.touch.frame(&frame.fingers_down_mm, frame.button_pressed)
    }
}

fn direction(dx: f64, dy: f64) -> Motion {
    let (sideways, leftward, away_from_you) = (dx.abs() > dy.abs(), dx < 0.0, dy < 0.0);
    match (sideways, leftward, away_from_you) {
        (true, true, _) => Motion::Left,
        (true, false, _) => Motion::Right,
        (false, _, true) => Motion::Up,
        (false, _, false) => Motion::Down,
    }
}

impl Touch {
    fn frame(&mut self, fingers_down_mm: &[(f64, f64)], button_pressed: bool) -> Option<(usize, Motion)> {
        let fingers = fingers_down_mm.len();
        self.button_pressed |= button_pressed;
        if fingers == 0 {
            return self.end_as_tap_or_nothing();
        }
        if self.fingers_last_frame == 0 {
            self.first_finger_at = Some(Instant::now());
        }
        let mean = (fingers_down_mm.iter().map(|finger| finger.0).sum::<f64>() / fingers as f64, fingers_down_mm.iter().map(|finger| finger.1).sum::<f64>() / fingers as f64);
        let more_fingers_than_ever = fingers > self.most_fingers;
        let mean_jumped = fingers != self.fingers_last_frame;
        if more_fingers_than_ever {
            self.start_mm = mean;
        } else if mean_jumped {
            self.start_mm.0 += mean.0 - self.mean_last_frame_mm.0;
            self.start_mm.1 += mean.1 - self.mean_last_frame_mm.1;
        }
        self.most_fingers = self.most_fingers.max(fingers);
        self.fingers_last_frame = fingers;
        self.mean_last_frame_mm = mean;
        let (dx, dy) = (mean.0 - self.start_mm.0, mean.1 - self.start_mm.1);
        self.drifted_past_a_tap |= dx.hypot(dy) > TAP_MOVES_AT_MOST_MM;
        if self.swiped || !GESTURE_FINGERS.contains(&self.most_fingers) {
            return None;
        }
        let (along, across) = (dx.abs().max(dy.abs()), dx.abs().min(dy.abs()));
        if along < settings::get().swipe_mm as f64 || along < 2.0 * across {
            return None;
        }
        self.swiped = true;
        Some((self.most_fingers, direction(dx, dy)))
    }

    fn end_as_tap_or_nothing(&mut self) -> Option<(usize, Motion)> {
        let quick = self.first_finger_at.is_some_and(|at| at.elapsed() <= TAP_ENDS_WITHIN);
        let tap = quick && !self.swiped && !self.drifted_past_a_tap && !self.button_pressed && GESTURE_FINGERS.contains(&self.most_fingers);
        let fingers = self.most_fingers;
        *self = Touch::default();
        tap.then_some((fingers, Motion::Tap))
    }
}

fn post_to_main(message: u32, wparam: usize) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe {
        let _ = PostThreadMessageW(MAIN_THREAD.load(Ordering::Relaxed), message, WPARAM(wparam), LPARAM(0));
    }
}

fn post_rule(fingers: usize, motion: Motion, rule: Option<settings::Gesture>) {
    let Some(gesture) = rule else {
        return info!("gesture {fingers} {} → no rule", motion.word());
    };
    info!("gesture {gesture} → {}", gesture.action);
    post_to_main(WM_GESTURE, crate::gestures::pack(gesture.fingers, gesture.motion, gesture.times));
}

fn stop_second_go_timer(reader: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe {
        let _ = KillTimer(Some(reader), SECOND_GO_TIMER);
    }
}

fn wait_for_second_go(reader: HWND, waiting: WaitingForSecondGo) {
    WAITING_GESTURE.set(Some(waiting));
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { SetTimer(Some(reader), SECOND_GO_TIMER, settings::get().twice_ms, None) };
}

fn recognized(reader: HWND, fingers: usize, motion: Motion) {
    if crate::keys::paused() {
        return;
    }
    if let Err(why) = crate::setup::windows_off() {
        return info!("gesture {fingers} {} → skipped, Windows' {why}", motion.word());
    }
    let (once_rule, twice_rule) = settings::rules_for(fingers, motion);
    if let Some(waiting) = WAITING_GESTURE.take() {
        stop_second_go_timer(reader);
        if (waiting.fingers, waiting.motion) == (fingers, motion) {
            return post_rule(fingers, motion, twice_rule);
        }
        post_rule(waiting.fingers, waiting.motion, waiting.once_rule);
    }
    match twice_rule {
        None => post_rule(fingers, motion, once_rule),
        Some(_) => wait_for_second_go(reader, WaitingForSecondGo { fingers, motion, once_rule }),
    }
}

fn no_second_go_in_time(reader: HWND) {
    stop_second_go_timer(reader);
    if let Some(waiting) = WAITING_GESTURE.take() {
        post_rule(waiting.fingers, waiting.motion, waiting.once_rule);
    }
}

fn read_raw_input(buffer: &mut Vec<u64>, input: HRAWINPUT) -> Option<u32> {
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetRawInputData(input, RID_INPUT, None, &mut size, header_size) };
    buffer.resize((size as usize).max(size_of::<RAWINPUT>()).div_ceil(8), 0);
    if size == 0 {
        return None;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let wrote = unsafe { GetRawInputData(input, RID_INPUT, Some(buffer.as_mut_ptr().cast()), &mut size, header_size) };
    (wrote != u32::MAX).then_some(size)
}

fn hid_reports(buffer: &[u64]) -> HidReports {
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let raw = unsafe { &*(buffer.as_ptr() as *const RAWINPUT) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let hid = unsafe { &raw.data.hid };
    HidReports { kind: raw.header.dwType, device: raw.header.hDevice, count: hid.dwCount as usize, size_each: hid.dwSizeHid as usize }
}

fn report_bytes<'a>(buffer: &'a mut [u64], written: u32, hid: &HidReports) -> Option<&'a mut [u8]> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let bytes = unsafe { std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8) };
    let start = std::mem::offset_of!(RAWINPUT, data) + std::mem::offset_of!(RAWHID, bRawData);
    let every_report_fits = |reports: &&mut [u8]| hid.size_each > 0 && hid.count.checked_mul(hid.size_each).is_some_and(|total| total <= reports.len());
    bytes.get_mut(start..written as usize).filter(every_report_fits)
}

fn gestures_in(buffer: &mut Vec<u64>, input: HRAWINPUT) -> Vec<(usize, Motion)> {
    let Some(written) = read_raw_input(buffer, input) else { return vec![] };
    let hid = hid_reports(buffer);
    if hid.kind != RIM_TYPEHID.0 {
        return vec![];
    }
    let Some(reports) = report_bytes(buffer, written, &hid) else { return vec![] };
    PADS_SEEN.with_borrow_mut(|pads| {
        read_the_first_time(pads, hid.device);
        let Some(Some(pad)) = pads.get_mut(&(hid.device.0 as isize)) else {
            return vec![];
        };
        reports.chunks_exact_mut(hid.size_each).take(hid.count).filter_map(|report| pad.read_report(report)).collect()
    })
}

fn on_input(reader: HWND, input: HRAWINPUT) {
    if !settings::get().touchpad_enabled {
        return;
    }
    let gestures = RAW_INPUT_IN_U64S.with_borrow_mut(|buffer| gestures_in(buffer, input));
    for (fingers, motion) in gestures {
        recognized(reader, fingers, motion);
    }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
unsafe extern "system" fn on_reader_message(reader: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_INPUT => on_input(reader, HRAWINPUT(lparam.0 as _)),
        WM_DROP_WAITING_GESTURE => {
            stop_second_go_timer(reader);
            WAITING_GESTURE.take();
        }
        WM_TIMER if wparam.0 == SECOND_GO_TIMER => no_second_go_in_time(reader),
        WM_INPUT_DEVICE_CHANGE if wparam.0 as u32 == GIDC_ARRIVAL => {
            PADS_SEEN.with_borrow_mut(|pads| read_the_first_time(pads, HANDLE(lparam.0 as _)));
            post_to_main(WM_TOUCHPADS_CHANGED, 0);
        }
        WM_INPUT_DEVICE_CHANGE if wparam.0 as u32 == GIDC_REMOVAL => {
            PADS_SEEN.with_borrow_mut(|pads| pads.remove(&lparam.0));
            post_to_main(WM_TOUCHPADS_CHANGED, 0);
        }
        _ => {}
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { DefWindowProcW(reader, message, wparam, lparam) }
}

pub fn spawn(main_thread: u32) {
    MAIN_THREAD.store(main_thread, Ordering::Relaxed);
    if !settings::get().touchpad_enabled {
        info!("touchpad gestures off ([touchpad] enabled = false)");
        return;
    }
    start();
}

pub fn drop_waiting_gesture() {
    let raw_window = READER_WINDOW.load(Ordering::Relaxed);
    if raw_window != 0 {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        unsafe {
            let _ = PostMessageW(Some(HWND(raw_window as *mut _)), WM_DROP_WAITING_GESTURE, WPARAM(0), LPARAM(0));
        }
    }
}

fn create_reader_window() -> Option<HWND> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(module) = (unsafe { GetModuleHandleW(None) }) else {
        error!("touchpad: no module handle, no gestures");
        return None;
    };
    let class = WNDCLASSW { lpfnWndProc: Some(on_reader_message), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&class) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    match unsafe { CreateWindowExW(Default::default(), CLASS, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None) } {
        Ok(reader) => Some(reader),
        Err(error) => {
            error!("touchpad: no window, no gestures: {error}");
            None
        }
    }
}

fn hear_touchpads(reader: HWND) -> bool {
    let device = RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: TOUCH_PAD, dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwndTarget: reader };
    // why unsafe: https://canaangm.github.io/des-k/code.html#input
    if let Err(error) = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) } {
        error!("touchpad: raw input not registered, no gestures: {error}");
        return false;
    }
    true
}

pub fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    let read_gestures = || {
        let Some(reader) = create_reader_window() else { return };
        READER_WINDOW.store(reader.0 as isize, Ordering::Relaxed);
        read_every_touchpad();
        if hear_touchpads(reader) {
            crate::keys::dispatch_this_threads_messages();
        }
    };
    std::thread::Builder::new().name("touchpad".into()).spawn(read_gestures).expect("touchpad thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_fingers_with_mean_at(x_mm: f64) -> Vec<(f64, f64)> {
        (0..4).map(|finger| (x_mm - 7.5 + 5.0 * finger as f64, 30.0)).collect()
    }

    #[test]
    fn a_finger_flickering_mid_swipe_keeps_the_distance_so_far_so_swipes_never_come_late_or_never() {
        let mut touch = Touch::default();
        assert_eq!(touch.frame(&four_fingers_with_mean_at(10.0), false), None);
        assert_eq!(touch.frame(&four_fingers_with_mean_at(20.0), false), None);
        let one_finger_out_for_a_frame = &four_fingers_with_mean_at(21.0)[..3];
        assert_eq!(touch.frame(one_finger_out_for_a_frame, false), None);
        let back_but_the_moves_while_out_are_lost = four_fingers_with_mean_at(22.0);
        assert_eq!(touch.frame(&back_but_the_moves_while_out_are_lost, false), None);
        let swipe_mm_counted_in_all = four_fingers_with_mean_at(28.0);
        assert_eq!(touch.frame(&swipe_mm_counted_in_all, false), Some((4, Motion::Right)));
    }

    #[test]
    fn fingers_landing_one_by_one_are_not_a_swipe_though_the_mean_jumps_as_each_lands() {
        let mut touch = Touch::default();
        let hand = four_fingers_with_mean_at(10.0);
        for landed in 1..=4 {
            assert_eq!(touch.frame(&hand[..landed], false), None);
        }
        assert_eq!(touch.frame(&four_fingers_with_mean_at(20.0), false), None);
        assert_eq!(touch.frame(&four_fingers_with_mean_at(26.0), false), Some((4, Motion::Right)));
    }
}
