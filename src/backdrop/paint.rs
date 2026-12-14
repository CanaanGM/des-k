use super::*;

#[derive(Clone)]
pub(super) struct Paint {
    pub(super) picture: Rc<Dib>,
    pub(super) crossfading_from: Option<Rc<Dib>>,
    pub(super) picture_alpha: u8,
}

thread_local! {
    pub(super) static PAINTS_BY_WINDOW: RefCell<HashMap<isize, Paint>> = RefCell::new(HashMap::new());
    pub(super) static DIM_PERCENT: Cell<u8> = const { Cell::new(0) };
    static BLACK_PIXEL: Option<Dib> = Dib::new(&Picture { w: 1, h: 1, px: vec![0xFF00_0000] });
}

pub(crate) fn dim_alpha(dim_percent: u8) -> u8 {
    ((dim_percent as u32 * 255 + 50) / 100).min(255) as u8
}

fn draw_stretched(dc: HDC, picture: &Dib, (width, height): (i32, i32), alpha: u8) {
    if alpha == 255 && (picture.width, picture.height) == (width, height) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { let _ = BitBlt(dc, 0, 0, width, height, Some(picture.dc), 0, 0, SRCCOPY); }
        return;
    }
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: alpha, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = AlphaBlend(dc, 0, 0, width, height, picture.dc, 0, 0, picture.width, picture.height, blend); }
}

fn lay_the_dim_over(dc: HDC, size: (i32, i32)) {
    let dim_percent = DIM_PERCENT.get();
    if dim_percent > 0 {
        BLACK_PIXEL.with(|black| black.as_ref().map(|black| draw_stretched(dc, black, size, dim_alpha(dim_percent))));
    }
}

fn paint(hwnd: HWND) {
    let mut paint_struct = PAINTSTRUCT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(hwnd, &mut paint_struct) };
    if let Some(paint) = PAINTS_BY_WINDOW.with_borrow(|paints| paints.get(&(hwnd.0 as isize)).cloned()) {
        let size = (paint.picture.width, paint.picture.height);
        match &paint.crossfading_from {
            Some(from) => {
                draw_stretched(dc, from, size, 255);
                draw_stretched(dc, &paint.picture, size, paint.picture_alpha);
            }
            None => draw_stretched(dc, &paint.picture, size, 255),
        }
        lay_the_dim_over(dc, size);
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = EndPaint(hwnd, &paint_struct); }
}

// why unsafe: https://canaangm.github.io/des-k/code.html#callbacks
pub(super) unsafe extern "system" fn wndproc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests;
