use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        AC_SRC_OVER, AlphaBlend, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, HBITMAP, HDC, HGDIOBJ,
        InvalidateRect, MapWindowPoints, PAINTSTRUCT, SRCCOPY, SelectObject, UpdateWindow,
    },
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx},
        LibraryLoader::GetModuleHandleW,
        Threading::GetCurrentThreadId,
    },
    UI::{
        Shell::{DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_STRETCH},
        WindowsAndMessaging::*,
    },
};
use windows::core::w;

use crate::settings::{Fit, Pick, parse::name_order};
use crate::ui::canvas::Picture;
use crate::wallpaper::Problem;

pub(crate) mod paint;
mod slides;
mod window;

use paint::{DIM_PERCENT, wndproc};
use slides::{Slideshow, SlideshowKey};
use window::{Dib, Screen};

const CLASS: windows::core::PCWSTR = w!("des-k-backdrop");
const WM_NEW_WISH: u32 = WM_USER;
const WM_ATTACH_NOW_EVEN_WHILE_FAILED: u32 = WM_USER + 1;
const WM_DECODE_NEXT_MISSING: u32 = WM_USER + 2;
const NO_LAYER_COUNTS_AS_FAILED_AFTER: Duration = Duration::from_secs(5);
const RETRY_WHILE_FAILED_EVERY: Duration = Duration::from_secs(5);
const FADE_LENGTH: Duration = Duration::from_millis(150);
const FADE_STEP_MS: u32 = 16;
const LAYER_CHECK_MS: u32 = 1000;
const CHECKS_MISSING_BEFORE_SLIDESHOWS_RESTART: u32 = 30;
const BARS_BLACK_UNTIL_READ: u32 = 0;

#[derive(Clone, PartialEq)]
pub(crate) struct Want {
    pub(crate) screen_rect_px: RECT,
    pub(crate) screen_id: String,
    pub(crate) shown_ws: usize,
    pub(crate) wallpapers: Vec<Option<Source>>,
    pub(crate) interval_minutes: Vec<u16>,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Source {
    Picture(String),
    Folder(String),
    Set(Vec<String>),
}

impl Source {
    pub(crate) fn of(pick: &Pick) -> Option<Source> {
        match pick {
            Pick::None => None,
            Pick::Picture(file) => Some(Source::Picture(file.clone())),
            Pick::Folder(folder) => Some(Source::Folder(folder.clone())),
            Pick::Set(files) => Some(Source::Set(files.clone())),
        }
    }

    fn problem_key(&self) -> String {
        match self {
            Source::Picture(file) => Pick::Picture(file.clone()),
            Source::Folder(folder) => Pick::Folder(folder.clone()),
            Source::Set(files) => Pick::Set(files.clone()),
        }
        .key()
    }

    fn holds(&self, file: &str) -> bool {
        match self {
            Source::Picture(_) => false,
            Source::Folder(folder) => file.strip_prefix(folder.as_str()).is_some_and(|rest| rest.starts_with('\\')),
            Source::Set(files) => files.iter().any(|name| name == file),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Look {
    pub(crate) fit: Fit,
    pub(crate) dim_percent: u8,
    pub(crate) fade_on_switch: bool,
    pub(crate) fastest: bool,
    pub(crate) shuffle: bool,
}

static LATEST_WISH: Mutex<Option<(Vec<Want>, Look)>> = Mutex::new(None);
static SLIDESHOW_PICTURE_NOW: Mutex<BTreeMap<(String, usize), String>> = Mutex::new(BTreeMap::new());
static SLIDESHOW_PICTURES_MOVED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn current(screen_id: &str, ws: usize) -> Option<String> {
    SLIDESHOW_PICTURE_NOW.lock().unwrap_or_else(|e| e.into_inner()).get(&(screen_id.to_string(), ws)).cloned()
}

pub(crate) fn current_all() -> BTreeMap<(String, usize), String> {
    SLIDESHOW_PICTURE_NOW.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn current_gen() -> u64 {
    SLIDESHOW_PICTURES_MOVED.load(Ordering::Relaxed)
}

static BACKDROP_THREAD_ID: OnceLock<u32> = OnceLock::new();
static THREAD_STARTED: OnceLock<()> = OnceLock::new();
static CANT_DRAW_BEHIND_ICONS: AtomicBool = AtomicBool::new(false);

pub(crate) fn failed() -> bool {
    CANT_DRAW_BEHIND_ICONS.load(Ordering::Relaxed)
}

fn no_picture_anywhere(wants: &[Want]) -> bool {
    wants.iter().all(|want| want.wallpapers.iter().all(Option::is_none))
}

pub(crate) fn want(wants: Vec<Want>, look: Look) {
    if THREAD_STARTED.get().is_none() && no_picture_anywhere(&wants) {
        return;
    }
    *LATEST_WISH.lock().unwrap_or_else(|e| e.into_inner()) = Some((wants, look));
    if THREAD_STARTED.set(()).is_ok()
        && let Err(error) = std::thread::Builder::new().name("backdrop".into()).spawn(run)
    {
        error!("backdrop: no thread to draw pictures ({error}), every screen shows your Windows wallpaper");
    }
    post_to_backdrop_thread(WM_NEW_WISH);
}

pub(crate) fn explorer_restarted() {
    post_to_backdrop_thread(WM_ATTACH_NOW_EVEN_WHILE_FAILED);
}

fn post_to_backdrop_thread(message: u32) {
    if let Some(&thread_id) = BACKDROP_THREAD_ID.get() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        unsafe { let _ = PostThreadMessageW(thread_id, message, WPARAM(0), LPARAM(0)); }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    NoPictureAnywhere,
    Attaching,
    Shown,
    NoLayer,
}

type FileAtSize = (String, (i32, i32));
type ModifiedOrMissing = Option<SystemTime>;

#[derive(Clone, Copy, PartialEq)]
struct DecodedFrom {
    stamp: ModifiedOrMissing,
    fit: Fit,
    bar_color: u32,
}

struct Backdrop {
    folder: PathBuf,
    status: Status,
    desktop: Option<HWND>,
    layer: Option<HWND>,
    screens: Vec<Screen>,
    wants: Vec<Want>,
    look: Look,
    layer_missing_since: Option<Instant>,
    last_attach_try: Option<Instant>,
    said_waiting_for_desktop: bool,
    layer_origin_px: POINT,
    pictures: HashMap<FileAtSize, (DecodedFrom, Rc<Dib>)>,
    stamps: HashMap<String, ModifiedOrMissing>,
    failed_at: HashMap<String, ModifiedOrMissing>,
    decode_queued: bool,
    decode_run_under_way: bool,
    bar_color: u32,
    fade_timer: usize,
    slideshows: HashMap<SlideshowKey, Slideshow>,
    missing_checks: HashMap<String, u32>,
    next_change_is_a_slide: HashSet<isize>,
    unreadable_as_logged: HashMap<String, Vec<String>>,
    shuffle_state: u64,
}

fn run() {
    let mut message = MSG::default();
    make_message_queue(&mut message);
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let _ = BACKDROP_THREAD_ID.set(unsafe { GetCurrentThreadId() });
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    crate::ui::canvas::gdiplus();
    register_window_class();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    let layer_check_timer = unsafe { SetTimer(None, 0, LAYER_CHECK_MS, None) };
    let mut backdrop = Backdrop::new(crate::ws::store::data_dir().join("wallpapers"));
    backdrop.take_wish();
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        let for_the_thread = message.hwnd.is_invalid();
        match message.message {
            WM_NEW_WISH if for_the_thread => backdrop.take_wish(),
            WM_ATTACH_NOW_EVEN_WHILE_FAILED if for_the_thread => backdrop.attach_now_unless_off(),
            WM_DECODE_NEXT_MISSING if for_the_thread => backdrop.decode_next(),
            WM_TIMER if for_the_thread && message.wParam.0 == layer_check_timer => backdrop.check_each_second(),
            WM_TIMER if for_the_thread && backdrop.fade_timer != 0 && message.wParam.0 == backdrop.fade_timer => backdrop.step_fades(),
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            _ => unsafe {
                DispatchMessageW(&message);
            },
        }
    }
}

fn make_message_queue(message: &mut MSG) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    unsafe { let _ = PeekMessageW(message, None, WM_USER, WM_USER, PM_NOREMOVE); }
}

fn register_window_class() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let Ok(instance) = (unsafe { GetModuleHandleW(None) }) else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    unsafe { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: CLASS, ..Default::default() }) };
}

fn size_px(rect: &RECT) -> (i32, i32) {
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub(crate) fn wallpaper_position(fit: Fit) -> DESKTOP_WALLPAPER_POSITION {
    match fit {
        Fit::Fill => DWPOS_FILL,
        Fit::Whole => DWPOS_FIT,
        Fit::Stretch => DWPOS_STRETCH,
        Fit::Center => DWPOS_CENTER,
    }
}

fn odd_seed_from_the_clock() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |since| since.as_nanos() as u64) | 1
}

impl Backdrop {
    fn new(folder: PathBuf) -> Backdrop {
        Backdrop {
            folder,
            status: Status::NoPictureAnywhere,
            desktop: None,
            layer: None,
            screens: Vec::new(),
            wants: Vec::new(),
            look: Look { fit: Fit::Fill, dim_percent: 0, fade_on_switch: false, fastest: false, shuffle: false },
            layer_missing_since: None,
            last_attach_try: None,
            said_waiting_for_desktop: false,
            layer_origin_px: POINT::default(),
            pictures: HashMap::new(),
            stamps: HashMap::new(),
            failed_at: HashMap::new(),
            decode_queued: false,
            decode_run_under_way: false,
            bar_color: BARS_BLACK_UNTIL_READ,
            fade_timer: 0,
            slideshows: HashMap::new(),
            missing_checks: HashMap::new(),
            next_change_is_a_slide: HashSet::new(),
            unreadable_as_logged: HashMap::new(),
            shuffle_state: odd_seed_from_the_clock(),
        }
    }

    fn set_status(&mut self, status: Status) {
        self.status = status;
        CANT_DRAW_BEHIND_ICONS.store(status == Status::NoLayer, Ordering::Relaxed);
    }

    fn take_wish(&mut self) {
        let Some((wants, look)) = LATEST_WISH.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        self.wants = wants;
        let dim_changed = look.dim_percent != self.look.dim_percent;
        if look.shuffle != self.look.shuffle {
            self.empty_shuffle_rounds();
        }
        self.look = look;
        DIM_PERCENT.set(look.dim_percent);
        if no_picture_anywhere(&self.wants) {
            self.turn_off();
            return;
        }
        if self.status == Status::NoPictureAnywhere {
            self.set_status(Status::Attaching);
        }
        self.sync_slideshows();
        self.drop_unwanted_and_stamp_new();
        self.place_again_or_detach();
        if self.layer.is_none() {
            self.attach(false);
        }
        self.show_pictures();
        if dim_changed {
            self.repaint_pictures();
        }
        self.queue_decode();
    }

    fn picture_shown_on<'a>(&'a self, want: &'a Want, ws: usize) -> Option<&'a String> {
        match want.wallpapers.get(ws)?.as_ref()? {
            Source::Picture(file) => Some(file),
            _ => self.slideshows.get(&(want.screen_id.clone(), ws))?.current.as_ref(),
        }
    }

    fn wanted_shown_first(&self) -> Vec<FileAtSize> {
        let mut keys: Vec<FileAtSize> = Vec::new();
        let shown = self.wants.iter().filter_map(|want| Some((self.picture_shown_on(want, want.shown_ws)?, size_px(&want.screen_rect_px))));
        let rest = self.wants.iter().flat_map(|want| (0..want.wallpapers.len()).filter_map(move |ws| Some((self.picture_shown_on(want, ws)?, size_px(&want.screen_rect_px)))));
        let next = self.wants.iter().filter_map(|want| Some((self.slideshows.get(&(want.screen_id.clone(), want.shown_ws))?.next.as_ref()?, size_px(&want.screen_rect_px))));
        for (file, size) in shown.chain(rest).chain(next) {
            if !keys.iter().any(|key| key.0 == *file && key.1 == size) {
                keys.push((file.clone(), size));
            }
        }
        keys
    }

    fn drop_unwanted(&mut self) {
        let wanted = self.wanted_shown_first();
        self.pictures.retain(|key, _| wanted.contains(key));
        let slideshows = &self.slideshows;
        self.failed_at.retain(|file, _| wanted.iter().any(|key| key.0 == *file) || slideshows.values().any(|show| show.source.holds(file)));
    }

    fn drop_unwanted_and_stamp_new(&mut self) {
        self.drop_unwanted();
        self.stamp_new_files();
    }

    fn turn_off(&mut self) {
        if self.status != Status::NoPictureAnywhere {
            info!("backdrop: no workspace has a picture, every screen shows your Windows wallpaper");
        }
        self.detach();
        self.set_status(Status::NoPictureAnywhere);
        self.desktop = None;
        self.layer_missing_since = None;
        self.pictures.clear();
        self.stamps.clear();
        self.failed_at.clear();
        let keys: Vec<SlideshowKey> = self.slideshows.keys().cloned().collect();
        for key in keys {
            self.drop_slideshow(&key);
        }
        self.missing_checks.clear();
    }

    fn stamp_new_files(&mut self) {
        self.read_stamps(false);
    }

    fn restamp_all(&mut self) -> bool {
        self.read_stamps(true)
    }

    fn read_stamps(&mut self, every_file: bool) -> bool {
        let files: HashSet<String> = self.wanted_shown_first().into_iter().map(|key| key.0).collect();
        self.stamps.retain(|file, _| files.contains(file));
        let mut changed = false;
        for file in files {
            if !every_file && self.stamps.contains_key(&file) {
                continue;
            }
            let now = std::fs::metadata(self.folder.join(&file)).and_then(|meta| meta.modified()).ok();
            changed |= self.stamps.insert(file, now) != Some(now);
        }
        changed
    }

    fn stamp_of(&self, file: &str) -> ModifiedOrMissing {
        self.stamps.get(file).copied().flatten()
    }

    fn decoded_from_now(&self, file: &str) -> DecodedFrom {
        DecodedFrom { stamp: self.stamp_of(file), fit: self.look.fit, bar_color: self.bar_color }
    }

    fn needs_decode(&self, key: &FileAtSize) -> bool {
        let stamp = self.stamp_of(&key.0);
        self.failed_at.get(&key.0) != Some(&stamp) && self.pictures.get(key).is_none_or(|(from, _)| *from != self.decoded_from_now(&key.0))
    }

    fn read_bar_color(&mut self) {
        if let Some(bar_color) = crate::wallpaper::background_color()
            && bar_color != self.bar_color
        {
            self.bar_color = bar_color;
            self.queue_decode();
        }
    }

    fn queue_decode(&mut self) {
        if !self.decode_queued && self.wanted_shown_first().iter().any(|key| self.needs_decode(key)) {
            self.decode_queued = true;
            post_to_backdrop_thread(WM_DECODE_NEXT_MISSING);
        }
    }

    fn ws_number_naming(&self, file: &str) -> Option<usize> {
        self.wants.iter().find_map(|want| want.wallpapers.iter().position(|source| matches!(source, Some(Source::Picture(picture)) if *picture == file))).map(|index| index + 1)
    }

    fn decode_next(&mut self) {
        self.decode_queued = false;
        if !self.decode_run_under_way {
            self.decode_run_under_way = true;
            self.read_bar_color();
        }
        let Some(key) = self.wanted_shown_first().into_iter().find(|key| self.needs_decode(key)) else {
            self.decode_run_under_way = false;
            return;
        };
        let (file, (width, height)) = key.clone();
        let from = self.decoded_from_now(&file);
        let path = self.folder.join(&file);
        let screen = RECT { left: 0, top: 0, right: width, bottom: height };
        let ws_number = self.ws_number_naming(&file);
        match crate::wallpaper::decode(&path.to_string_lossy(), screen, screen, wallpaper_position(from.fit), (width, height), from.bar_color).map(|picture| Dib::new(&picture)) {
            Some(Some(dib)) => {
                self.pictures.insert(key, (from, Rc::new(dib)));
                if ws_number.is_some() {
                    crate::wallpaper::set_problem(&file, None);
                }
            }
            Some(None) => {
                if let Some(ws_number) = ws_number {
                    warn!("backdrop: no memory for the picture for wallpaper.ws{ws_number}, that workspace shows your Windows wallpaper");
                }
                self.forget_failed_decode(&file, from.stamp);
            }
            None => {
                let problem = if path.is_file() { Problem::Undecodable } else { Problem::Missing };
                if let Some(ws_number) = ws_number {
                    warn!("backdrop: the picture for wallpaper.ws{ws_number} {}, that workspace shows your Windows wallpaper", problem.why());
                    crate::wallpaper::set_problem(&file, Some(problem));
                }
                self.forget_failed_decode(&file, from.stamp);
            }
        }
        self.show_pictures();
        self.queue_decode();
        self.decode_run_under_way = self.decode_queued;
    }

    fn forget_failed_decode(&mut self, file: &str, stamp: ModifiedOrMissing) {
        self.pictures.retain(|key, _| key.0 != file);
        self.failed_at.insert(file.to_string(), stamp);
        self.picture_failed(file);
    }
}
