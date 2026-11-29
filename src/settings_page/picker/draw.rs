use super::*;
use crate::settings_page::cards::colors::{ACCENT, ws_index};

const RING_OUTER_DIP: f32 = 100.0;
const RING_INNER_DIP: f32 = 80.0;
const SQUARE_HALF_DIP: f32 = 52.0;
const ROOM_FOR_THE_FOCUS_CIRCLE_AROUND_THE_RING_MARK: f32 = 8.0;
const BITMAP_HALF_DIP: f32 = RING_OUTER_DIP + ROOM_FOR_THE_FOCUS_CIRCLE_AROUND_THE_RING_MARK;
const BITMAP_LEFT_IN_THE_CARD: f32 = 164.0;
const BITMAP_TOP_IN_THE_CARD: f32 = 62.0;
const SQUARE_CORNER_DIP: f32 = 3.0;
const SQUARE_HIT_SLACK: f32 = 8.0;
const RING_HIT_SLACK: f32 = 6.0;
const RING_HIT_REACH: f32 = RING_OUTER_DIP + RING_HIT_SLACK;
const FOOTER_TOP_IN_THE_CARD: f32 = 282.0;

impl Ctx<'_, '_> {
    pub(in crate::settings_page) fn pick_card(&mut self) {
        let w = self.w;
        let Some(p) = w.pick.as_ref() else { return };
        let Some(at) = p.placed else { return };
        if w.picker_scroll.is_some_and(|e| e.shows_the_card_at_the_end) {
            return;
        }
        let wi = ws_index(p.key);
        self.draw_card_back(at);
        self.draw_header(p, at, wi);
        self.draw_presets(p, at, wi);
        self.draw_wheel(p, at);
        let done_x = self.draw_done_and_cancel(p, at);
        self.draw_status_line(p, at, wi, done_x);
        self.hit_the_rest_of_the_card_last_so_every_part_wins_its_click(at);
    }

    fn draw_card_back(&mut self, Place { x, y, .. }: Place) {
        let t = self.cx.c.t;
        let b = t.b;
        if !t.hc {
            self.cx.c.fill_rr((x, y + 4.0, PICK_W, PICK_H), 8.0, ui::color::alpha(0, if t.dark { 0.30 } else { 0.08 }));
        }
        self.cx.c.fill_rr((x - 1.0, y - 1.0, PICK_W + 2.0, PICK_H + 2.0), 9.0, op(if t.hc { b.tx } else { mix(b.bg, b.tx, 0.10) }));
        self.cx.c.fill_rr((x, y, PICK_W, PICK_H), 8.0, op(b.card));
    }

    fn draw_header(&mut self, p: &ColorPick, Place { x, y, .. }: Place, wi: Option<usize>) {
        let t = self.cx.c.t;
        let b = t.b;
        let changed = p.color != p.color_at_open;
        let pale = if t.hc { op(b.tx) } else if t.dark { op(mix(b.bg, b.tx, 0.10)) } else { ui::color::alpha(0, 0.10) };
        let (hx, hy) = (x + 16.0, y + 12.0);
        let chip_w = match wi {
            None => 22.0,
            Some(_) if changed => 40.0,
            Some(_) => 28.0,
        };
        if wi.is_none() {
            self.cx.c.circle(hx + 11.0, hy + 14.0, 11.0, Some(op(p.color)), None);
            self.cx.c.circle(hx + 11.0, hy + 14.0, 10.5, None, Some((pale, 1.0)));
        } else {
            self.cx.c.fill_rr((hx, hy + 3.0, chip_w, 22.0), 4.0, op(if changed { p.color_at_open } else { p.color }));
            if changed {
                self.cx.c.fill_rr((hx + 20.0, hy + 3.0, 20.0, 22.0), 4.0, op(p.color));
                self.cx.c.fill_rr((hx + 20.0, hy + 3.0, 4.0, 22.0), 0.0, op(p.color));
                self.cx.c.fill_rr((hx + 20.0, hy + 3.0, 1.0, 22.0), 0.0, op(b.card));
            }
            let outline_over_the_fill_so_a_pale_color_shows = pale;
            self.cx.c.stroke_rr((hx + 0.5, hy + 3.5, chip_w - 1.0, 21.0), 3.5, 1.0, outline_over_the_fill_so_a_pale_color_shows);
        }
        let title = wi.map_or("Accent".to_string(), |i| format!("Workspace {}", i + 1));
        self.cx.c.text(hx + chip_w + 10.0, hy, 28.0, &title, F::Bold, b.tx);
        let now = format!("#{:06X}", p.color);
        let right = x + PICK_W - 16.0 - self.cx.c.width(&now, F::Mono);
        self.cx.c.text(right, hy, 28.0, &now, F::Mono, b.tx);
        if changed {
            let was = format!("#{:06X} → ", p.color_at_open);
            self.cx.c.text(right - self.cx.c.width(&was, F::Mono), hy, 28.0, &was, F::Mono, b.tx2);
        }
        self.cx.c.text(x + 16.0, y + 44.0, 20.0, "des-k colors", F::SmallBold, b.tx2);
        self.cx.c.text(x + 172.0, y + 44.0, 20.0, "Any color", F::SmallBold, b.tx2);
    }

    fn draw_presets(&mut self, p: &ColorPick, Place { x, y, .. }: Place, wi: Option<usize>) {
        let b = self.cx.c.t.b;
        let kb = self.w.last_input_was_a_key;
        for (i, &c) in ui::PRESETS.iter().enumerate() {
            let (sx, sy) = (x + 16.0 + (i % PRESETS_PER_ROW) as f32 * 48.0, y + 68.0 + (i / PRESETS_PER_ROW) as f32 * 48.0);
            let bx = (sx, sy, 40.0, 40.0);
            let ink = ui::ink(c);
            self.cx.c.fill_rr(bx, 4.0, op(c));
            if b.ws_edge > 0.0 {
                self.cx.c.stroke_rr((sx + 0.5, sy + 0.5, 39.0, 39.0), 3.5, 1.0, op(mix(c, 0, b.ws_edge)));
            }
            if wi == Some(i) {
                self.cx.c.text(sx + 5.0, sy + 22.0, 16.0, &(i + 1).to_string(), F::SmallBold, ink);
            }
            if self.cx.hovered(Ctl::Preset(i)) {
                self.cx.cue(bx, ink);
            }
            if c == p.color {
                let (cx, cy) = (sx + 28.0, sy + 12.0);
                self.cx.c.circle(cx, cy, 9.0, Some(op(b.card)), Some((ui::color::alpha(0, 0.12), 1.0)));
                let iw = self.cx.c.width(I_OK, F::IconTiny);
                self.cx.icon(cx - iw / 2.0, cy - 9.0, 18.0, I_OK, F::IconTiny, b.tx);
            }
            if kb && p.focus == Stop::Swatches(i) {
                self.cx.c.stroke_rr((sx - 3.0, sy - 3.0, 46.0, 46.0), 7.0, 2.0, op(b.tx));
            }
            self.cx.hit(Ctl::Preset(i), bx, IN_OPEN_MENU);
        }
    }

    fn draw_wheel(&mut self, p: &ColorPick, at: Place) {
        let t = self.cx.c.t;
        let kb = self.w.last_input_was_a_key;
        let s = self.cx.c.s;
        let ((cx, cy), sq) = wheel_at(at, s);
        let WheelPx { side: n, ring_outer: ro, ring_inner: ri, .. } = wheel_px(s);
        let half = n as f32 / 2.0 / s;
        RING_PICTURE.with_borrow_mut(|r| {
            if r.as_ref().is_none_or(|(scale_bits, _)| *scale_bits != s.to_bits()) {
                *r = Some((s.to_bits(), toned_ring_picture(s)));
            }
            if let Some((_, pic)) = r {
                self.cx.c.image(cx - half, cy - half, pic);
            }
        });
        let hue = p.hsv.0;
        SQUARE_PICTURE.with_borrow_mut(|q| {
            if q.as_ref().is_none_or(|(scale_bits, hue_bits, _)| *scale_bits != s.to_bits() || *hue_bits != hue.to_bits()) {
                *q = Some((s.to_bits(), hue.to_bits(), saturation_and_value_square_picture(s, hue)));
            }
            if let Some((_, _, pic)) = q {
                self.cx.c.image(sq.0, sq.1, pic);
            }
        });
        if !t.dark && !t.hc {
            let line = ui::color::alpha(0, 0.10);
            self.cx.c.circle(cx, cy, ro / s - 0.5, None, Some((line, 1.0)));
            self.cx.c.circle(cx, cy, ri / s + 0.5, None, Some((line, 1.0)));
            self.cx.c.stroke_rr((sq.0 + 0.5, sq.1 + 0.5, sq.2 - 1.0, sq.3 - 1.0), 2.5, 1.0, line);
        }
        let (h, sat, val) = p.hsv;
        let (mr, a) = ((ro + ri) / 2.0 / s, h.to_radians());
        self.draw_picker_mark(cx + a.sin() * mr, cy - a.cos() * mr, 9.0, ui::color::ring_color(h.round()), kb && p.focus == Stop::Ring);
        self.draw_picker_mark(sq.0 + sat * sq.2, sq.1 + (1.0 - val) * sq.3, 7.0, p.color, kb && p.focus == Stop::Square);
        self.cx.hit(Ctl::Square, (sq.0 - SQUARE_HIT_SLACK, sq.1 - SQUARE_HIT_SLACK, sq.2 + 2.0 * SQUARE_HIT_SLACK, sq.3 + 2.0 * SQUARE_HIT_SLACK), IN_OPEN_MENU);
        self.cx.hit(Ctl::Ring, (cx - RING_HIT_REACH, cy - RING_HIT_REACH, 2.0 * RING_HIT_REACH, 2.0 * RING_HIT_REACH), IN_OPEN_MENU);
    }

    fn draw_done_and_cancel(&mut self, p: &ColorPick, Place { x, y, .. }: Place) -> f32 {
        let b = self.cx.c.t.b;
        let kb = self.w.last_input_was_a_key;
        let fy = y + FOOTER_TOP_IN_THE_CARD;
        let cw = (self.cx.c.width("Cancel", F::Body) + 28.0).max(96.0);
        let dw = (self.cx.c.width("Done", F::Body) + 28.0).max(96.0);
        let (cancel_x, done_x) = (x + PICK_W - 16.0 - cw, x + PICK_W - 16.0 - cw - 8.0 - dw);
        let done = (done_x, fy, dw, 32.0);
        self.cx.c.fill_rr(done, 6.0, op(if self.cx.hovered(Ctl::PickDone) { mix(b.acc, b.card, 0.10) } else { b.acc }));
        if ui::color::contrast(b.acc, b.card) < 1.5 {
            self.cx.c.stroke_rr((done_x + 0.5, fy + 0.5, dw - 1.0, 31.0), 5.5, 1.0, op(b.tx2));
        }
        let lw = self.cx.c.width("Done", F::Body);
        self.cx.c.text(done_x + (dw - lw) / 2.0, fy, 32.0, "Done", F::Body, b.on_acc);
        let cancel = (cancel_x, fy, cw, 32.0);
        self.cx.field(cancel, if self.cx.hovered(Ctl::PickCancel) { mix(b.card, b.tx, 0.05) } else { b.card }, None);
        let lw = self.cx.c.width("Cancel", F::Body);
        self.cx.c.text(cancel_x + (cw - lw) / 2.0, fy, 32.0, "Cancel", F::Body, b.tx);
        for (bx, stop) in [(done, Stop::Done), (cancel, Stop::Cancel)] {
            if kb && p.focus == stop {
                self.cx.c.stroke_rr((bx.0 - 3.0, bx.1 - 3.0, bx.2 + 6.0, bx.3 + 6.0), 9.0, 2.0, op(b.tx));
            }
        }
        self.cx.hit(Ctl::PickDone, done, IN_OPEN_MENU);
        self.cx.hit(Ctl::PickCancel, cancel, IN_OPEN_MENU);
        done_x
    }

    fn draw_status_line(&mut self, p: &ColorPick, Place { x, y, .. }: Place, wi: Option<usize>, done_x: f32) {
        let b = self.cx.c.t.b;
        let fy = y + FOOTER_TOP_IN_THE_CARD;
        let (sx, room) = (x + 16.0, done_x - 12.0 - x - 16.0);
        if p.not_saved_because.is_some() {
            let th = self.cx.c.measuring().para(0.0, 0.0, room - 24.0, 16.0, &[(NOT_SAVED, F::SmallBold, b.tx)]);
            let top = fy + (32.0 - th) / 2.0;
            self.cx.icon(sx, top, 16.0, I_WARN, F::IconSmall, b.warn);
            self.cx.c.para(sx + 24.0, top, room - 24.0, 16.0, &[(NOT_SAVED, F::SmallBold, b.tx)]);
        } else if let Some(i) = wi
            && let Some((j, same)) = lowest_other_workspace_with_this_or_a_close_color(p.color, i, &b.ws, self.s.most())
        {
            let line = format!("Workspace {} {}", j + 1, if same { "uses this color too." } else { "has a very close color." });
            let th = self.cx.c.measuring().para(0.0, 0.0, room - 30.0, 16.0, &[(&line, F::Small, b.tx2)]);
            let top = fy + (32.0 - th) / 2.0;
            self.cx.c.fill_rr((sx, top, 22.0, 16.0), 3.0, op(b.ws[j]));
            if b.ws_edge > 0.0 {
                self.cx.c.stroke_rr((sx + 0.5, top + 0.5, 21.0, 15.0), 2.5, 1.0, op(mix(b.ws[j], 0, b.ws_edge)));
            }
            self.cx.c.text(sx + 4.0, top + 3.0, 13.0, &(j + 1).to_string(), F::TinyBold, b.on_ws[j]);
            self.cx.c.para(sx + 30.0, top, room - 30.0, 16.0, &[(&line, F::Small, b.tx2)]);
        }
    }

    fn hit_the_rest_of_the_card_last_so_every_part_wins_its_click(&mut self, Place { x, y, .. }: Place) {
        self.cx.hit(Ctl::PickCard, (x, y, PICK_W, PICK_H), IN_OPEN_MENU);
    }
}

struct WheelPx {
    side: i32,
    ring_outer: f32,
    ring_inner: f32,
    square_side: i32,
}

fn even_whole_px_so_the_center_is_a_pixel_corner(half_px: f32) -> i32 {
    2 * half_px.round() as i32
}

fn wheel_px(s: f32) -> WheelPx {
    WheelPx {
        side: even_whole_px_so_the_center_is_a_pixel_corner(BITMAP_HALF_DIP * s),
        ring_outer: (RING_OUTER_DIP * s).round(),
        ring_inner: (RING_INNER_DIP * s).round(),
        square_side: even_whole_px_so_the_center_is_a_pixel_corner(SQUARE_HALF_DIP * s),
    }
}

pub(super) fn wheel_at(at: Place, s: f32) -> ((f32, f32), Bx) {
    let WheelPx { side: n, square_side: side, .. } = wheel_px(s);
    let (ox, oy) = (((at.x + BITMAP_LEFT_IN_THE_CARD) * s).round(), ((at.y + BITMAP_TOP_IN_THE_CARD) * s).round());
    let (cx, cy) = ((ox + n as f32 / 2.0) / s, (oy + n as f32 / 2.0) / s);
    let half = side as f32 / 2.0 / s;
    ((cx, cy), (cx - half, cy - half, 2.0 * half, 2.0 * half))
}

fn premultiplied(c: u32, a: f32) -> u32 {
    let ch = |shift: u32| ((c >> shift & 0xFF) as f32 * a).round() as u32;
    ((a * 255.0).round() as u32) << 24 | ch(16) << 16 | ch(8) << 8 | ch(0)
}

fn toned_ring_picture(s: f32) -> ui::canvas::Picture {
    let WheelPx { side: n, ring_outer: ro, ring_inner: ri, .. } = wheel_px(s);
    let c = n as f32 / 2.0;
    let hues: Vec<u32> = (0..360).map(|h| ui::color::ring_color(h as f32)).collect();
    let mut px = vec![0u32; (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = dx.hypot(dy);
            let smoothed_edges = (ro - d + 0.5).min(d - ri + 0.5).clamp(0.0, 1.0);
            if smoothed_edges > 0.0 {
                let clockwise_from_the_top = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
                px[(y * n + x) as usize] = premultiplied(hues[clockwise_from_the_top.round() as usize % 360], smoothed_edges);
            }
        }
    }
    ui::canvas::Picture { w: n, h: n, px }
}

fn saturation_and_value_square_picture(s: f32, hue: f32) -> ui::canvas::Picture {
    let WheelPx { square_side: n, .. } = wheel_px(s);
    let (r, side) = (SQUARE_CORNER_DIP * s, n as f32);
    let mut px = vec![0u32; (n * n) as usize];
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (ox, oy) = ((r - fx).max(0.0).max(fx - (side - r)), (r - fy).max(0.0).max(fy - (side - r)));
            let smoothed_corners = (r - ox.hypot(oy) + 0.5).clamp(0.0, 1.0);
            if smoothed_corners > 0.0 {
                let (saturation_left_to_right, value_top_to_bottom) = (fx / side, 1.0 - fy / side);
                px[(y * n + x) as usize] = premultiplied(ui::color::rgb_of((hue, saturation_left_to_right, value_top_to_bottom)), smoothed_corners);
            }
        }
    }
    ui::canvas::Picture { w: n, h: n, px }
}

pub(super) fn part_at((dx, dy): (f32, f32), half: f32) -> Option<Part> {
    if dx.abs() <= half + SQUARE_HIT_SLACK && dy.abs() <= half + SQUARE_HIT_SLACK {
        Some(Part::Square)
    } else {
        (RING_INNER_DIP - RING_HIT_SLACK..=RING_HIT_REACH).contains(&dx.hypot(dy)).then_some(Part::Ring)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::settings_page) struct Place {
    pub(super) x: f32,
    pub(super) y: f32,
    keep_set: usize,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::settings_page) struct Room {
    window_h: f32,
    banners_h: f32,
    least_x: f32,
    most_x: f32,
    scroll: f32,
    max_scroll: f32,
}

#[derive(Clone, Debug)]
pub(in crate::settings_page) struct KeepSet {
    sits_by: Bx,
    in_view_and_uncovered: Vec<Bx>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Beside,
    Below,
    Above,
}

fn union(a: Bx, b: Bx) -> Bx {
    let (l, t) = (a.0.min(b.0), a.1.min(b.1));
    (l, t, (a.0 + a.2).max(b.0 + b.2) - l, (a.1 + a.3).max(b.1 + b.3) - t)
}

fn with_ring_and_hover_scrolled(r: Bx, d: f32) -> Bx {
    (r.0 - RING_AND_HOVER_OUTSET, r.1 - d - RING_AND_HOVER_OUTSET, r.2 + 2.0 * RING_AND_HOVER_OUTSET, r.3 + 2.0 * RING_AND_HOVER_OUTSET)
}

fn covers(r: Bx, (x, y): (f32, f32), (cw, ch): (f32, f32)) -> bool {
    r.0 < x + cw && x < r.0 + r.2 && r.1 < y + ch && y < r.1 + r.3
}

fn all_in_view_below_the_banners(room: &Room, keep: &[Bx]) -> bool {
    keep.iter().all(|r| r.1 >= room.banners_h + CARD_GAP - 0.5 && r.1 + r.3 <= room.window_h - CARD_GAP + 0.5)
}

#[allow(clippy::too_many_arguments)]
fn spot(room: &Room, set: &KeepSet, anchor: Bx, way: Way, over_the_banners: bool, d: f32, card: (f32, f32)) -> Option<(f32, f32)> {
    let (cw, ch) = card;
    let keep: Vec<Bx> = set.in_view_and_uncovered.iter().map(|r| with_ring_and_hover_scrolled(*r, d)).collect();
    if !all_in_view_below_the_banners(room, &keep) {
        return None;
    }
    let (a, g) = ((anchor.0, anchor.1 - d, anchor.2, anchor.3), (set.sits_by.0, set.sits_by.1 - d, set.sits_by.2, set.sits_by.3));
    let (top, bottom) = (if over_the_banners { CARD_GAP } else { room.banners_h + CARD_GAP }, room.window_h - CARD_GAP - ch);
    let centered = (a.0 + a.2 / 2.0 - cw / 2.0).min(room.most_x).max(room.least_x);
    let (x, ys) = match way {
        Way::Below => (centered, vec![g.1 + g.3 + CARD_GAP]),
        Way::Above => (centered, vec![g.1 - CARD_GAP - ch]),
        Way::Beside => {
            let x = if g.0 - CARD_GAP - cw >= room.least_x {
                g.0 - CARD_GAP - cw
            } else if g.0 + g.2 + CARD_GAP <= room.most_x {
                g.0 + g.2 + CARD_GAP
            } else {
                return None;
            };
            let level_with_the_click = a.1 + a.3 / 2.0 - ch / 2.0;
            let mut ys: Vec<f32> = std::iter::once(level_with_the_click).chain(keep.iter().flat_map(|r| [r.1 + RING_AND_HOVER_OUTSET - CARD_GAP - ch, r.1 + r.3 - RING_AND_HOVER_OUTSET + CARD_GAP])).map(|y| y.min(bottom).max(top)).collect();
            ys.sort_by(|m, n| (m - level_with_the_click).abs().total_cmp(&(n - level_with_the_click).abs()));
            (x, ys)
        }
    };
    ys.into_iter().find(|&y| y >= top - 0.5 && y <= bottom + 0.5 && !keep.iter().any(|r| covers(*r, (x, y), card))).map(|y| (x, y))
}

fn below_the_click_kept_in_the_window(room: &Room, keep_sets: &[KeepSet], anchor: Bx, card: (f32, f32)) -> (Place, f32) {
    let x = (anchor.0 + anchor.2 / 2.0 - card.0 / 2.0).min(room.most_x).max(room.least_x);
    let y = (anchor.1 + anchor.3 + CARD_GAP).min(room.window_h - CARD_GAP - card.1).max(CARD_GAP);
    (Place { x, y, keep_set: keep_sets.len().saturating_sub(1) }, 0.0)
}

pub(in crate::settings_page) fn place(room: &Room, keep_sets: &[KeepSet], anchor: Bx, beside_first: bool, card: (f32, f32), may_scroll: bool) -> (Place, f32) {
    let order = if beside_first { [Way::Beside, Way::Below, Way::Above] } else { [Way::Below, Way::Above, Way::Beside] };
    let reach = if may_scroll { room.scroll.max(room.max_scroll - room.scroll).ceil() as i32 } else { 0 };
    for (keep_set, set) in keep_sets.iter().enumerate() {
        for over_the_banners in [false, true] {
            for k in 0..=reach {
                for d in if k == 0 { vec![0.0] } else { vec![k as f32, -(k as f32)] } {
                    if room.scroll + d < -0.5 || room.scroll + d > room.max_scroll + 0.5 {
                        continue;
                    }
                    for way in order {
                        if let Some((x, y)) = spot(room, set, anchor, way, over_the_banners, d, card) {
                            return (Place { x, y, keep_set }, d);
                        }
                    }
                }
            }
        }
    }
    below_the_click_kept_in_the_window(room, keep_sets, anchor, card)
}

fn still_fits_at(room: &Room, keep_sets: &[KeepSet], at: Place, card: (f32, f32)) -> bool {
    let Some(set) = keep_sets.get(at.keep_set) else { return false };
    let keep: Vec<Bx> = set.in_view_and_uncovered.iter().map(|r| with_ring_and_hover_scrolled(*r, 0.0)).collect();
    all_in_view_below_the_banners(room, &keep)
        && at.y >= CARD_GAP - 0.5
        && at.y <= room.window_h - CARD_GAP - card.1 + 0.5
        && at.x >= room.least_x - 0.5
        && at.x <= room.most_x + 0.5
        && !keep.iter().any(|r| covers(*r, (at.x, at.y), card))
}

pub(in crate::settings_page) fn keep_sets_widest_first(anchor: &Anchor, g: &Geo) -> Option<(Bx, Vec<KeepSet>)> {
    let one = |b: Bx| KeepSet { sits_by: b, in_view_and_uncovered: vec![b] };
    match anchor {
        Anchor::Tile(dev, i) => {
            let tile = g.tiles.iter().find(|(d, j, _)| d == dev && j == i)?.2;
            let row = g.plugged_in_tile_rows.iter().find(|(d, _)| d == dev).map_or(tile, |r| r.1);
            let every_plugged_in_row = g.plugged_in_tile_rows.iter().map(|r| r.1).reduce(union).unwrap_or(row);
            Some((tile, vec![one(every_plugged_in_row), one(row), one(tile)]))
        }
        Anchor::Show(dev, i) => {
            let tile = g.overview_tiles.iter().find(|(d, j, _)| d == dev && j == i)?.2;
            let four = g.overview_screens.iter().find(|(d, _)| d == dev).map_or(tile, |r| r.1);
            Some((tile, vec![one(g.overview_picture.unwrap_or(four)), one(four), one(tile)]))
        }
        Anchor::Swatch(k) => {
            let sw = g.swatches.iter().find(|(x, _)| x == k)?.1;
            match g.colors_legend.filter(|_| *k == ACCENT) {
                Some(legend_naming_what_repaints) => Some((sw, vec![KeepSet { sits_by: sw, in_view_and_uncovered: vec![sw, legend_naming_what_repaints] }, one(sw)])),
                None => Some((sw, vec![one(sw)])),
            }
        }
    }
}

pub(in crate::settings_page) fn room_of(w: &Win) -> Room {
    let cw = (w.client_w - COLUMN_X - COLUMN_PAD_RIGHT).min(COLUMN_MAX_W);
    Room { window_h: w.client_h, banners_h: w.banners_h, least_x: COLUMN_X, most_x: COLUMN_X + cw - PICK_W, scroll: w.scroll, max_scroll: (w.column_h - (w.client_h - w.banners_h)).max(0.0) }
}

pub(in crate::settings_page) enum Fit {
    Kept,
    Placed,
    Gone,
}

pub(in crate::settings_page) fn pick_fit() -> Option<Fit> {
    let (fit, to) = set(|w| {
        if w.picker_scroll.is_some() {
            return None;
        }
        let p = w.pick.as_ref()?;
        let Some((anchor, keep_sets)) = keep_sets_widest_first(&p.anchor, &w.picker_anchors) else { return Some((Fit::Gone, None)) };
        let room = room_of(w);
        if p.placed.is_some_and(|at| still_fits_at(&room, &keep_sets, at, (PICK_W, PICK_H))) {
            return Some((Fit::Kept, None));
        }
        let (first_placing, beside) = (p.placed.is_none(), !matches!(p.anchor, Anchor::Swatch(_)));
        let (at, d) = place(&room, &keep_sets, anchor, beside, (PICK_W, PICK_H), first_placing);
        w.pick.as_mut()?.placed = Some(at);
        Some((Fit::Placed, (d != 0.0).then_some(w.scroll + d)))
    })
    .flatten()?;
    if let Some(to) = to {
        ease_to(to, true);
    }
    Some(fit)
}

#[cfg(test)]
mod tests;
