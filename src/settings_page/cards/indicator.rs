use super::*;

impl Ctx<'_, '_> {
    pub(super) fn indicator(&mut self, y: f32) -> f32 {
        let mut h = self.setting("indicator.enabled", y);
        self.sep(y + h);
        h += self.setting("indicator.style", y + h);
        h += self.preview_well_of_the_chosen_style(y + h);
        h += self.hold_then_fade_line(y + h);
        self.sep(y + h);
        h += self.setting("indicator.hold_ms", y + h);
        self.sep(y + h);
        h += self.setting("indicator.fade_ms", y + h);
        self.sep(y + h);
        h + self.setting("indicator.screen_name", y + h)
    }

    fn preview_well_of_the_chosen_style(&mut self, top: f32) -> f32 {
        let b = self.cx.c.t.b;
        let n = self.s.most();
        let here = self.w.pics.page_device.clone().unwrap_or_default();
        let a = self.active_on(&here);
        let named = self.w.pics.screens.len() > 1 && self.s.indicator_screen_name;
        let label = self.w.pics.view.names.iter().find(|(d, _)| *d == here).map(|(_, l)| l.clone());
        let card = crate::indicator::Card { names: self.names_here(&here), ..crate::indicator::Card::new(a, n, if named { label } else { None }) };
        let style = self.s.indicator_style;
        let (pw, ph) = crate::indicator::draw_preview(&self.cx.c.measuring(), 0.0, 0.0, style, &card);
        let (wx, ww) = (COLUMN_X + 16.0, self.column_w - 32.0);
        let stage = ph.max(76.0);
        let well_h = 16.0 + stage + 12.0 + 32.0 + 12.0;
        let wy = top + 4.0;
        self.cx.c.boxed((wx, wy, ww, well_h), 6.0, b.track, Some(b.line));
        crate::indicator::draw_preview(self.cx.c, wx + (ww - pw) / 2.0, wy + 16.0 + (stage - ph) / 2.0, style, &card);
        let on = self.s.indicator_enabled;
        let sw = self.cx.btn_w("Show", None);
        let py = wy + 16.0 + stage + 12.0;
        let line = match self.size_on(&here) {
            settings::SIZE_USUAL => format!("On this screen, which is on workspace {} of {n}.", a + 1),
            size => format!("On this screen, which is on workspace {} of {n}. Drawn here at its usual size, yours is {size} %.", a + 1),
        };
        let line = self.cx.c.fit(&line, F::Small, ww - 24.0 - sw - 12.0);
        self.cx.c.text(wx + 12.0, py, 32.0, &line, F::Small, b.tx2);
        self.cx.button(Ctl::Show, wx + ww - 12.0 - sw, py, "Show", None, !on, 1);
        4.0 + well_h + 14.0
    }

    fn size_on(&self, device: &str) -> u32 {
        let screen = self.w.pics.view.present.iter().find(|p| p.device.trim_start_matches(r"\\.\") == device);
        screen.map_or(self.s.indicator_pos, |p| self.s.indicator_pos_for(&p.id)).size
    }

    fn hold_then_fade_line(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let (hold, fade) = (self.s.hold_ms as f32, if self.s.fastest { 0.0 } else { self.s.fade_ms as f32 });
        let total = (hold + fade).max(1.0);
        let (x, w) = (COLUMN_X + 16.0, self.column_w - 32.0);
        let by = y + 2.0;
        self.cx.c.boxed((x, by, w, 8.0), 4.0, b.track, Some(b.line));
        let hw = w * hold / total;
        self.cx.c.fill_rr((x, by, hw, 8.0), 4.0, op(b.acc));
        if fade > 0.0 {
            if self.cx.c.t.hc {
                self.cx.c.stroke_rr((x + hw, by + 0.5, w - hw - 0.5, 7.0), 3.5, 1.0, op(b.acc));
            } else {
                self.cx.c.gradient(x + hw, by, w - hw, 8.0, b.acc, mix(b.card, b.acc, 0.15));
            }
        }
        let ly = by + 8.0 + 6.0;
        self.cx.c.text(x, ly, 16.0, "Shows", F::Small, b.tx2);
        let right = |c: &mut Self, runs: &[(&str, F, u32)]| {
            let rw: f32 = runs.iter().map(|(t, f, _)| c.cx.c.width(t, *f)).sum();
            c.cx.c.para(x + w - rw, ly, rw + 1.0, 16.0, runs);
        };
        if self.s.fastest {
            let ms = format!("{} ms", self.s.hold_ms);
            right(self, &[("gone at ", F::Small, b.tx2), (&ms, F::SmallBold, b.tx), (", no fade", F::Small, b.tx2)]);
        } else {
            let (from, gone) = (format!("{} ms", self.s.hold_ms), format!("{} ms", self.s.hold_ms + self.s.fade_ms));
            let fw = self.cx.c.width("fades from ", F::Small) + self.cx.c.width(&from, F::SmallBold);
            let fx = (x + hw - fw / 2.0).clamp(x + 60.0, x + w - fw - 120.0);
            self.cx.c.para(fx, ly, fw + 1.0, 16.0, &[("fades from ", F::Small, b.tx2), (&from, F::SmallBold, b.tx)]);
            right(self, &[("gone at ", F::Small, b.tx2), (&gone, F::SmallBold, b.tx)]);
        }
        2.0 + 8.0 + 6.0 + 16.0 + 14.0
    }
}

pub(in crate::settings_page) fn show_the_real_indicator_here() {
    let Some(h) = hwnd() else { return };
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    crate::ws::switch::show_indicator(unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) });
}
