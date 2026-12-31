use super::*;
use super::drag::Aim;
use super::layout::{Screen, Slot, Tile, grow_bx};

const CLOSE_X_ARM: f32 = 4.0;
const DARK_SHADOW_ALPHA: u8 = 128;
const LIGHT_SHADOW_ALPHA: u8 = 41;
const KEY_CAP_H: f32 = 20.0;
const GREYED_INK: f32 = 0.45;

#[derive(Clone, Copy)]
struct ShadowPicture {
    dc: HDC,
    reach: i32,
}

thread_local! {
    static SHADOW_PICTURES_BY_SCALE_AND_STRENGTH: RefCell<HashMap<(u32, u8), ShadowPicture>> = RefCell::new(HashMap::new());
}

#[derive(Default)]
pub(super) struct Marks {
    pub(super) hovered: Option<HWND>,
    pub(super) selected: Option<HWND>,
    pub(super) dragged: Option<HWND>,
    pub(super) dragged_tile: Option<usize>,
    pub(super) aim: Option<Aim>,
    pub(super) hovered_tile: Option<usize>,
    pub(super) bar: Option<Bar>,
}

pub(super) fn draw_close_x(c: &Canvas, x: f32, y: f32, hot: bool) {
    let (b, hc) = (c.t.b, c.t.hc);
    let (fill, edge, ink) = match (hot, hc) {
        (true, false) => (WINDOWS_CLOSE_RED, None, 0xFFFFFF),
        (true, true) => (b.acc, None, b.on_acc),
        _ => (b.card, Some(b.line), b.tx),
    };
    c.boxed((x, y, CLOSE_BUTTON, CLOSE_BUTTON), CLOSE_BUTTON_RADIUS, fill, edge);
    let (middle, arm) = (CLOSE_BUTTON / 2.0, CLOSE_X_ARM);
    c.lines(&[(x + middle - arm, y + middle - arm), (x + middle + arm, y + middle + arm)], 1.0, op(ink));
    c.lines(&[(x + middle + arm, y + middle - arm), (x + middle - arm, y + middle + arm)], 1.0, op(ink));
}

pub(super) fn paint_close_button(button: HWND, hot: bool) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let owner = unsafe { GetWindow(button, GW_OWNER) }.unwrap_or(button);
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    let scale = unsafe { GetDpiForWindow(owner) } as f32 / 96.0;
    let mut rect = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetWindowRect(button, &mut rect); }
    let side = (CLOSE_BUTTON * scale).round() as i32;
    ui::canvas::layered(button, (rect.left, rect.top, side, side), scale, ui::theme(), |c| draw_close_x(c, 0.0, 0.0, hot));
}

fn shadow_alphas(reach: i32, sigma: f32, strength: f32) -> Vec<u8> {
    let erf_abramowitz_stegun = |x: f32| {
        let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
        let y = 1.0 - ((((1.061_405_4 * t - 1.453_152) * t + 1.421_413_8) * t - 0.284_496_74) * t + 0.254_829_6) * t * (-x * x).exp();
        y.copysign(x)
    };
    let cover = |distance: f32| 0.5 * (1.0 + erf_abramowitz_stegun(distance / (sigma * std::f32::consts::SQRT_2)));
    let side = 4 * reach + 1;
    let (near, far) = (reach as f32, (3 * reach + 1) as f32);
    let along: Vec<f32> = (0..side).map(|px| px as f32 + 0.5).map(|center| (cover(center - near) + cover(far - center) - 1.0).max(0.0)).collect();
    (0..side * side).map(|k| (strength * along[(k % side) as usize] * along[(k / side) as usize] * 255.0).round().clamp(0.0, 255.0) as u8).collect()
}

fn premultiplied_black(alpha: u8) -> u32 {
    (alpha as u32) << 24
}

fn shadow_picture(scale: f32, strength: u8) -> Option<ShadowPicture> {
    let key = ((scale * 100.0).round() as u32, strength);
    if let Some(&made) = SHADOW_PICTURES_BY_SCALE_AND_STRENGTH.with_borrow(|pictures| pictures.get(&key).copied()).as_ref() {
        return Some(made);
    }
    let sigma = SHADOW_BLUR / 2.0 * scale;
    let reach = (3.0 * sigma).ceil() as i32;
    let side = 4 * reach + 1;
    let alphas = shadow_alphas(reach, sigma, strength as f32 / 255.0);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side, biHeight: -side, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (side * side) as usize);
        for (pixel, &alpha) in pixels.iter_mut().zip(&alphas) {
            *pixel = premultiplied_black(alpha);
        }
        SelectObject(dc, bitmap.into());
        let made = ShadowPicture { dc, reach };
        SHADOW_PICTURES_BY_SCALE_AND_STRENGTH.with_borrow_mut(|pictures| pictures.insert(key, made));
        Some(made)
    }
}

fn draw_shadow(dc: HDC, rect: RECT, scale: f32, strength: u8) {
    let Some(ShadowPicture { dc: picture, reach }) = shadow_picture(scale, strength) else { return };
    let down = (SHADOW_DOWN * scale).round() as i32;
    let spot = RECT { left: rect.left - reach, top: rect.top + down - reach, right: rect.right + reach, bottom: rect.bottom + down + reach };
    let (spot_w, spot_h) = (spot.right - spot.left, spot.bottom - spot.top);
    let (corner_w, corner_h) = ((2 * reach).min(spot_w / 2), (2 * reach).min(spot_h / 2));
    let columns = [(spot.left, corner_w, 0, 2 * reach), (spot.left + corner_w, spot_w - 2 * corner_w, 2 * reach, 1), (spot.right - corner_w, corner_w, 2 * reach + 1, 2 * reach)];
    let rows = [(spot.top, corner_h, 0, 2 * reach), (spot.top + corner_h, spot_h - 2 * corner_h, 2 * reach, 1), (spot.bottom - corner_h, corner_h, 2 * reach + 1, 2 * reach)];
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
    for (x, w, source_x, source_w) in columns {
        for (y, h, source_y, source_h) in rows {
            if w > 0 && h > 0 {
                // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
                unsafe { let _ = AlphaBlend(dc, x, y, w, h, picture, source_x, source_y, source_w, source_h, blend); }
            }
        }
    }
}

fn shadow_strength(theme: &Theme) -> Option<u8> {
    match () {
        _ if theme.hc || settings::get().fastest => None,
        _ if theme.dark => Some(DARK_SHADOW_ALPHA),
        _ => Some(LIGHT_SHADOW_ALPHA),
    }
}

enum Piece {
    KeyCap(String),
    MouseCap(String),
    Text(String, F, u32),
    Icon(&'static str, u32),
}

struct BarItem {
    pieces: Vec<Piece>,
    greyed: bool,
}

struct BarItems {
    items: Vec<BarItem>,
    gap_inside_an_item: f32,
}

fn item(pieces: Vec<Piece>, greyed: bool) -> BarItem {
    BarItem { pieces, greyed }
}

fn bar_items(screen: &Screen, bar: Bar, theme: &Theme) -> BarItems {
    let b = theme.b;
    let key = |k: &str| Piece::KeyCap(k.into());
    let small = |text: &str| Piece::Text(text.into(), F::Small, b.tx2);
    match bar {
        Bar::Keys => {
            let spread_empty = screen.slots.is_empty();
            let nothing_to_drag = spread_empty && screen.tiles.iter().all(|tile| tile.minis_back_to_front.is_empty());
            let last = screen.tiles.len().to_string();
            let items = vec![
                item(vec![key("Enter"), small("Go to")], spread_empty),
                item(vec![Piece::MouseCap("Drag".into()), small("Move")], nothing_to_drag),
                item(vec![key("1"), small("–"), key(&last), small("Show workspace")], false),
                item(vec![key("Ctrl"), key("W"), small("Close window")], spread_empty),
                item(vec![key("Esc"), small("Cancel")], false),
            ];
            BarItems { items, gap_inside_an_item: 8.0 }
        }
        Bar::Drag | Bar::DragWorkspace => {
            let drop = if bar == Bar::Drag { "Drop on a workspace" } else { "Drop between workspaces, on any screen" };
            BarItems { items: vec![item(vec![small(drop)], false), item(vec![key("Esc"), small("Cancel")], false)], gap_inside_an_item: 8.0 }
        }
        Bar::Note(note) => {
            let NoteWords { icon, line, under, warns } = note.words();
            let pieces = vec![Piece::Icon(icon, if warns { b.warn } else { b.tx2 }), Piece::Text(line.into(), F::Bold, b.tx), small(under)];
            BarItems { items: vec![item(pieces, false)], gap_inside_an_item: 12.0 }
        }
    }
}

fn cap_w(c: &Canvas, key: &str) -> f32 {
    (c.width(key, F::Small) + 12.0).max(20.0)
}

fn piece_w(c: &Canvas, piece: &Piece) -> f32 {
    match piece {
        Piece::KeyCap(key) | Piece::MouseCap(key) => cap_w(c, key),
        Piece::Text(text, font, _) => c.width(text, *font),
        Piece::Icon(icon, _) => c.width(icon, F::Icon),
    }
}

pub(super) fn bar_box(c: &Canvas, screen: &Screen, bar: Bar) -> Bx {
    let BarItems { items, gap_inside_an_item } = bar_items(screen, bar, &c.t);
    let inner: f32 = items.iter().map(|item| item.pieces.iter().map(|piece| piece_w(c, piece)).sum::<f32>() + gap_inside_an_item * (item.pieces.len() as f32 - 1.0)).sum();
    let w = 2.0 * BAR_PAD + inner + BAR_GAP * (items.len() as f32 - 1.0);
    let (screen_w, screen_h) = screen.size();
    let (screen_w, screen_h) = (screen_w as f32 / screen.scale, screen_h as f32 / screen.scale);
    ((screen_w - w) / 2.0, screen_h - BAR_ABOVE_BOTTOM - BAR_H, w, BAR_H)
}

fn draw_bar(c: &Canvas, screen: &Screen, bar: Bar, at: Bx) {
    let (b, scale) = (c.t.b, c.s);
    c.fill_rr(at, 8.0, op(b.card));
    c.stroke_rr(grow_bx(at, 0.5 / scale), 8.5, 1.0 / scale, floating_ring_color(&c.t));
    let BarItems { items, gap_inside_an_item } = bar_items(screen, bar, &c.t);
    let key_y = at.1 + (BAR_H - KEY_CAP_H) / 2.0;
    let mut x = at.0 + BAR_PAD;
    for BarItem { pieces, greyed } in items {
        let fade = |color: u32| if greyed { mix(b.card, color, GREYED_INK) } else { color };
        for (k, piece) in pieces.iter().enumerate() {
            if k > 0 {
                x += gap_inside_an_item;
            }
            let w = piece_w(c, piece);
            match piece {
                Piece::KeyCap(key) => {
                    let shadow_below = (x, key_y + 1.0, w, KEY_CAP_H);
                    c.fill_rr(shadow_below, 4.0, op(fade(b.key_edge)));
                    c.boxed((x, key_y, w, KEY_CAP_H), 4.0, fade(b.key), Some(fade(b.key_edge)));
                    c.text(x + (w - c.width(key, F::Small)) / 2.0, key_y, KEY_CAP_H, key, F::Small, fade(b.tx));
                }
                Piece::MouseCap(key) => {
                    c.stroke_dash(grow_bx((x, key_y, w, KEY_CAP_H), -0.5 / scale), 4.0, 1.0 / scale, op(fade(b.key_edge)), gp::DashStyleDash);
                    c.text(x + (w - c.width(key, F::Small)) / 2.0, key_y, KEY_CAP_H, key, F::Small, fade(b.tx));
                }
                Piece::Text(text, font, color) => {
                    let line_h = if matches!(font, F::Small) { 16.0 } else { 20.0 };
                    c.text(x, at.1 + (BAR_H - line_h) / 2.0, line_h, text, *font, fade(*color));
                }
                Piece::Icon(icon, color) => c.text(x, at.1, BAR_H, icon, F::Icon, *color),
            }
            x += w;
        }
        x += BAR_GAP;
    }
}

fn floating_ring_color(theme: &Theme) -> u32 {
    match () {
        _ if theme.hc => op(theme.b.tx),
        _ if theme.dark => alpha(0xFFFFFF, 0.10),
        _ => alpha(0x000000, 0.10),
    }
}

fn chip_w(c: &Canvas, workspace: usize) -> f32 {
    (c.width(&(workspace + 1).to_string(), F::SmallBold) + 10.0).max(20.0)
}

fn chip_and_name(c: &Canvas, tile: Bx, top: f32, workspace: usize, name: &str, full: bool) -> f32 {
    let chip_width = chip_w(c, workspace);
    let name = c.fit_name(name, F::Small, tile.2 - chip_width - CHIP_TO_NAME);
    let total = chip_width + if name.is_empty() { 0.0 } else { CHIP_TO_NAME + c.width(&name, F::Small) };
    let left = tile.0 + (tile.2 - total) / 2.0;
    chip(c, left + chip_width / 2.0, top, workspace, full);
    if !name.is_empty() {
        c.text(left + chip_width + CHIP_TO_NAME, top, CHIP_H, &name, F::Small, c.t.b.tx);
    }
    left + chip_width / 2.0
}

fn chip(c: &Canvas, center_x: f32, top: f32, workspace: usize, full: bool) {
    let (b, hc) = (c.t.b, c.t.hc);
    let color = b.ws[workspace.min(8)];
    let label = (workspace + 1).to_string();
    let label_w = c.width(&label, F::SmallBold);
    let w = chip_w(c, workspace);
    let at = (center_x - w / 2.0, top, w, CHIP_H);
    let (fill, edge, ink) = match () {
        _ if full => (color, (b.ws_edge > 0.0).then(|| mix(color, 0, b.ws_edge)), b.on_ws[workspace.min(8)]),
        _ if hc => (b.card, Some(b.tx), b.tx),
        _ => (mix(b.card, color, 0.4), Some(mix(b.card, color, 0.7)), b.tx),
    };
    c.boxed(at, 4.0, fill, edge);
    c.text(at.0 + (w - label_w) / 2.0, top, CHIP_H, &label, F::SmallBold, ink);
}

fn window_label(c: &Canvas, screen: &Screen, slot: &Slot, labels_always: bool) {
    let (b, scale) = (c.t.b, c.s);
    let band = screen.label_rect(slot, labels_always);
    let (x, y, w) = (band.left as f32 / scale + LABEL_PAD, band.top as f32 / scale, (band.right - band.left) as f32 / scale - 2.0 * LABEL_PAD);
    let pin = "\u{E718}";
    let pin_w = c.width(pin, F::IconSmall);
    let lead = if labels_always { ICON + ICON_GAP } else { 0.0 } + if slot.pinned { pin_w + ICON_GAP } else { 0.0 };
    let title = c.fit(&slot.title, F::Body, (w - lead).max(0.0));
    let mut at_x = x + ((w - lead - c.width(&title, F::Body)) / 2.0).max(0.0);
    if labels_always {
        c.icon(at_x, y + (LABEL_BAND - ICON) / 2.0, ICON, slot.icon);
        at_x += ICON + ICON_GAP;
    }
    if slot.pinned {
        c.text(at_x, y, LABEL_BAND, pin, F::IconSmall, b.tx2);
        at_x += pin_w + ICON_GAP;
    }
    c.text(at_x, y, LABEL_BAND, &title, F::Body, b.tx);
}

fn dip_box(c: &Canvas, rect: RECT) -> Bx {
    let dip = |px: i32| px as f32 / c.s;
    (dip(rect.left), dip(rect.top), dip(rect.right - rect.left), dip(rect.bottom - rect.top))
}

fn draw(c: &Canvas, screen: &Screen, marks: &Marks) {
    let b = c.t.b;
    draw_band(c, screen);
    for (i, tile) in screen.tiles.iter().enumerate() {
        draw_tile(c, screen, marks, i, tile);
    }
    for slot in &screen.slots {
        draw_spread_window(c, screen, marks, slot);
    }
    let area = dip_box(c, screen.spread_area());
    if screen.slots.is_empty() {
        let text_w = c.width("No windows", F::Body);
        c.text(area.0 + (area.2 - text_w) / 2.0, area.1 + (area.3 - 20.0) / 2.0, 20.0, "No windows", F::Body, b.tx2);
    }
    if marks.aim == Some(Aim::Spread) {
        c.stroke_rr(grow_bx(area, SPREAD_AIM_RING_OUT + RING_WIDTH / 2.0), 8.0 + RING_WIDTH / 2.0, RING_WIDTH, op(b.acc));
    }
    if let Some(Aim::Gap(gap)) = marks.aim
        && let Some(mark) = screen.gap_mark(gap)
    {
        c.fill_rr(dip_box(c, mark), GAP_MARK_W / 2.0, op(b.acc));
    }
    if let Some(bar) = marks.bar {
        draw_bar(c, screen, bar, bar_box(&c.measuring(), screen, bar));
    }
}

fn draw_band(c: &Canvas, screen: &Screen) {
    let b = c.t.b;
    let dip = |px: i32| px as f32 / c.s;
    let (w, _) = screen.size();
    let band = screen.band_h();
    c.fill_rr((0.0, 0.0, dip(w), dip(band)), 0.0, op(b.card));
    c.rule(0.0, dip(band - 1), dip(w), op(b.line));
}

fn draw_tile(c: &Canvas, screen: &Screen, marks: &Marks, i: usize, tile: &Tile) {
    let b = c.t.b;
    let at = dip_box(c, tile.rect);
    draw_tile_ring(c, screen, marks, i, at);
    draw_tile_face(c, screen, tile, at);
    draw_minis_with_no_preview(c, tile.minis_back_to_front.iter());
    if marks.dragged_tile == Some(i) {
        if c.t.hc {
            c.stroke_dash(grow_bx(at, TILE_RING_GAP + RING_WIDTH / 2.0), 4.0, RING_WIDTH, op(b.tx), gp::DashStyleDash);
        } else {
            c.fill_rr(at, 4.0, alpha(b.card, 0.6));
        }
    }
    let chip_center = chip_and_name(c, at, at.1 + at.3 + TILE_TO_CHIP, i, &tile.name, i == screen.shown);
    if screen.marked_by_workspace.iter().any(|mark| mark.0 == i) {
        let top = at.1 + at.3 + TILE_TO_CHIP + CHIP_H + CHIP_TO_MARK;
        c.fill_rr((chip_center - MARK_DOT / 2.0, top, MARK_DOT, MARK_DOT), MARK_DOT / 2.0, op(b.acc));
    }
}

fn draw_minis_with_no_preview<'a>(c: &Canvas, minis: impl Iterator<Item = &'a Slot>) {
    let b = c.t.b;
    for mini in minis.filter(|mini| mini.shown_as_card) {
        let mini_at = dip_box(c, mini.rect);
        c.boxed(mini_at, 0.0, b.card, Some(b.line));
        if mini_at.2 >= MINI_ICON && mini_at.3 >= MINI_ICON {
            c.icon(mini_at.0 + (mini_at.2 - MINI_ICON) / 2.0, mini_at.1 + (mini_at.3 - MINI_ICON) / 2.0, MINI_ICON, mini.icon);
        }
    }
}

fn draw_tile_ring(c: &Canvas, screen: &Screen, marks: &Marks, i: usize, at: Bx) {
    let (b, hc) = (c.t.b, c.t.hc);
    let px1 = 1.0 / c.s;
    let aimed = marks.aim == Some(Aim::Tile(i));
    if aimed || i == screen.shown {
        let (color, width) = if aimed { (b.acc, if hc { HIGH_CONTRAST_AIM_RING } else { RING_WIDTH }) } else { (b.tx, RING_WIDTH) };
        c.fill_rr(grow_bx(at, TILE_RING_GAP + width), 4.0 + TILE_RING_GAP + width, op(color));
        c.fill_rr(grow_bx(at, TILE_RING_GAP), 4.0 + TILE_RING_GAP, op(b.card));
    } else if marks.hovered_tile == Some(i) && hc {
        c.stroke_dash(grow_bx(at, px1 / 2.0), 4.0, px1, op(b.tx), gp::DashStyleDot);
    } else {
        c.fill_rr(grow_bx(at, px1), 4.0 + px1, op(if marks.hovered_tile == Some(i) { b.tx2 } else { b.line }));
    }
}

fn draw_tile_face(c: &Canvas, screen: &Screen, tile: &Tile, at: Bx) {
    match (&tile.decoded_picture, &screen.tile_face) {
        (Some(picture), _) => {
            c.picture_rr(at, 4.0, picture);
            let dim_as_on_screen = crate::backdrop::paint::dim_alpha(settings::get().wallpaper_dim) as u32;
            if dim_as_on_screen > 0 {
                c.fill_rr(at, 4.0, dim_as_on_screen << 24);
            }
        }
        (None, Face::Picture(picture)) => c.picture_rr(at, 4.0, picture),
        (None, Face::Color(color)) => c.fill_rr(at, 4.0, op(*color)),
        (None, Face::Card) => c.fill_rr(at, 4.0, op(c.t.b.card)),
    }
}

fn draw_spread_window(c: &Canvas, screen: &Screen, marks: &Marks, slot: &Slot) {
    let (b, hc) = (c.t.b, c.t.hc);
    let px1 = 1.0 / c.s;
    let at = dip_box(c, slot.rect);
    let dragged = marks.dragged == Some(slot.hwnd);
    if slot.shown_as_card {
        c.boxed(at, 0.0, b.card, Some(b.line));
        let top = at.1 + (at.3 - (CARD_ICON + 8.0 + 20.0)) / 2.0;
        c.icon(at.0 + (at.2 - CARD_ICON) / 2.0, top, CARD_ICON, slot.icon);
        let title = c.fit(&slot.title, F::Body, at.2 - 2.0 * CARD_PAD);
        c.text(at.0 + (at.2 - c.width(&title, F::Body)) / 2.0, top + CARD_ICON + 8.0, 20.0, &title, F::Body, b.tx);
        if dragged && !hc {
            c.fill_rr(at, 0.0, alpha(b.bg, 0.6));
        }
    } else {
        c.stroke_rr(grow_bx(at, px1 / 2.0), 0.0, px1, floating_ring_color(&c.t));
    }
    if dragged && hc {
        c.stroke_dash(grow_bx(at, RING_GAP + RING_WIDTH / 2.0), 0.0, RING_WIDTH, op(b.tx), gp::DashStyleDash);
    }
    let (chosen, pointed) = (marks.selected == Some(slot.hwnd), marks.hovered == Some(slot.hwnd));
    if chosen {
        c.stroke_rr(grow_bx(at, RING_GAP + RING_WIDTH / 2.0), 0.0, RING_WIDTH, op(b.acc));
    } else if pointed && hc {
        c.stroke_dash(grow_bx(at, RING_GAP + px1 / 2.0), 0.0, px1, op(b.tx), gp::DashStyleDot);
    } else if pointed {
        c.stroke_rr(grow_bx(at, RING_GAP + RING_WIDTH / 2.0), 0.0, RING_WIDTH, op(b.tx3));
    }
    match screen.labels_laid_out_for {
        Labels::Always => window_label(c, screen, slot, true),
        Labels::Hover if chosen || pointed => window_label(c, screen, slot, false),
        _ => {}
    }
}

fn fill_all(dc: HDC, (w, h): (i32, i32), color: u32) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let brush = CreateSolidBrush(ui::color::cref(color));
        FillRect(dc, &RECT { left: 0, top: 0, right: w, bottom: h }, brush);
        let _ = DeleteObject(brush.into());
    }
}

pub(super) fn paint_screen(dc: HDC, size: (i32, i32), screen: &Screen, marks: &Marks, (origin_x, origin_y): (i32, i32), theme: Theme) {
    let fonts = ui::fonts::fonts(screen.scale);
    fill_all(dc, size, theme.b.bg);
    if let Some(strength) = shadow_strength(&theme) {
        let shift = |rect: RECT| RECT { left: rect.left - origin_x, top: rect.top - origin_y, right: rect.right - origin_x, bottom: rect.bottom - origin_y };
        for slot in screen.slots.iter().filter(|slot| !slot.shown_as_card) {
            draw_shadow(dc, shift(slot.rect), screen.scale, strength);
        }
        if let Some(bar) = marks.bar {
            let (x, y, w, h) = bar_box(&Canvas::new(dc, false, screen.scale, theme, &fonts), screen, bar);
            let px = |dip: f32| (dip * screen.scale).round() as i32;
            draw_shadow(dc, shift(RECT { left: px(x), top: px(y), right: px(x + w), bottom: px(y + h) }), screen.scale, strength);
        }
    }
    draw(&Canvas::new(dc, true, screen.scale, theme, &fonts).shifted(origin_x, origin_y), screen, marks);
}

fn paint_open_or_leaving_popup(dc: HDC, popup: HWND, size: (i32, i32), origin: (i32, i32), theme: Theme) {
    let drawn = SESSION.with_borrow(|session| {
        let Some(session) = session.as_ref() else { return false };
        let Some(i) = session.screens.iter().position(|screen| screen.popup == popup) else { return false };
        paint_screen(dc, size, &session.screens[i], &session.marks(i), origin, theme);
        true
    });
    if drawn {
        return;
    }
    LEAVING.with_borrow(|leaving| {
        if let Some(screen) = leaving.iter().flat_map(|leaving| &leaving.screens).find(|screen| screen.popup == popup) {
            paint_screen(dc, size, screen, &Marks::default(), origin, theme);
        }
    });
}

pub(super) fn paint_ghost_tile(dc: HDC, size: (i32, i32), screen: &Screen, tile: &Tile, theme: Theme) {
    let fonts = ui::fonts::fonts(screen.scale);
    fill_all(dc, size, theme.b.card);
    let c = Canvas::new(dc, true, screen.scale, theme, &fonts).shifted(tile.rect.left, tile.rect.top);
    draw_tile_face(&c, screen, tile, dip_box(&c, tile.rect));
    draw_minis_with_no_preview(&c, tile.minis_back_to_front.iter().filter(|mini| !mini.pinned));
}

pub(super) fn paint_ghost(popup: HWND) {
    let mut paint_info = PAINTSTRUCT::default();
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(popup, &mut paint_info) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetClientRect(popup, &mut client); }
    let (size, theme) = ((client.right, client.bottom), ui::theme());
    ui::canvas::buffered(dc, 0, 0, size.0, size.1, |buffer| {
        SESSION.with(|cell| {
            let session = cell.try_borrow().ok();
            match session.as_ref().and_then(|session| session.as_ref()?.dragged_workspace()) {
                Some((screen, tile)) => paint_ghost_tile(buffer, size, screen, tile, theme),
                None => fill_all(buffer, size, theme.b.card),
            }
        });
    });
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = EndPaint(popup, &paint_info); }
}

pub(super) fn paint(popup: HWND) {
    let mut paint_info = PAINTSTRUCT::default();
    let mut client = RECT::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { BeginPaint(popup, &mut paint_info) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { let _ = GetClientRect(popup, &mut client); }
    let dirty = paint_info.rcPaint;
    let size = (dirty.right - dirty.left, dirty.bottom - dirty.top);
    let theme = ui::theme();
    ui::canvas::buffered(dc, dirty.left, dirty.top, size.0, size.1, |buffer| paint_open_or_leaving_popup(buffer, popup, size, (dirty.left, dirty.top), theme));
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { let _ = EndPaint(popup, &paint_info); }
    if paint_info.rcPaint == client {
        first_full_paint_done(popup);
    }
    tell_narrator(popup);
}

#[cfg(test)]
mod tests;
