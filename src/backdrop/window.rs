use super::*;
use super::paint::{PAINTS_BY_WINDOW, Paint};

const NOT_PLACED: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
const MAKE_THE_LAYER_BEHIND_ICONS: u32 = 0x052C;
const CLEAR: u8 = 0;
const OPAQUE: u8 = 255;

pub(super) struct Screen {
    pub(super) hwnd: HWND,
    placed_at_px: RECT,
    pub(super) fade: Option<(Fade, Instant)>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fade {
    Crossfade,
    InFromWallpaper,
    OutToWallpaper,
}

pub(super) struct Dib {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    bitmap_it_replaced: HGDIOBJ,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl Dib {
    pub(super) fn new(picture: &Picture) -> Option<Dib> {
        let rows_top_down = -picture.h;
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: picture.w,
            biHeight: rows_top_down,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return None;
        }
        let mut bits = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let made = unsafe { CreateDIBSection(Some(dc), &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0) };
        let Some(bitmap) = made.ok().filter(|_| !bits.is_null()) else {
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe { let _ = DeleteDC(dc); }
            return None;
        };
        let pixels_that_fit = picture.px.len().min((picture.w * picture.h) as usize);
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { std::ptr::copy_nonoverlapping(picture.px.as_ptr(), bits.cast::<u32>(), pixels_that_fit) };
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let bitmap_it_replaced = unsafe { SelectObject(dc, bitmap.into()) };
        Some(Dib { dc, bitmap, bitmap_it_replaced, width: picture.w, height: picture.h })
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            SelectObject(self.dc, self.bitmap_it_replaced);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[cfg(debug_assertions)]
fn debug_fail_switch_is_on() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("backdrop-fail").exists())
}

#[cfg(not(debug_assertions))]
fn debug_fail_switch_is_on() -> bool {
    false
}

fn layer_behind_icons(desktop: HWND) -> Result<HWND, &'static str> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
    let answered = unsafe { SendMessageTimeoutW(desktop, MAKE_THE_LAYER_BEHIND_ICONS, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None) };
    if answered.0 == 0 {
        return Err("the desktop did not answer");
    }
    if debug_fail_switch_is_on() {
        return Err("the debug switch backdrop-fail is on");
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { FindWindowExW(Some(desktop), None, w!("WorkerW"), None) }.map_err(|_| "no layer behind the icons")
}

fn is_window(window: HWND) -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { IsWindow(Some(window)) }.as_bool()
}

fn make_layered_child(layer: HWND) -> Result<HWND, String> {
    let layered_since_the_desktop_has_no_surface = WS_EX_NOPARENTNOTIFY | WS_EX_LAYERED;
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let instance = unsafe { GetModuleHandleW(None) }.ok();
    // why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
    let hwnd = unsafe { CreateWindowExW(layered_since_the_desktop_has_no_surface, CLASS, w!(""), WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS, 0, 0, 0, 0, Some(layer), None, instance.map(Into::into), None) }
        .map_err(|e| format!("Windows refused a window behind the desktop icons ({e})"))?;
    set_alpha(hwnd, OPAQUE);
    Ok(hwnd)
}

fn rect_in_layer(rect: RECT, layer: HWND) -> (i32, i32, i32, i32) {
    let mut corners = [POINT { x: rect.left, y: rect.top }, POINT { x: rect.right, y: rect.bottom }];
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { MapWindowPoints(None, Some(layer), &mut corners) };
    let [top_left, bottom_right] = corners;
    (top_left.x, top_left.y, bottom_right.x - top_left.x, bottom_right.y - top_left.y)
}

impl Backdrop {
    pub(super) fn place_again_or_detach(&mut self) {
        if self.layer.is_some() && let Err(why) = self.place_one_window_per_screen() {
            warn!("backdrop: {why}, attaching again");
            self.detach();
        }
    }

    pub(super) fn detach(&mut self) {
        for screen in self.screens.drain(..) {
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            unsafe { let _ = DestroyWindow(screen.hwnd); }
        }
        PAINTS_BY_WINDOW.with_borrow_mut(HashMap::clear);
        self.layer = None;
    }

    pub(super) fn attach_now_unless_off(&mut self) {
        if self.status != Status::NoPictureAnywhere && self.layer.is_none() {
            self.attach(true);
            self.show_pictures();
        }
    }

    pub(super) fn check_each_second(&mut self) {
        if self.status == Status::NoPictureAnywhere {
            return;
        }
        if self.restamp_all() {
            self.queue_decode();
        }
        self.tick_slideshows();
        if let Some(layer) = self.layer {
            if self.layer_and_windows_alive(layer) {
                self.place_again_or_detach();
                self.show_pictures();
                return;
            }
            info!("backdrop: the desktop layer went away (explorer restarted?), attaching again");
            self.detach();
            self.set_status(Status::Attaching);
        }
        self.attach(false);
        self.show_pictures();
    }

    fn layer_and_windows_alive(&self, layer: HWND) -> bool {
        is_window(layer) && self.screens.iter().all(|screen| is_window(screen.hwnd)) && !debug_fail_switch_is_on()
    }

    pub(super) fn attach(&mut self, even_while_failed: bool) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        let Ok(desktop) = (unsafe { FindWindowW(w!("Progman"), None) }) else {
            self.wait_for_the_desktop();
            return;
        };
        self.said_waiting_for_desktop = false;
        let now = Instant::now();
        let same_desktop = self.desktop == Some(desktop);
        if self.status == Status::NoLayer && same_desktop && !even_while_failed && self.last_attach_try.is_some_and(|tried| now - tried < RETRY_WHILE_FAILED_EVERY) {
            return;
        }
        if !same_desktop {
            self.desktop = Some(desktop);
            self.layer_missing_since = None;
        }
        self.last_attach_try = Some(now);
        let attached = layer_behind_icons(desktop).map_err(str::to_string).and_then(|layer| {
            self.layer = Some(layer);
            self.place_one_window_per_screen().map(|()| layer)
        });
        match attached {
            Ok(_) => self.attached(),
            Err(why) => self.attach_failed(&why, now),
        }
    }

    fn wait_for_the_desktop(&mut self) {
        if !self.said_waiting_for_desktop {
            info!("backdrop: waiting for the desktop (explorer is starting)");
            self.said_waiting_for_desktop = true;
        }
        self.desktop = None;
        self.layer_missing_since = None;
    }

    fn attached(&mut self) {
        if self.status == Status::NoLayer {
            info!("backdrop: drawing behind the desktop icons again");
        } else {
            info!("backdrop: attached behind the desktop icons");
        }
        self.set_status(Status::Shown);
        self.layer_missing_since = None;
        self.read_bar_color();
    }

    fn attach_failed(&mut self, why: &str, now: Instant) {
        self.detach();
        let since = *self.layer_missing_since.get_or_insert(now);
        if self.status != Status::NoLayer && now - since >= NO_LAYER_COUNTS_AS_FAILED_AFTER {
            self.set_status(Status::NoLayer);
            error!("backdrop: can't draw behind the desktop icons ({why}), every screen shows your Windows wallpaper; trying again every 5 s");
        }
    }

    fn place_one_window_per_screen(&mut self) -> Result<(), String> {
        let layer = self.layer.ok_or("not attached")?;
        self.drop_windows_past_the_wants();
        self.make_windows_up_to_the_wants(layer)?;
        self.place_windows(layer);
        Ok(())
    }

    fn drop_windows_past_the_wants(&mut self) {
        while self.screens.len() > self.wants.len() {
            let screen = self.screens.pop().expect("longer than want");
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.remove(&(screen.hwnd.0 as isize)));
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            unsafe { let _ = DestroyWindow(screen.hwnd); }
        }
    }

    fn make_windows_up_to_the_wants(&mut self, layer: HWND) -> Result<(), String> {
        while self.screens.len() < self.wants.len() {
            let hwnd = make_layered_child(layer)?;
            self.screens.push(Screen { hwnd, placed_at_px: NOT_PLACED, fade: None });
        }
        Ok(())
    }

    fn place_windows(&mut self, layer: HWND) {
        let mut origin = [POINT::default()];
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { MapWindowPoints(Some(layer), None, &mut origin) };
        let moved = origin[0] != self.layer_origin_px;
        self.layer_origin_px = origin[0];
        for (screen, want) in self.screens.iter_mut().zip(&self.wants) {
            if screen.placed_at_px == want.screen_rect_px && !moved {
                continue;
            }
            let (x, y, width, height) = rect_in_layer(want.screen_rect_px, layer);
            // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
            match unsafe { SetWindowPos(screen.hwnd, None, x, y, width, height, SWP_NOACTIVATE | SWP_NOZORDER) } {
                Ok(()) => screen.placed_at_px = want.screen_rect_px,
                Err(error) => {
                    screen.placed_at_px = NOT_PLACED;
                    warn!("backdrop: a screen's window not placed ({error})");
                }
            }
        }
    }

    fn decoded_shown_picture(&self, want: &Want) -> Option<Rc<Dib>> {
        self.picture_shown_on(want, want.shown_ws).and_then(|file| self.pictures.get(&(file.clone(), size_px(&want.screen_rect_px)))).map(|(_, picture)| picture.clone())
    }

    pub(super) fn show_pictures(&mut self) {
        let pictures: Vec<Option<Rc<Dib>>> = self.wants.iter().map(|want| self.decoded_shown_picture(want)).collect();
        let next_change_is_a_slide = std::mem::take(&mut self.next_change_is_a_slide);
        let look = self.look;
        for ((screen, want), picture) in self.screens.iter_mut().zip(&self.wants).zip(pictures) {
            let id = screen.hwnd.0 as isize;
            let picture = picture.filter(|_| screen.placed_at_px == want.screen_rect_px);
            if same_picture(&ends_on(screen), &picture) {
                continue;
            }
            end_fade_now(screen);
            let fades = if next_change_is_a_slide.contains(&id) { !look.fastest } else { look.fade_on_switch };
            change_picture(screen, picture, fades);
        }
        if self.fade_timer == 0 && self.screens.iter().any(|screen| screen.fade.is_some()) {
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            self.fade_timer = unsafe { SetTimer(None, 0, FADE_STEP_MS, None) };
        }
    }

    pub(super) fn step_fades(&mut self) {
        for screen in &mut self.screens {
            let Some((fade, started)) = screen.fade else { continue };
            let done = started.elapsed().as_secs_f32() / FADE_LENGTH.as_secs_f32();
            if done >= 1.0 {
                end_fade_now(screen);
                continue;
            }
            let alpha = (done * 255.0) as u8;
            match fade {
                Fade::Crossfade => {
                    PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.get_mut(&(screen.hwnd.0 as isize)).map(|paint| paint.picture_alpha = alpha));
                    paint_now(screen.hwnd);
                }
                Fade::InFromWallpaper => set_alpha(screen.hwnd, alpha),
                Fade::OutToWallpaper => set_alpha(screen.hwnd, 255 - alpha),
            }
        }
        if self.screens.iter().all(|screen| screen.fade.is_none()) {
            // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
            unsafe { let _ = KillTimer(None, self.fade_timer); }
            self.fade_timer = 0;
        }
    }

    pub(super) fn repaint_pictures(&self) {
        for screen in &self.screens {
            if PAINTS_BY_WINDOW.with_borrow(|paints| paints.contains_key(&(screen.hwnd.0 as isize))) {
                paint_now(screen.hwnd);
            }
        }
    }
}

fn ends_on(screen: &Screen) -> Option<Rc<Dib>> {
    let fading_out = screen.fade.is_some_and(|(fade, _)| fade == Fade::OutToWallpaper);
    PAINTS_BY_WINDOW.with_borrow(|paints| paints.get(&(screen.hwnd.0 as isize)).map(|paint| paint.picture.clone())).filter(|_| !fading_out)
}

fn same_picture(one: &Option<Rc<Dib>>, other: &Option<Rc<Dib>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => Rc::ptr_eq(one, other),
        (None, None) => true,
        _ => false,
    }
}

fn change_picture(screen: &mut Screen, picture: Option<Rc<Dib>>, fades: bool) {
    let id = screen.hwnd.0 as isize;
    let painted = PAINTS_BY_WINDOW.with_borrow(|paints| paints.get(&id).map(|paint| paint.picture.clone()));
    let started = Some(Instant::now());
    match (painted, picture) {
        (Some(old), Some(new)) => {
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.insert(id, Paint { picture: new, crossfading_from: fades.then_some(old), picture_alpha: if fades { 0 } else { 255 } }));
            screen.fade = started.filter(|_| fades).map(|at| (Fade::Crossfade, at));
            paint_now(screen.hwnd);
        }
        (None, Some(new)) => {
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.insert(id, Paint { picture: new, crossfading_from: None, picture_alpha: 255 }));
            if fades {
                set_alpha(screen.hwnd, CLEAR);
                screen.fade = started.map(|at| (Fade::InFromWallpaper, at));
            }
            invalidate(screen.hwnd);
            show_without_activating(screen.hwnd);
            update(screen.hwnd);
        }
        (Some(_), None) if fades => screen.fade = started.map(|at| (Fade::OutToWallpaper, at)),
        (Some(_), None) => {
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.remove(&id));
            hide(screen.hwnd);
        }
        (None, None) => {}
    }
}

fn end_fade_now(screen: &mut Screen) {
    let Some((fade, _)) = screen.fade.take() else { return };
    let id = screen.hwnd.0 as isize;
    match fade {
        Fade::Crossfade => {
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.get_mut(&id).map(|paint| (paint.crossfading_from, paint.picture_alpha) = (None, 255)));
            paint_now(screen.hwnd);
        }
        Fade::InFromWallpaper => set_alpha(screen.hwnd, OPAQUE),
        Fade::OutToWallpaper => {
            hide(screen.hwnd);
            set_alpha(screen.hwnd, OPAQUE);
            PAINTS_BY_WINDOW.with_borrow_mut(|paints| paints.remove(&id));
        }
    }
}

fn invalidate(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
}

fn update(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = UpdateWindow(hwnd); }
}

fn paint_now(hwnd: HWND) {
    invalidate(hwnd);
    update(hwnd);
}

fn set_alpha(hwnd: HWND, alpha: u8) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA); }
}

fn show_without_activating(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = ShowWindow(hwnd, SW_SHOWNA); }
}

fn hide(hwnd: HWND) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
}
