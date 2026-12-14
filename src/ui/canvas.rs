use super::*;
use super::color::op;
use super::fonts::{F, Fonts, fonts};
use windows::Win32::Foundation::RECT;

thread_local! {
    static GDIPLUS_STARTED: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn gdiplus() -> bool {
    if let Some(started) = GDIPLUS_STARTED.get() {
        return started;
    }
    let mut token = 0usize;
    let input = gp::GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let status = unsafe { gp::GdiplusStartup(&mut token, &input, std::ptr::null_mut()) };
    let started = status.0 == 0;
    if !started {
        warn!("welcome: GDI+ did not start (status {}), so the screen draws its text only", status.0);
    }
    GDIPLUS_STARTED.set(Some(started));
    started
}

pub(crate) type Bx = (f32, f32, f32, f32);
type Run<'a> = (&'a str, F, u32);

pub(crate) struct Canvas<'a> {
    pub(crate) dc: HDC,
    graphics: *mut gp::GpGraphics,
    pub(crate) draw: bool,
    pub(crate) s: f32,
    pub(crate) t: Theme,
    fonts: &'a Fonts,
    origin_px: (i32, i32),
    rows_that_show_px: Option<(f32, f32)>,
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        if !self.graphics.is_null() {
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe { gp::GdipDeleteGraphics(self.graphics) };
        }
    }
}

fn rows_that_show_px(dc: HDC) -> Option<(f32, f32)> {
    let mut clip = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let region = unsafe { GetClipBox(dc, &mut clip) };
    (region.0 > NULLREGION.0).then_some((clip.top as f32, clip.bottom as f32))
}

fn draw_smoothly(graphics: *mut gp::GpGraphics) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        gp::GdipSetSmoothingMode(graphics, gp::SmoothingModeAntiAlias);
        gp::GdipSetPixelOffsetMode(graphics, gp::PixelOffsetModeHalf);
    }
}

fn graphics_on(dc: HDC) -> *mut gp::GpGraphics {
    let mut graphics = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipCreateFromHDC(dc, &mut graphics) };
    if !graphics.is_null() {
        draw_smoothly(graphics);
    }
    graphics
}

fn text_extent_px(dc: HDC, font: HFONT, wide: &[u16]) -> i32 {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let old = SelectObject(dc, font.into());
        let mut size = SIZE::default();
        let _ = GetTextExtentPoint32W(dc, wide, &mut size);
        SelectObject(dc, old);
        size.cx
    }
}

const FORGET_WIDTHS_PAST: usize = 4096;
const STROKE_ROOM_PX: f32 = 8.0;
const STUB_LETTERS: usize = 3;
const CSS_120DEG_IN_GDIPLUS: f32 = 30.0;

struct Word<'a> {
    after_space: bool,
    pieces: Vec<(usize, Run<'a>)>,
}

fn words_of<'a>(runs: &[Run<'a>]) -> Vec<Word<'a>> {
    let mut words: Vec<Word<'a>> = vec![];
    let mut space = false;
    for (run, &(text, f, color)) in runs.iter().enumerate() {
        for (i, piece) in text.split(' ').enumerate() {
            space |= i > 0;
            if piece.is_empty() {
                continue;
            }
            match words.last_mut() {
                Some(glued_to) if !space => glued_to.pieces.push((run, (piece, f, color))),
                _ => words.push(Word { after_space: space && !words.is_empty(), pieces: vec![(run, (piece, f, color))] }),
            }
            space = false;
        }
    }
    words
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(dc: HDC, draw: bool, s: f32, t: Theme, fonts: &'a Fonts) -> Canvas<'a> {
        let rows_that_show_px = if draw { rows_that_show_px(dc) } else { None };
        let graphics = if draw && GDIPLUS_STARTED.get() == Some(true) { graphics_on(dc) } else { std::ptr::null_mut() };
        Canvas { dc, graphics, draw, s, t, fonts, origin_px: (0, 0), rows_that_show_px }
    }

    pub(crate) fn shifted(mut self, x: i32, y: i32) -> Canvas<'a> {
        if !self.graphics.is_null() {
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe { gp::GdipTranslateWorldTransform(self.graphics, -x as f32, -y as f32, gp::MatrixOrderPrepend) };
        }
        self.origin_px = (x, y);
        self
    }

    pub(crate) fn measuring(&self) -> Canvas<'a> {
        Canvas { dc: self.dc, graphics: std::ptr::null_mut(), draw: false, s: self.s, t: self.t, fonts: self.fonts, origin_px: self.origin_px, rows_that_show_px: None }
    }

    fn misses_what_shows(&self, y: f32, h: f32) -> bool {
        self.rows_that_show_px.is_some_and(|(top, bottom)| {
            let (first, last) = (y * self.s - self.origin_px.1 as f32, (y + h) * self.s - self.origin_px.1 as f32);
            last < top - STROKE_ROOM_PX || first > bottom + STROKE_ROOM_PX
        })
    }

    pub(crate) fn draws_shapes(&self) -> bool {
        self.draw && !self.graphics.is_null()
    }

    fn with_gdi_dc<R>(&self, f: impl FnOnce(HDC) -> R) -> R {
        if self.graphics.is_null() {
            return f(self.dc);
        }
        let mut dc = HDC::default();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { gp::GdipGetDC(self.graphics, &mut dc) };
        let result = f(dc);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { gp::GdipReleaseDC(self.graphics, dc) };
        result
    }

    pub(crate) fn width(&self, text: &str, f: F) -> f32 {
        let known = &self.fonts.widths_px[f as usize];
        if let Some(&px) = known.borrow().get(text) {
            return px as f32 / self.s;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let px = self.with_gdi_dc(|dc| text_extent_px(dc, self.fonts.get(f), &wide));
        let mut known = known.borrow_mut();
        if known.len() >= FORGET_WIDTHS_PAST {
            known.clear();
        }
        known.insert(text.to_string(), px);
        px as f32 / self.s
    }

    pub(crate) fn fit(&self, text: &str, f: F, w: f32) -> String {
        if self.width(text, f) <= w {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let cut = |n: usize| chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
        let (mut lo, mut hi) = (0, chars.len());
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.width(&cut(mid), f) <= w { lo = mid } else { hi = mid - 1 }
        }
        cut(lo)
    }

    pub(crate) fn fit_name(&self, text: &str, f: F, w: f32) -> String {
        let cut = self.fit(text, f, w);
        let Some(kept) = cut.strip_suffix('…').filter(|_| cut != text) else { return cut };
        if kept.is_empty() {
            return String::new();
        }
        let inside_word = text[kept.len()..].starts_with(|c: char| !c.is_whitespace());
        match kept.rfind(' ') {
            Some(i) if inside_word && i > 0 && kept[i + 1..].chars().count() <= STUB_LETTERS => kept[..i].trim_end().to_string() + "…",
            _ => cut,
        }
    }

    pub(crate) fn text(&self, x: f32, y: f32, lh: f32, text: &str, f: F, color: u32) {
        if !self.draw || self.misses_what_shows(y, lh) {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        self.with_gdi_dc(|dc| unsafe {
            let old = SelectObject(dc, self.fonts.get(f).into());
            let mut metrics = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut metrics);
            SetTextColor(dc, cref(color));
            SetBkMode(dc, TRANSPARENT);
            let top = (y * self.s + (lh * self.s - metrics.tmHeight as f32) / 2.0).round() as i32;
            let _ = TextOutW(dc, (x * self.s).round() as i32 - self.origin_px.0, top - self.origin_px.1, &wide);
            SelectObject(dc, old);
        });
    }

    pub(crate) fn para(&self, x: f32, y: f32, w: f32, lh: f32, runs: &[(&str, F, u32)]) -> f32 {
        self.para_boxes(x, y, w, lh, runs).0
    }

    pub(crate) fn para_boxes(&self, x: f32, y: f32, w: f32, lh: f32, runs: &[(&str, F, u32)]) -> (f32, Vec<Vec<Bx>>) {
        let mut boxes: Vec<Vec<Bx>> = vec![vec![]; runs.len()];
        let (mut line, mut cx) = (0.0, 0.0);
        for Word { after_space, pieces } in words_of(runs) {
            let word_w: f32 = pieces.iter().map(|(_, (t, f, _))| self.width(t, *f)).sum();
            let space_w = if after_space { self.width(" ", pieces[0].1.1) } else { 0.0 };
            if cx > 0.0 && cx + space_w + word_w > w + 0.01 {
                line += 1.0;
                cx = 0.0;
            } else if cx > 0.0 {
                let run_box_on_this_line = boxes[pieces[0].0].last_mut().filter(|b| b.1 == y + line * lh);
                if let Some(b) = run_box_on_this_line {
                    b.2 += space_w;
                }
                cx += space_w;
            }
            for (run, (t, f, color)) in pieces {
                self.text(x + cx, y + line * lh, lh, t, f, color);
                let piece_w = self.width(t, f);
                match boxes[run].last_mut() {
                    Some(b) if b.1 == y + line * lh && (b.0 + b.2 - (x + cx)).abs() < 0.01 => b.2 += piece_w,
                    _ => boxes[run].push((x + cx, y + line * lh, piece_w, lh)),
                }
                cx += piece_w;
            }
        }
        ((line + 1.0) * lh, boxes)
    }

    fn solid_brush(&self, argb: u32) -> *mut gp::GpBrush {
        let mut brush = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { gp::GdipCreateSolidFill(argb, &mut brush) };
        brush.cast()
    }

    fn round_pen(&self, argb: u32, width: f32) -> *mut gp::GpPen {
        let mut pen = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipCreatePen1(argb, width * self.s, gp::UnitPixel, &mut pen);
            gp::GdipSetPenLineCap197819(pen, gp::LineCapRound, gp::LineCapRound, gp::DashCapFlat);
            gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
        }
        pen
    }

    fn rounded_rect_path(&self, (x, y, w, h): Bx, r: f32) -> *mut gp::GpPath {
        let s = self.s;
        let (x, y, w, h) = (x * s, y * s, w * s, h * s);
        let d = (2.0 * r * s).min(w).min(h);
        let mut path = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
            if d < 0.5 {
                gp::GdipAddPathRectangle(path, x, y, w, h);
            } else {
                gp::GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                gp::GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                gp::GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                gp::GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            }
            gp::GdipClosePathFigure(path);
        }
        path
    }

    pub(crate) fn fill_rr(&self, (x, y, w, h): Bx, r: f32, argb: u32) {
        if !self.draws_shapes() || w <= 0.0 || h <= 0.0 || self.misses_what_shows(y, h) {
            return;
        }
        let (path, brush) = (self.rounded_rect_path((x, y, w, h), r), self.solid_brush(argb));
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipFillPath(self.graphics, brush, path);
            gp::GdipDeleteBrush(brush);
            gp::GdipDeletePath(path);
        }
    }

    pub(crate) fn stroke_rr(&self, (x, y, w, h): Bx, r: f32, width: f32, argb: u32) {
        if !self.draws_shapes() || self.misses_what_shows(y, h) {
            return;
        }
        let (path, pen) = (self.rounded_rect_path((x, y, w, h), r), self.round_pen(argb, width));
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipDrawPath(self.graphics, pen, path);
            gp::GdipDeletePen(pen);
            gp::GdipDeletePath(path);
        }
    }

    pub(crate) fn boxed(&self, (x, y, w, h): Bx, r: f32, fill: u32, edge: Option<u32>) {
        match edge {
            Some(edge) => {
                let one_px = self.s.floor().max(1.0) / self.s;
                self.fill_rr((x, y, w, h), r, op(edge));
                self.fill_rr((x + one_px, y + one_px, w - 2.0 * one_px, h - 2.0 * one_px), (r - one_px).max(0.0), op(fill));
            }
            None => self.fill_rr((x, y, w, h), r, op(fill)),
        }
    }

    pub(crate) fn stroke_dash(&self, bx: Bx, r: f32, width: f32, argb: u32, style: gp::DashStyle) {
        if !self.draws_shapes() {
            return;
        }
        let (path, pen) = (self.rounded_rect_path(bx, r), self.round_pen(argb, width));
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipSetPenLineCap197819(pen, gp::LineCapFlat, gp::LineCapFlat, gp::DashCapFlat);
            gp::GdipSetPenDashStyle(pen, style);
            gp::GdipDrawPath(self.graphics, pen, path);
            gp::GdipDeletePen(pen);
            gp::GdipDeletePath(path);
        }
    }

    pub(crate) fn dash_line(&self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), width: f32, argb: u32) {
        if !self.draws_shapes() {
            return;
        }
        let (s, pen) = (self.s, self.round_pen(argb, width));
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipSetPenDashStyle(pen, gp::DashStyleDot);
            gp::GdipDrawLine(self.graphics, pen, x0 * s, y0 * s, x1 * s, y1 * s);
            gp::GdipDeletePen(pen);
        }
    }

    pub(crate) fn circle(&self, cx: f32, cy: f32, r: f32, fill: Option<u32>, edge: Option<(u32, f32)>) {
        if !self.draws_shapes() || self.misses_what_shows(cy - r, 2.0 * r) {
            return;
        }
        let s = self.s;
        let (x, y, d) = ((cx - r) * s, (cy - r) * s, 2.0 * r * s);
        if let Some(argb) = fill {
            let brush = self.solid_brush(argb);
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe {
                gp::GdipFillEllipse(self.graphics, brush, x, y, d, d);
                gp::GdipDeleteBrush(brush);
            }
        }
        if let Some((argb, width)) = edge {
            let pen = self.round_pen(argb, width);
            // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
            unsafe {
                gp::GdipDrawEllipse(self.graphics, pen, x, y, d, d);
                gp::GdipDeletePen(pen);
            }
        }
    }

    fn points_px(&self, points: &[(f32, f32)]) -> Vec<gp::PointF> {
        points.iter().map(|(x, y)| gp::PointF { X: x * self.s, Y: y * self.s }).collect()
    }

    pub(crate) fn lines(&self, points: &[(f32, f32)], width: f32, argb: u32) {
        if !self.draws_shapes() {
            return;
        }
        let points = self.points_px(points);
        let pen = self.round_pen(argb, width);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipDrawLines(self.graphics, pen, points.as_ptr(), points.len() as i32);
            gp::GdipDeletePen(pen);
        }
    }

    pub(crate) fn polygon(&self, points: &[(f32, f32)], fill: u32, (edge, width): (u32, f32)) {
        if !self.draws_shapes() {
            return;
        }
        let points = self.points_px(points);
        let (brush, pen) = (self.solid_brush(fill), self.round_pen(edge, width));
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipFillPolygon(self.graphics, brush, points.as_ptr(), points.len() as i32, gp::FillModeAlternate);
            gp::GdipDrawPolygon(self.graphics, pen, points.as_ptr(), points.len() as i32);
            gp::GdipDeleteBrush(brush);
            gp::GdipDeletePen(pen);
        }
    }

    pub(crate) fn gradient(&self, x: f32, y: f32, w: f32, h: f32, a: u32, b: u32) {
        if !self.draws_shapes() {
            return;
        }
        let s = self.s;
        let rect = gp::RectF { X: x * s, Y: y * s, Width: w * s, Height: h * s };
        let mut brush = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipCreateLineBrushFromRectWithAngle(&rect, op(a), op(b), CSS_120DEG_IN_GDIPLUS, true, gp::WrapModeTile, &mut brush);
            gp::GdipFillRectangle(self.graphics, brush.cast(), rect.X, rect.Y, rect.Width, rect.Height);
            gp::GdipDeleteBrush(brush.cast());
        }
    }

    pub(crate) fn rule(&self, x: f32, y: f32, w: f32, argb: u32) {
        let s = self.s;
        self.fill_rr((x, (y * s).round() / s, w, 1.0 / s), 0.0, argb);
    }

    pub(crate) fn picture_rr(&self, (x, y, w, h): Bx, r: f32, p: &Picture) {
        if !self.draws_shapes() || !p.holds_all_its_pixels() {
            return;
        }
        let image = bitmap_over(p, PIXEL_FORMAT_32BPP_ARGB);
        if image.is_null() {
            return;
        }
        let mut brush = std::ptr::null_mut();
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipCreateTexture(image.cast(), gp::WrapModeClamp, &mut brush);
            if !brush.is_null() {
                gp::GdipTranslateTextureTransform(brush, (x * self.s).round(), (y * self.s).round(), gp::MatrixOrderAppend);
                let path = self.rounded_rect_path((x, y, w, h), r);
                gp::GdipFillPath(self.graphics, brush.cast(), path);
                gp::GdipDeletePath(path);
                gp::GdipDeleteBrush(brush.cast());
            }
            gp::GdipDisposeImage(image.cast());
        }
    }

    pub(crate) fn image(&self, x: f32, y: f32, p: &Picture) {
        if !self.draws_shapes() || !p.holds_all_its_pixels() {
            return;
        }
        let image = bitmap_over(p, PIXEL_FORMAT_32BPP_PARGB);
        if image.is_null() {
            return;
        }
        let mut was = gp::InterpolationModeDefault;
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe {
            gp::GdipGetInterpolationMode(self.graphics, &mut was);
            gp::GdipSetInterpolationMode(self.graphics, gp::InterpolationModeNearestNeighbor);
            gp::GdipDrawImageRectI(self.graphics, image.cast(), (x * self.s).round() as i32, (y * self.s).round() as i32, p.w, p.h);
            gp::GdipSetInterpolationMode(self.graphics, was);
            gp::GdipDisposeImage(image.cast());
        }
    }

    pub(crate) fn icon(&self, x: f32, y: f32, size: f32, icon: HICON) {
        if !self.draw || icon.is_invalid() {
            return;
        }
        let (px, py, side) = ((x * self.s).round() as i32 - self.origin_px.0, (y * self.s).round() as i32 - self.origin_px.1, (size * self.s).round() as i32);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        self.with_gdi_dc(|dc| unsafe { let _ = DrawIconEx(dc, px, py, icon, side, side, 0, None, DI_NORMAL); });
    }

    pub(crate) fn logo(&self, x: f32, y: f32) {
        let squares = self.t.b.logo;
        for (i, (dx, dy)) in [(0.0, 0.0), (9.0, 0.0), (0.0, 9.0), (9.0, 9.0)].into_iter().enumerate() {
            self.fill_rr((x + dx, y + dy, 7.0, 7.0), 2.0, op(squares[i]));
        }
    }

    pub(crate) fn key_cap(&self, x: f32, y: f32, h: f32, key: &str, held: bool) -> f32 {
        let b = self.t.b;
        let (label, f) = match key {
            "Left" => ("\u{E72B}", F::IconTiny),
            "Right" => ("\u{E72A}", F::IconTiny),
            "Up" => ("\u{E74A}", F::IconTiny),
            "Down" => ("\u{E74B}", F::IconTiny),
            k => (k, F::Small),
        };
        let label_w = self.width(label, f);
        let w = (label_w + 2.0 * (h / 2.0 - 5.0) + 2.0).max(h);
        let (fill, edge) = if held { (b.held, b.acc) } else { (b.key, b.key_edge) };
        self.fill_rr((x, y + 1.0, w, h), 4.0, op(edge));
        self.boxed((x, y, w, h), 4.0, fill, Some(edge));
        self.text(x + (w - label_w) / 2.0, y, h, label, f, b.tx);
        w
    }
}

pub(crate) fn buffered(dc: HDC, x: i32, y: i32, w: i32, h: i32, f: impl FnOnce(HDC)) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let back = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, w.max(1), h.max(1));
        let old = SelectObject(back, bitmap.into());
        f(back);
        let _ = BitBlt(dc, x, y, w, h, Some(back), 0, 0, SRCCOPY);
        SelectObject(back, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(back);
    }
}

pub(crate) const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

pub(crate) struct Picture {
    pub(crate) w: i32,
    pub(crate) h: i32,
    pub(crate) px: Vec<u32>,
}

impl Picture {
    fn holds_all_its_pixels(&self) -> bool {
        self.px.len() == (self.w * self.h) as usize
    }
}

fn bitmap_over(p: &Picture, format: i32) -> *mut gp::GpBitmap {
    let mut image = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { gp::GdipCreateBitmapFromScan0(p.w, p.h, p.w * 4, format, Some(p.px.as_ptr().cast()), &mut image) };
    image
}

pub(crate) fn layered(hwnd: HWND, (x, y, w, h): (i32, i32, i32, i32), s: f32, t: Theme, f: impl FnOnce(&Canvas)) {
    if GDIPLUS_STARTED.get() != Some(true) || w <= 0 || h <= 0 {
        return;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    unsafe {
        let screen = GetDC(None);
        let back = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(back), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(back);
            ReleaseDC(None, screen);
            return;
        };
        let old = SelectObject(back, bitmap.into());
        let mut image = std::ptr::null_mut();
        gp::GdipCreateBitmapFromScan0(w, h, w * 4, PIXEL_FORMAT_32BPP_PARGB, Some(bits.cast_const().cast()), &mut image);
        let mut graphics = std::ptr::null_mut();
        if !image.is_null() {
            gp::GdipGetImageGraphicsContext(image.cast(), &mut graphics);
        }
        if !graphics.is_null() {
            draw_smoothly(graphics);
            let fonts = fonts(s);
            f(&Canvas { dc: back, graphics, draw: true, s, t, fonts: &fonts, origin_px: (0, 0), rows_that_show_px: None });
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let (at, size, from) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT::default());
            let _ = UpdateLayeredWindow(hwnd, Some(screen), Some(&at), Some(&size), Some(back), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
        if !image.is_null() {
            gp::GdipDisposeImage(image.cast());
        }
        SelectObject(back, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(back);
        ReleaseDC(None, screen);
    }
}

#[cfg(test)]
mod tests;
