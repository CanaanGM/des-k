use super::*;
use crate::indicator::Card;
use crate::settings_page::choosers::{ScreenChoice, after_a_screen_table_changed, place_screen_choices};
use crate::settings_page::rows::stepped;
use super::colors::path_of;
use super::indicator::show_the_real_indicator_here;

pub(in crate::settings_page) mod screen_picture;

use screen_picture::ScreenPicture;

pub(crate) const SPOT: &str = "indicator.spot";

pub(crate) const GAP: &str = "indicator.gap";
pub(crate) const ACROSS: &str = "indicator.x";
pub(crate) const DOWN: &str = "indicator.y";
pub(crate) const SIZE: &str = "indicator.size";
pub(in crate::settings_page) const SPOTS_OR_CUSTOM_PAGE_ONLY: &str = "indicator.mode";
const PICTURE_MOST: (f32, f32) = (352.0, 300.0);
const BEZEL: f32 = 4.0;
const GRIP: f32 = 8.0;
const GRIP_HELD: f32 = 11.0;
const GRIP_OUT: f32 = 3.0;
const GRIP_TAKES_A_PRESS: f32 = 20.0;
const SPOT_NAMES: [&str; 10] = ["Top left", "Top", "Top right", "Left", "Center", "Right", "Bottom left", "Bottom", "Bottom right", "Custom"];

pub(in crate::settings_page) fn is_place(key: &str) -> bool {
    matches!(key, SPOT | GAP | ACROSS | DOWN | SIZE | SPOTS_OR_CUSTOM_PAGE_ONLY)
}

fn spot_index(spot: settings::Spot) -> usize {
    settings::SPOTS.iter().position(|(_, s)| *s == spot).unwrap_or(4)
}

fn key_in_its_table(key: &str) -> &str {
    key.rsplit('.').next().unwrap_or(key)
}

fn number_of(p: settings::Pos, key: &str) -> f64 {
    match key_in_its_table(key) {
        "spot" => spot_index(p.spot) as f64,
        "gap" => p.gap as f64,
        "x" => p.x,
        "size" => p.size as f64,
        _ => p.y,
    }
}

fn own_number_of(o: &settings::PosOverride, key: &str) -> Option<f64> {
    match key_in_its_table(key) {
        "spot" => o.spot.map(|s| spot_index(s) as f64),
        "gap" => o.gap.map(f64::from),
        "x" => o.x,
        "size" => o.size.map(f64::from),
        _ => o.y,
    }
}

fn place_value(key: &str, v: f64) -> toml_edit::Value {
    match key_in_its_table(key) {
        "spot" => settings::SPOTS[v as usize].0.into(),
        _ if v.fract() == 0.0 => (v as i64).into(),
        _ => v.into(),
    }
}

fn place_in_use(s: &Settings, screen: Option<&str>) -> settings::Pos {
    let d = s.indicator_pos;
    screen.and_then(|id| s.indicator_screens.get(id)).map_or(d, |o| o.over(d))
}

pub(crate) fn place_edit(s: &Settings, screen: Option<&str>, key: &str, v: f64) -> Option<Edit> {
    if number_of(place_in_use(s, screen), key) == v && screen.is_none_or(|id| s.indicator_screens.get(id).is_none_or(|o| own_number_of(o, key).is_some())) {
        return None;
    }
    let Some(id) = screen else { return Some(Edit::At(path_of(key), place_value(key, v))) };
    let path = vec!["indicator".to_string(), "screens".into(), id.to_string(), key_in_its_table(key).to_string()];
    let all = number_of(s.indicator_pos, key);
    let o = s.indicator_screens.get(id);
    let own = o.and_then(|o| own_number_of(o, key));
    let own_keys = o.map_or(0, |o| [o.spot.is_some(), o.gap.is_some(), o.x.is_some(), o.y.is_some(), o.size.is_some()].iter().filter(|b| **b).count());
    let follows_all_screens_already = own.is_none();
    let its_last_key_already_holds_v = own == Some(v);
    match () {
        _ if v != all => Some(Edit::At(path, place_value(key, v))),
        _ if follows_all_screens_already => None,
        _ if own_keys > 1 => Some(Edit::Remove(path)),
        _ if its_last_key_already_holds_v => None,
        _ => Some(Edit::At(path, place_value(key, v))),
    }
}

impl Ctx<'_, '_> {
    pub(super) fn where_it_shows(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let (choices, i) = place_screen_choices(self.w, self.s);
        let ch = choices[i].clone();
        self.header(y, "Where it shows", None, "");
        let (lead, who) = match &ch.id {
            None => ("For ", "all screens".to_string()),
            Some(_) => ("For ", ch.name.clone()),
        };
        let rw = self.cx.c.width(lead, F::Small) + self.cx.c.width(&who, F::SmallBold);
        self.cx.c.para(COLUMN_X + self.column_w - 16.0 - rw, y + 11.0, rw + 1.0, 16.0, &[(lead, F::Small, b.tx2), (&who, F::SmallBold, b.tx)]);
        let mut h = 38.0;
        if choices.len() > 2 {
            h += self.chooser_row(y + h, &choices, i);
            self.sep(y + h);
        }
        let id = ch.id.as_deref();
        h += self.place_row(y + h, &ch);
        self.sep(y + h);
        h += self.place_stepper_row(SIZE, y + h, &ch);
        self.sep(y + h);
        h += self.place_stepper_row(GAP, y + h, &ch);
        if place_in_use(self.s, id).spot == settings::Spot::Custom {
            for key in [ACROSS, DOWN] {
                self.sep(y + h);
                h += self.place_stepper_row(key, y + h, &ch);
            }
        }
        h
    }

    fn place_in_words(key: &str, v: f64) -> String {
        match key_in_its_table(key) {
            "spot" => SPOT_NAMES.get(v as usize).copied().unwrap_or("Center").to_string(),
            "gap" => format!("{} px", v.round()),
            _ => format!("{} %", v.round()),
        }
    }

    fn problem_key_of_place(key: &str, id: Option<&str>) -> String {
        id.map_or(key.to_string(), |id| format!("indicator.screens.\"{id}\".{}", key_in_its_table(key)))
    }

    fn place_caption_end(&self, key: &'static str, ch: &ScreenChoice) -> Vec<P> {
        let bad = settings::store::problems().iter().any(|p| p.key == Self::problem_key_of_place(key, ch.id.as_deref()));
        match &ch.id {
            None => {
                let (v, d) = (number_of(self.s.indicator_pos, key), number_of(DEFAULTS.indicator_pos, key));
                if v == d && !bad {
                    return vec![];
                }
                vec![t(format!(" Default: {}.", Self::place_in_words(key, d))), P::Link(" Reset".into(), Ctl::Reset(key))]
            }
            Some(id) => {
                let own = self.s.indicator_screens.get(id).and_then(|o| own_number_of(o, key));
                if own.is_none() && !bad {
                    return vec![t(" From All screens.")];
                }
                vec![t(format!(" All screens: {}.", Self::place_in_words(key, number_of(self.s.indicator_pos, key)))), P::Link(" Reset".into(), Ctl::Reset(key))]
            }
        }
    }

    fn place_problem_note(&self, key: &str, ch: &ScreenChoice) -> Option<NoteSpec> {
        let problems = settings::store::problems();
        let p = problems.iter().find(|p| p.key == Self::problem_key_of_place(key, ch.id.as_deref()))?;
        let (title, fix) = match &ch.id {
            None => {
                let d = Self::place_in_words(key, number_of(DEFAULTS.indicator_pos, key));
                (format!("des-k can't use this value, so it uses {d}"), format!(" Change it here, or Reset puts {d} back in the file."))
            }
            Some(_) => (format!("des-k can't use this value, so {} uses All screens' {}", ch.name, Self::place_in_words(key, number_of(self.s.indicator_pos, key))), " Change it here, or Reset removes the line.".into()),
        };
        Some(NoteSpec { tone: Tone::Warn, icon: I_WARN, title, lines: vec![P::Mono(p.message.clone()), t(fix)], buttons: vec![], group: IN_COLUMN })
    }

    fn place_as_dragged(&self, id: Option<&str>) -> settings::Pos {
        let mut pos = place_in_use(self.s, id);
        if let (Some((x, y)), settings::Spot::Custom) = (self.w.custom_drag_percent, pos.spot) {
            (pos.x, pos.y) = (x, y);
        }
        if let Some(drag) = &self.w.corner_drag {
            pos.size = drag.size;
        }
        pos
    }

    fn place_row(&mut self, y: f32, ch: &ScreenChoice) -> f32 {
        let b = self.cx.c.t.b;
        let id = ch.id.as_deref();
        let na = !self.s.indicator_enabled;
        let pos = self.place_as_dragged(id);
        let custom = pos.spot == settings::Spot::Custom;
        let mut cap = vec![t(match pos.spot {
            settings::Spot::Custom => format!("Its center {} % across and {} % down. Click or drag on the screen to move it; Spots goes to the nearest spot.", pos.x.round(), pos.y.round()),
            settings::Spot::Center => "Center. Click a spot on the screen.".to_string(),
            s => format!("{}, {} px from the edges. Click a spot on the screen.", SPOT_NAMES[spot_index(s)], pos.gap),
        })];
        if !na && !self.cx.read_only {
            cap.push(t(" Drag the small square at the card's corner to resize it."));
        }
        if custom && self.custom_card_moved_inward(ch, pos) {
            cap.push(t(" des-k keeps the card inside the screen, so it sits a little further in."));
        }
        cap.extend(self.place_caption_end(SPOT, ch));
        let note = self.place_problem_note(SPOT, ch);
        let words = ["Spots", "Custom"];
        let size = (self.cx.seg_w(&words), 28.0);
        let rh = self.measured(|c| c.row(y, "Place", &cap, size, |_, _, _| {}, note.as_ref()));
        let (full, work, scale, label) = self.shape_and_label(ch);
        let (full_w, full_h) = ((full.right - full.left).max(1) as f32, (full.bottom - full.top).max(1) as f32);
        let dip_per_px = ((PICTURE_MOST.0 - 2.0 * BEZEL) / full_w).min((PICTURE_MOST.1 - 2.0 * BEZEL) / full_h);
        let (pw, ph) = (full_w * dip_per_px + 2.0 * BEZEL, full_h * dip_per_px + 2.0 * BEZEL);
        let (wx, ww) = (COLUMN_X + 16.0, self.column_w - 32.0);
        let wy = y + rh;
        let well_h = 16.0 + ph + 12.0 + 32.0 + 12.0;
        self.cx.c.boxed((wx, wy, ww, well_h), 6.0, b.track, Some(b.line));
        let card = self.sample_card(ch);
        let at = (wx + (ww - pw) / 2.0, wy + 16.0, pw, ph);
        let work_area_at = (at.0 + BEZEL + (work.left - full.left) as f32 * dip_per_px, at.1 + BEZEL + (work.top - full.top) as f32 * dip_per_px);
        let picture = ScreenPicture { work_area_at, dip_per_px, work, screen_scale: scale, usual_dip: self.usual_dip(&card), pos };
        self.place_picture(at, &picture, &card, na);
        self.out.screen_picture = Some(picture);
        let help = format!("{} {}", SPOT_NAMES[spot_index(pos.spot)], "Left and Right move it.");
        self.cx.say(Ctl::Picture, UIA_SpinnerControlTypeId, "Place", &help, na || self.cx.read_only, (None, Some(SPOT_NAMES[spot_index(pos.spot)].into())));
        self.cx.say(Ctl::Pick(SPOTS_OR_CUSTOM_PAGE_ONLY), UIA_ComboBoxControlTypeId, "Spots or Custom", "", na || self.cx.read_only, (None, Some(words[custom as usize].into())));
        self.row(y, "Place", &cap, size, |c, x, y| c.cx.seg(x, y, &words, Some(custom as usize), na, |i| Ctl::Choice(SPOTS_OR_CUSTOM_PAGE_ONLY, i), Ctl::Pick(SPOTS_OR_CUSTOM_PAGE_ONLY), None), note.as_ref());
        let by = wy + 16.0 + ph + 12.0;
        let sw = self.cx.btn_w("Show it there", None);
        let label = if self.w.corner_drag.is_some() { format!("Size {} %", pos.size) } else { label };
        let line = self.cx.c.fit(&label, F::Small, ww - 24.0 - sw - 12.0);
        self.cx.c.text(wx + 12.0, by, 32.0, &line, F::Small, b.tx2);
        let off = na || (ch.id.is_some() && ch.place_in_present.is_none());
        self.cx.button(Ctl::ShowThere, wx + ww - 12.0 - sw, by, "Show it there", None, off, 1);
        rh + well_h + 16.0
    }

    fn shape_and_label(&self, ch: &ScreenChoice) -> (RECT, RECT, f32, String) {
        let full = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let sixteen_by_nine_taskbar_at_bottom = (full, RECT { bottom: 1032, ..full }, 1.0);
        let present = ch.place_in_present.and_then(|i| self.w.pics.view.present.get(i));
        let (full, work, scale) = present.map_or(sixteen_by_nine_taskbar_at_bottom, |p| {
            let sc = self.w.pics.screens.iter().find(|s| s.device == p.device).map_or(1.0, |s| s.scale as f32 / 100.0);
            (p.full, p.work, sc)
        });
        let label = match (&ch.id, present) {
            (None, _) => "Any screen: des-k fits the place to each one. Show it there uses the screen this window is on.".to_string(),
            (Some(_), Some(p)) => format!("{} · {} × {} · {}%", ch.name, p.full.right - p.full.left, p.full.bottom - p.full.top, (scale * 100.0).round()),
            (Some(_), None) if ch.side == "Unknown screen" => format!("{} · des-k hasn't seen this screen", ch.name),
            (Some(_), None) => format!("{} · not plugged in", ch.name),
        };
        (full, work, scale, label)
    }

    fn sample_card(&self, ch: &ScreenChoice) -> Card {
        let here = self.w.pics.page_device.clone().unwrap_or_default();
        let named = self.w.pics.screens.len() > 1 && self.s.indicator_screen_name;
        let (count, name) = match &ch.id {
            Some(id) => (self.s.count_for(id), Some(ch.name.clone())),
            None => (self.s.most(), self.w.pics.view.names.iter().find(|(d, _)| *d == here).map(|(_, l)| l.clone())),
        };
        Card::new(self.active_on(&here).min(count.saturating_sub(1)), count, name.filter(|_| named))
    }

    fn usual_dip(&self, card: &Card) -> (f32, f32) {
        crate::indicator::draw_preview(&self.cx.c.measuring(), 0.0, 0.0, self.s.indicator_style, card)
    }

    fn custom_card_moved_inward(&self, ch: &ScreenChoice, pos: settings::Pos) -> bool {
        let view = &self.w.pics.view;
        let p = match &ch.id {
            Some(_) => ch.place_in_present.and_then(|i| view.present.get(i)),
            None => self.w.pics.page_device.as_ref().and_then(|d| view.present.iter().find(|p| p.device.trim_start_matches(r"\\.\") == d.as_str())),
        };
        let Some(p) = p else { return false };
        let scale = self.w.pics.screens.iter().find(|s| s.device == p.device).map_or(1.0, |s| s.scale as f32 / 100.0);
        let usual_dip = self.usual_dip(&self.sample_card(ch));
        let (w, h) = crate::indicator::size::px(usual_dip, crate::indicator::size::scale_at_size(scale, pos.size, usual_dip, p.work));
        let (x, y) = crate::indicator::place(p.work, w, h, pos, scale);
        let r = p.work;
        let unclamped_x = r.left as f64 + pos.x / 100.0 * (r.right - r.left) as f64;
        let unclamped_y = r.top as f64 + pos.y / 100.0 * (r.bottom - r.top) as f64;
        ((x + w / 2) as f64 - unclamped_x).abs() > 1.5 || ((y + h / 2) as f64 - unclamped_y).abs() > 1.5
    }

    fn place_picture(&mut self, (x, y, pw, ph): Bx, picture: &ScreenPicture, card: &Card, na: bool) {
        let pos = picture.pos;
        let b = self.cx.c.t.b;
        let hc = self.cx.c.t.hc;
        self.cx.c.fill_rr((x, y, pw, ph), 6.0, op(b.bezel));
        let (sx, sy, sw, sh) = (x + BEZEL, y + BEZEL, pw - 2.0 * BEZEL, ph - 2.0 * BEZEL);
        let screen = if hc { b.card } else { mix(b.card, b.tx, 0.12) };
        self.cx.c.fill_rr((sx, sy, sw, sh), 2.0, op(screen));
        let (wl, wt, work_w, work_h) = picture.work_box();
        let (wr, wb) = (wl + work_w, wt + work_h);
        let bar = if hc { b.tx } else { mix(b.card, b.tx, 0.40) };
        for r in [(sx, sy, sw, wt - sy), (sx, wb, sw, sy + sh - wb), (sx, sy, wl - sx, sh), (wr, sy, sx + sw - wr, sh)] {
            if r.2 > 0.5 && r.3 > 0.5 {
                self.cx.c.fill_rr(r, 0.0, op(bar));
            }
        }
        let chosen = spot_index(pos.spot);
        let custom = chosen == 9;
        let card_at = picture.card_at(pos);
        let grip = !na && !self.cx.read_only;
        if grip {
            self.cx.hit(Ctl::Corner, picture.grip_box(GRIP_TAKES_A_PRESS, GRIP_OUT), IN_COLUMN);
        }
        if custom {
            let (mx, my) = (card_at.0 + card_at.2 / 2.0, card_at.1 + card_at.3 / 2.0);
            let line = op(if na { b.tx3 } else { b.tx2 });
            self.cx.c.dash_line((mx, wt), (mx, wb), 1.0, line);
            self.cx.c.dash_line((wl, my), (wr, my), 1.0, line);
            self.cx.c.text(mx + 4.0, wt + 1.0, 16.0, &format!("{} %", pos.x.round()), F::Small, b.tx);
            self.cx.c.text(wl + 4.0, my - 17.0, 16.0, &format!("{} %", pos.y.round()), F::Small, b.tx);
            self.cx.hit(Ctl::Picture, (wl, wt, wr - wl, wb - wt), IN_COLUMN);
        } else {
            for s in 0..9 {
                if s != chosen {
                    let never_over_each_other = pos.size.min(settings::SIZE_USUAL);
                    let there = picture.card_at(settings::Pos { spot: settings::SPOTS[s].1, size: never_over_each_other, ..pos });
                    self.cx.c.stroke_dash(there, 2.0, 1.0, op(if na { b.tx3 } else { b.tx2 }), DashStyleDash);
                }
                let (tw, th) = ((wr - wl) / 3.0, (wb - wt) / 3.0);
                self.cx.hit(Ctl::Spot(s), (wl + (s % 3) as f32 * tw, wt + (s / 3) as f32 * th, tw, th), IN_COLUMN);
            }
        }
        self.tiny_indicator(card_at, picture.picture_dip_per_indicator_dip(pos), card, na);
        self.cx.ring(card_at, 3.0, Ctl::Picture);
        if grip {
            let held = self.w.corner_drag.is_some() || self.cx.hovered(Ctl::Corner);
            let ink = if hc { b.tx } else { b.acc };
            self.cx.c.boxed(picture.grip_box(if held { GRIP_HELD } else { GRIP }, GRIP_OUT), 2.0, ink, Some(b.card));
        }
    }

    fn tiny_indicator(&mut self, (x, y, w, h): Bx, k: f32, card: &Card, na: bool) {
        let b = self.cx.c.t.b;
        let hc = self.cx.c.t.hc;
        let (lit, off) = if na || hc { (b.tx3, b.tx3) } else { (b.ws[card.active % 9], b.bar_unlit) };
        let dots = self.s.indicator_style == settings::Style::Dots;
        self.cx.c.boxed((x, y, w, h), if dots { h / 2.0 } else { 8.0 * k }, b.card, Some(if hc { b.tx } else { b.line }));
        let name_w = card.screen.as_deref().map(|name| self.cx.c.width(name, F::Bold));
        let (mut mark_x, mark_y, current_w, other_w, between) = match (dots, name_w) {
            (true, _) => (16.0, 16.0, 24.0, 8.0, 8.0),
            (false, Some(_)) => (82.0, 53.0, 28.0, 14.0, 6.0),
            (false, None) => (82.0, 38.0, 28.0, 14.0, 6.0),
        };
        let shape = |left: f32, middle: f32, width: f32, height: f32, color: u32| {
            let (width, height) = ((width * k).min(w - left * k), (height * k).max(1.0));
            if width > 0.0 {
                self.cx.c.fill_rr((x + left * k, y + middle * k - height / 2.0, width, height), (height / 2.0).min(4.0 * k), op(color));
            }
        };
        if !dots {
            shape(8.0, 38.0, 60.0, 60.0, lit);
            if let Some(name_w) = name_w {
                shape(82.0, 27.0, name_w, 8.0, off);
            }
        }
        for i in 0..card.count {
            let (mark_w, color) = if i == card.active { (current_w, lit) } else { (other_w, off) };
            shape(mark_x, mark_y, mark_w, if dots || i == card.active { 8.0 } else { 4.0 }, color);
            mark_x += mark_w + between;
        }
    }

    fn place_stepper_row(&mut self, key: &'static str, y: f32, ch: &ScreenChoice) -> f32 {
        let pos = self.place_as_dragged(ch.id.as_deref());
        let (title, base, lo, hi, unit) = match key {
            SIZE => ("Size", "How big it is, in percent of its usual size. 50 to 300 %.", settings::SIZE_LEAST as i64, settings::SIZE_MOST as i64, "%"),
            GAP => ("Distance from the edges", "From the screen's edges, above the taskbar, at 100% scale; des-k scales it with each screen. 0 to 400 px.", 0, 400, "px"),
            ACROSS => ("Across", "Where the card's center sits, from the left edge. 0 to 100 %.", 0, 100, "%"),
            _ => ("Down", "Where the card's center sits, from the top edge. 0 to 100 %.", 0, 100, "%"),
        };
        let v = number_of(pos, key).round() as i64;
        let mut cap = vec![t(base)];
        let idle = key == GAP && matches!(pos.spot, settings::Spot::Center | settings::Spot::Custom);
        if idle {
            let why = if pos.spot == settings::Spot::Center { "Center sits in the middle" } else { "Custom places it by percent" };
            cap.push(P::Why(format!(" Not in use: {why}.")));
        }
        cap.extend(self.place_caption_end(key, ch));
        let note = self.place_problem_note(key, ch);
        let na = !self.s.indicator_enabled || idle;
        let text = format!("{v} {unit}");
        let size = (self.cx.stepper_w(&text), 32.0);
        self.cx.say(Ctl::Stepper(key), UIA_SpinnerControlTypeId, title, base, self.cx.read_only || na, (None, Some(text)));
        self.row(y, title, &cap, size, |c, x, y| c.cx.stepper(Ctl::steps(key), x, y, step_words(v, unit), (v > lo, v < hi), na, false, None), note.as_ref())
    }
}

fn chosen_place_screen_or_none_for_all() -> Option<String> {
    get(|w| {
        let (list, i) = place_screen_choices(w, &settings::get());
        list[i].id.clone()
    })
    .flatten()
}

pub(in crate::settings_page) fn set_place(key: &'static str, v: f64) {
    let s = settings::get();
    if !s.indicator_enabled {
        return;
    }
    if let Some(e) = place_edit(&s, chosen_place_screen_or_none_for_all().as_deref(), key, v) {
        commit(e, "Where it shows");
    }
}

pub(in crate::settings_page) fn step_place(key: &'static str, up: bool) {
    let s = settings::get();
    let pos = place_in_use(&s, chosen_place_screen_or_none_for_all().as_deref());
    if key == GAP && matches!(pos.spot, settings::Spot::Center | settings::Spot::Custom) {
        return;
    }
    let (lo, hi, by) = match key {
        GAP => (0, 400, 4),
        SIZE => (settings::SIZE_LEAST as i64, settings::SIZE_MOST as i64, 5),
        _ => (0, 100, 1),
    };
    let v = number_of(pos, key);
    let n = if v.fract() != 0.0 { if up { v.ceil() } else { v.floor() } } else { stepped(v as i64, lo, hi, by, up) as f64 };
    if n != v {
        set_place(key, n);
    }
}

fn nearest_spot(x: f64, y: f64) -> usize {
    let third = |v: f64| if v < 100.0 / 3.0 { 0 } else if v < 200.0 / 3.0 { 1 } else { 2 };
    third(y) * 3 + third(x)
}

pub(in crate::settings_page) fn set_spots_or_custom(custom: bool) {
    let pos = place_in_use(&settings::get(), chosen_place_screen_or_none_for_all().as_deref());
    if custom != (pos.spot == settings::Spot::Custom) {
        set_place(SPOT, if custom { 9.0 } else { nearest_spot(pos.x, pos.y) as f64 });
    }
}

pub(in crate::settings_page) fn walk_picture(right: bool) {
    let pos = place_in_use(&settings::get(), chosen_place_screen_or_none_for_all().as_deref());
    if pos.spot == settings::Spot::Custom {
        let n = if right { (pos.x.floor() + 1.0).min(100.0) } else { (pos.x.ceil() - 1.0).max(0.0) };
        set_place(ACROSS, n);
    } else {
        let i = spot_index(pos.spot);
        let n = if right { (i + 1).min(8) } else { i.saturating_sub(1) };
        if n != i {
            set_place(SPOT, n as f64);
        }
    }
}

pub(in crate::settings_page) fn reset_place(key: &'static str) {
    match chosen_place_screen_or_none_for_all() {
        None => commit(Edit::At(path_of(key), place_value(key, number_of(DEFAULTS.indicator_pos, key))), "Where it shows"),
        Some(id) => {
            commit(Edit::Remove(vec!["indicator".into(), "screens".into(), id, key_in_its_table(key).into()]), "Where it shows");
            after_a_screen_table_changed(false);
        }
    }
}

pub(in crate::settings_page) fn same_as_all() {
    let Some(id) = chosen_place_screen_or_none_for_all() else { return };
    commit(Edit::Remove(vec!["indicator".into(), "screens".into(), id]), "Where it shows");
    after_a_screen_table_changed(true);
}

pub(in crate::settings_page) fn show_there() {
    let s = settings::get();
    if !s.indicator_enabled {
        return;
    }
    let target = get(|w| {
        let (list, i) = place_screen_choices(w, &s);
        match (&list[i].id, list[i].place_in_present) {
            (None, _) => Some(None),
            (Some(_), Some(p)) => w.pics.view.present.get(p).map(|p| Some(p.full)),
            _ => None,
        }
    })
    .flatten();
    match target {
        Some(None) => show_the_real_indicator_here(),
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        Some(Some(full)) => crate::ws::switch::show_indicator(unsafe { MonitorFromRect(&full, MONITOR_DEFAULTTONEAREST) }),
        None => {}
    }
}

pub(in crate::settings_page) fn whole_percent_of_work_area(at: Bx, (x, y): (f32, f32)) -> (f64, f64) {
    let p = |v: f32, o: f32, len: f32| (((v - o) / len.max(1.0)) as f64 * 100.0).round().clamp(0.0, 100.0);
    (p(x, at.0, at.2), p(y, at.1, at.3))
}

#[cfg(test)]
mod tests;
