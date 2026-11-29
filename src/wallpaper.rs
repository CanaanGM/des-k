use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;
use windows::Win32::{
    Foundation::RECT,
    Graphics::GdiPlus as gp,
    System::{
        Com::{CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    },
    UI::Shell::*,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::settings::Fit;
use crate::ui::canvas::{PIXEL_FORMAT_32BPP_ARGB, Picture};

#[derive(Clone)]
pub(crate) enum Face {
    Picture(Arc<Picture>),
    Color(u32),
    Card,
}

#[derive(Clone, PartialEq)]
struct WindowsWallpaperKey {
    path: String,
    modified_nanos: u64,
    fit: i32,
    tile_size: (i32, i32),
}

struct TileFace {
    screen: RECT,
    tile_size: (i32, i32),
    decoded_from: Option<WindowsWallpaperKey>,
    face: Face,
}

static TILE_FACES: Mutex<Vec<TileFace>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq)]
struct WorkspacePictureKey {
    file: String,
    modified_nanos: u64,
    fit: i32,
    bar_color: u32,
    screen_size: (i32, i32),
    tile_size: (i32, i32),
}

type DecodedOrFailed = Option<Arc<Picture>>;

static WORKSPACE_PICTURES: Mutex<Vec<(WorkspacePictureKey, DecodedOrFailed)>> = Mutex::new(Vec::new());
static READ_RUNNING: AtomicBool = AtomicBool::new(false);
static TILES_CHANGED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Problem {
    Missing,
    Undecodable,
    Empty,
    Unreadable,
}

impl Problem {
    pub(crate) fn why(self) -> &'static str {
        match self {
            Problem::Missing => "not in the folder",
            Problem::Undecodable => "can't be read as a picture",
            Problem::Empty => "no pictures in it",
            Problem::Unreadable => "no picture in it can be read",
        }
    }
}

static PROBLEMS_BY_VALUE_NAME: Mutex<BTreeMap<String, Problem>> = Mutex::new(BTreeMap::new());

pub(crate) fn set_problem(file: &str, problem: Option<Problem>) {
    let mut all = PROBLEMS_BY_VALUE_NAME.lock().unwrap_or_else(|e| e.into_inner());
    match problem {
        Some(problem) => all.insert(file.to_string(), problem),
        None => all.remove(file),
    };
}

pub(crate) fn problem(file: &str) -> Option<Problem> {
    PROBLEMS_BY_VALUE_NAME.lock().unwrap_or_else(|e| e.into_inner()).get(file).copied()
}

pub(crate) fn cached_face(screen: RECT, tile_size: (i32, i32)) -> Option<Face> {
    let faces = TILE_FACES.lock().ok()?;
    faces.iter().find(|entry| entry.screen == screen && entry.tile_size == tile_size).map(|entry| entry.face.clone())
}

fn size_of_rect(rect: RECT) -> (i32, i32) {
    (rect.right - rect.left, rect.bottom - rect.top)
}

pub(crate) fn cached_ws(screen: RECT, file: &str, tile_size: (i32, i32)) -> Option<Arc<Picture>> {
    let all = WORKSPACE_PICTURES.lock().ok()?;
    let screen_size = size_of_rect(screen);
    all.iter().rev().find(|(key, _)| key.file == file && key.screen_size == screen_size && key.tile_size == tile_size).and_then(|entry| entry.1.clone())
}

pub(crate) fn tried_ws(screen: RECT, file: &str, tile_size: (i32, i32), fit: Fit) -> bool {
    let (screen_size, fit) = (size_of_rect(screen), crate::backdrop::wallpaper_position(fit).0);
    WORKSPACE_PICTURES.lock().is_ok_and(|all| all.iter().any(|(key, _)| key.file == file && key.fit == fit && key.screen_size == screen_size && key.tile_size == tile_size))
}

pub(crate) fn check(screens: Vec<(RECT, (i32, i32), Vec<String>)>, fit: Fit) {
    if READ_RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new().name("wallpaper".into()).spawn(move || read_on_this_thread(&screens, fit));
    if let Err(error) = spawned {
        warn!("wallpaper: no thread to read it ({error})");
        READ_RUNNING.store(false, Ordering::Release);
    }
}

fn read_on_this_thread(screens: &[(RECT, (i32, i32), Vec<String>)], fit: Fit) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let faces: Vec<(RECT, (i32, i32))> = screens.iter().map(|ask| (ask.0, ask.1)).collect();
    if let Err(error) = read_windows_wallpapers(&faces) {
        warn!("wallpaper: not read ({error}), the tiles show the card color");
        for (screen, tile_size) in &faces {
            store(*screen, *tile_size, None, Face::Card);
        }
    }
    read_workspace_pictures(screens, fit);
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { CoUninitialize() };
    READ_RUNNING.store(false, Ordering::Release);
}

pub(crate) fn tiles_changed() -> bool {
    TILES_CHANGED.swap(false, Ordering::AcqRel)
}

pub(crate) fn read_running() -> bool {
    READ_RUNNING.load(Ordering::Acquire)
}

fn store(screen: RECT, tile_size: (i32, i32), decoded_from: Option<WindowsWallpaperKey>, face: Face) {
    let Ok(mut faces) = TILE_FACES.lock() else { return };
    faces.retain(|entry| entry.screen != screen || entry.tile_size != tile_size);
    faces.push(TileFace { screen, tile_size, decoded_from, face });
    TILES_CHANGED.store(true, Ordering::Release);
}

fn bgr_to_rgb(colorref: u32) -> u32 {
    (colorref & 0xFF) << 16 | (colorref & 0xFF00) | (colorref >> 16 & 0xFF)
}

pub(crate) fn background_color() -> Option<u32> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let desktop: IDesktopWallpaper = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_LOCAL_SERVER) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    unsafe { desktop.GetBackgroundColor() }.ok().map(|color| bgr_to_rgb(color.0))
}

fn spotlight_is_on() -> bool {
    let (mut enabled, mut size_bytes) = (0u32, 4u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings");
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("EnabledState"), RRF_RT_REG_DWORD, None, Some((&mut enabled as *mut u32).cast()), Some(&mut size_bytes)) };
    read.is_ok() && enabled != 0
}

fn take_explorer_string(text: PWSTR) -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let string = unsafe { text.to_string() }.unwrap_or_default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    string
}

fn attached_monitor_wallpapers(desktop: &IDesktopWallpaper) -> windows::core::Result<Vec<(RECT, String)>> {
    let mut monitors = Vec::new();
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    for index in 0..unsafe { desktop.GetMonitorDevicePathCount() }? {
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        let id = take_explorer_string(unsafe { desktop.GetMonitorDevicePathAt(index) }?);
        let id = HSTRING::from(id);
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let Ok(rect) = (unsafe { desktop.GetMonitorRECT(PCWSTR(id.as_ptr())) }) else { continue };
        // why unsafe: https://canaangm.github.io/des-k/code.html#com
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let path = unsafe { desktop.GetWallpaper(PCWSTR(id.as_ptr())) }.map(take_explorer_string).unwrap_or_default();
        monitors.push((rect, path));
    }
    Ok(monitors)
}

fn all_screens_together(monitors: &[(RECT, String)]) -> Option<RECT> {
    monitors.iter().map(|monitor| monitor.0).reduce(|a, b| RECT { left: a.left.min(b.left), top: a.top.min(b.top), right: a.right.max(b.right), bottom: a.bottom.max(b.bottom) })
}

fn modified_nanos(path: impl AsRef<Path>) -> u64 {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |since| since.as_nanos() as u64)
}

fn read_windows_wallpapers(screens: &[(RECT, (i32, i32))]) -> windows::core::Result<()> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let desktop: IDesktopWallpaper = unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_LOCAL_SERVER) }?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let background = unsafe { desktop.GetBackgroundColor() }.map(|color| bgr_to_rgb(color.0));
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let fit = unsafe { desktop.GetPosition() }?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let changes_on_its_own = unsafe { desktop.GetStatus() }.is_ok_and(|status| status.0 & DSS_SLIDESHOW.0 != 0) || spotlight_is_on();
    let monitors = attached_monitor_wallpapers(&desktop)?;
    let all_screens = all_screens_together(&monitors);
    let store_plain = |screen: RECT, tile_size: (i32, i32)| match &background {
        Ok(color) => store(screen, tile_size, None, Face::Color(*color)),
        Err(_) => store(screen, tile_size, None, Face::Card),
    };
    for &(screen, tile_size) in screens {
        let path = monitors.iter().find(|monitor| monitor.0 == screen).map(|monitor| monitor.1.clone()).unwrap_or_default();
        if path.is_empty() || changes_on_its_own {
            store_plain(screen, tile_size);
            continue;
        }
        let key = WindowsWallpaperKey { path: path.clone(), modified_nanos: modified_nanos(&path), fit: fit.0, tile_size };
        let same = TILE_FACES.lock().is_ok_and(|faces| faces.iter().any(|entry| entry.screen == screen && entry.tile_size == tile_size && entry.decoded_from.as_ref() == Some(&key)));
        if same {
            continue;
        }
        let bars = background.as_ref().copied().unwrap_or(0);
        match decode(&path, screen, all_screens.unwrap_or(screen), fit, tile_size, bars) {
            Some(picture) => store(screen, tile_size, Some(key), Face::Picture(Arc::new(picture))),
            None => {
                warn!("wallpaper: the Windows wallpaper of the screen at {},{} not decoded, its tiles show the background color", screen.left, screen.top);
                store_plain(screen, tile_size);
            }
        }
    }
    Ok(())
}

fn read_workspace_pictures(screens: &[(RECT, (i32, i32), Vec<String>)], fit: Fit) {
    let folder = crate::ws::store::data_dir().join("wallpapers");
    let fit = crate::backdrop::wallpaper_position(fit);
    let bars = if screens.iter().any(|ask| !ask.2.is_empty()) { background_color().unwrap_or(0) } else { 0 };
    let mut wanted = Vec::new();
    for (screen, tile_size, files) in screens {
        let screen_size = size_of_rect(*screen);
        for file in files {
            let path = folder.join(file);
            let key = WorkspacePictureKey { file: file.clone(), modified_nanos: modified_nanos(&path), fit: fit.0, bar_color: bars, screen_size, tile_size: *tile_size };
            let done = WORKSPACE_PICTURES.lock().is_ok_and(|all| all.iter().any(|(decoded, _)| *decoded == key));
            if !done {
                decode_workspace_picture(&path, file, key.clone(), fit, bars);
            }
            wanted.push(key);
        }
    }
    let tile_sizes: Vec<(i32, i32)> = screens.iter().map(|ask| ask.1).collect();
    if let Ok(mut all) = WORKSPACE_PICTURES.lock() {
        all.retain(|(key, _)| wanted.contains(key) || !tile_sizes.contains(&key.tile_size));
    }
}

fn decode_workspace_picture(path: &Path, file: &str, key: WorkspacePictureKey, fit: DESKTOP_WALLPAPER_POSITION, bars: u32) {
    let whole_screen = RECT { left: 0, top: 0, right: key.screen_size.0, bottom: key.screen_size.1 };
    let picture = decode(&path.to_string_lossy(), whole_screen, whole_screen, fit, key.tile_size, bars).map(Arc::new);
    let problem = match picture {
        Some(_) => None,
        None if path.is_file() => Some(Problem::Undecodable),
        None => Some(Problem::Missing),
    };
    set_problem(file, problem);
    if let Ok(mut all) = WORKSPACE_PICTURES.lock() {
        all.push((key, picture));
    }
    TILES_CHANGED.store(true, Ordering::Release);
}

type Place = (f32, f32, f32, f32);

fn tiled((image_w, image_h): (f32, f32), (screen_w, screen_h): (f32, f32)) -> Vec<Place> {
    let mut places = Vec::new();
    let mut y = 0.0;
    while y < screen_h {
        let mut x = 0.0;
        while x < screen_w {
            places.push((x, y, image_w, image_h));
            x += image_w;
        }
        y += image_h;
    }
    places
}

fn places_in_screen_px(fit: DESKTOP_WALLPAPER_POSITION, (image_w, image_h): (f32, f32), (screen_w, screen_h): (f32, f32), screen: RECT, all_screens: RECT) -> Vec<Place> {
    let centered = |scale: f32, (left, top, width, height): Place| (left + (width - image_w * scale) / 2.0, top + (height - image_h * scale) / 2.0, image_w * scale, image_h * scale);
    let whole_screen = (0.0, 0.0, screen_w, screen_h);
    let fill_covering_the_screen = || vec![centered((screen_w / image_w).max(screen_h / image_h), whole_screen)];
    match fit {
        DWPOS_TILE => tiled((image_w, image_h), (screen_w, screen_h)),
        DWPOS_CENTER => vec![centered(1.0, whole_screen)],
        DWPOS_STRETCH => vec![whole_screen],
        DWPOS_FIT => vec![centered((screen_w / image_w).min(screen_h / image_h), whole_screen)],
        DWPOS_SPAN => {
            let (all_w, all_h) = ((all_screens.right - all_screens.left) as f32, (all_screens.bottom - all_screens.top) as f32);
            let span = ((all_screens.left - screen.left) as f32, (all_screens.top - screen.top) as f32, all_w, all_h);
            vec![centered((all_w / image_w).max(all_h / image_h), span)]
        }
        _ => fill_covering_the_screen(),
    }
}

fn draw_scaled(graphics: *mut gp::GpGraphics, image: *mut gp::GpImage, places: Vec<Place>, tile_px_per_screen_px: f32) {
    let scale = tile_px_per_screen_px;
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        gp::GdipSetInterpolationMode(graphics, gp::InterpolationModeHighQualityBicubic);
        gp::GdipSetPixelOffsetMode(graphics, gp::PixelOffsetModeHalf);
        for (x, y, width, height) in places {
            gp::GdipDrawImageRect(graphics, image, x * scale, y * scale, width * scale, height * scale);
        }
        gp::GdipDeleteGraphics(graphics);
    }
}

pub(crate) fn decode(path: &str, screen: RECT, all_screens: RECT, fit: DESKTOP_WALLPAPER_POSITION, (tile_w, tile_h): (i32, i32), bars: u32) -> Option<Picture> {
    if tile_w <= 0 || tile_h <= 0 {
        return None;
    }
    let screen_size = ((screen.right - screen.left) as f32, (screen.bottom - screen.top) as f32);
    let tile_px_per_screen_px = tile_w as f32 / screen_size.0.max(1.0);
    let mut px = vec![0xFF00_0000 | bars; (tile_w * tile_h) as usize];
    let mut image = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    if unsafe { gp::GdipLoadImageFromFile(&HSTRING::from(path), &mut image) }.0 != 0 || image.is_null() {
        return None;
    }
    let (mut image_w, mut image_h) = (0u32, 0u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipGetImageWidth(image, &mut image_w) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipGetImageHeight(image, &mut image_h) };
    let image_size = (image_w as f32, image_h as f32);
    let mut target = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipCreateBitmapFromScan0(tile_w, tile_h, tile_w * 4, PIXEL_FORMAT_32BPP_ARGB, Some(px.as_mut_ptr().cast_const().cast()), &mut target) };
    let mut graphics = std::ptr::null_mut();
    if !target.is_null() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { gp::GdipGetImageGraphicsContext(target.cast(), &mut graphics) };
    }
    let drew = !graphics.is_null() && image_size.0 > 0.0 && image_size.1 > 0.0;
    if drew {
        draw_scaled(graphics, image, places_in_screen_px(fit, image_size, screen_size, screen, all_screens), tile_px_per_screen_px);
    }
    if !target.is_null() {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { gp::GdipDisposeImage(target.cast()) };
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipDisposeImage(image) };
    drew.then_some(Picture { w: tile_w, h: tile_h, px })
}

#[cfg(test)]
pub(crate) fn put_for_test(screen: RECT, file: Option<&str>, tile_size: (i32, i32), picture: Picture) {
    match file {
        Some(file) => {
            let key = WorkspacePictureKey { file: file.into(), modified_nanos: 0, fit: 0, bar_color: 0, screen_size: size_of_rect(screen), tile_size };
            WORKSPACE_PICTURES.lock().unwrap().push((key, Some(Arc::new(picture))));
        }
        None => store(screen, tile_size, None, Face::Picture(Arc::new(picture))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(file: &str, modified_nanos: u64, screen_size: (i32, i32), tile_size: (i32, i32), width: i32) {
        let picture = Some(Arc::new(Picture { w: width, h: 1, px: Vec::new() }));
        WORKSPACE_PICTURES.lock().unwrap().push((WorkspacePictureKey { file: file.into(), modified_nanos, fit: 0, bar_color: 0, screen_size, tile_size }, picture));
    }

    #[test]
    fn a_tile_takes_the_newest_picture_made_for_its_screen_never_one_fitted_for_another_shape() {
        let screen = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(cached_ws(screen, "cache-test.jpg", (192, 108)).is_none());
        put("cache-test.jpg", 1, (2560, 1440), (192, 108), 1);
        assert!(cached_ws(screen, "cache-test.jpg", (192, 108)).is_none(), "made for another screen size");
        put("cache-test.jpg", 1, (1920, 1080), (192, 108), 2);
        assert_eq!(cached_ws(screen, "cache-test.jpg", (192, 108)).map(|picture| picture.w), Some(2));
        put("cache-test.jpg", 2, (1920, 1080), (192, 108), 3);
        assert_eq!(cached_ws(screen, "cache-test.jpg", (192, 108)).map(|picture| picture.w), Some(3), "the newer decode wins");
        assert!(cached_ws(screen, "cache-test.jpg", (160, 90)).is_none(), "another tile size");
    }
}
