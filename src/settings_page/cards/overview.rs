use super::*;
use crate::settings_page::rows::word;

const SCREENS_DRAWN: usize = 2;
const WORKSPACES_DRAWN: usize = 4;

impl Ctx<'_, '_> {
    pub(super) fn overview_art(&mut self, y: f32) -> f32 {
        let t = self.cx.c.t;
        let b = t.b;
        let (tw, th, gap) = (80.0, 46.0, 10.0);
        let screens: Vec<crate::ws::views::ScreenInfo> = self.w.pics.screens.iter().take(SCREENS_DRAWN).cloned().collect();
        let rows = screens.len().max(1);
        let (w2, h2) = (4.0 * (tw + gap) + 30.0, rows as f32 * (th + 22.0) + 14.0 - if rows == 1 { 0.0 } else { 2.0 });
        let x0 = COLUMN_X + (self.column_w - w2) / 2.0;
        let y0 = y + 14.0;
        self.cx.c.fill_rr((x0, y0, w2, h2), 6.0, op(b.bezel));
        let labels = word(settings::LABELS, self.s.overview_labels);
        let white = ui::LIGHT.b.card;
        let (chip, chip_fg) = (ui::DARK.b.bg, ui::DARK.b.tx);
        let sample_titles = ["Mail", "Code", "Notes"];
        self.out.picker_anchors.overview_picture = Some((x0, y0, w2, h2));
        for (r, sc) in screens.iter().enumerate() {
            let ry = y0 + 8.0 + r as f32 * (th + 22.0);
            let name = self.name_of(sc);
            let own = self.w.pics.view.present.iter().find(|p| p.device == sc.device).map_or(self.s.shared_count, |p| self.s.count_for(&p.id));
            self.cx.c.text(x0 + 16.0, ry, 14.0, &name, F::Small, if t.hc { b.card } else { white });
            let a = self.active_on(&sc.device);
            self.out.picker_anchors.overview_screens.push((sc.device.clone(), (x0 + 16.0, ry + 16.0, 4.0 * tw + 3.0 * gap, th)));
            for i in 0..WORKSPACES_DRAWN {
                let (x, yy) = (x0 + 16.0 + i as f32 * (tw + gap), ry + 16.0);
                if i >= own {
                    self.draw_empty_slot_as_for_a_screen_not_plugged_in((x, yy, tw, th), white);
                    continue;
                }
                let ctl = Ctl::ShowTile(r, i);
                self.cx.hit(ctl, (x, yy, tw, th), IN_COLUMN);
                self.out.picker_anchors.overview_tiles.push((sc.device.clone(), i, (x, yy, tw, th)));
                let fill = if t.hc { if i == a { b.hi } else { b.card } } else { b.ws[i] };
                self.cx.c.fill_rr((x, yy, tw, th), 4.0, op(fill));
                if i == a {
                    self.cx.c.stroke_rr((x, yy, tw, th), 4.0, 2.0, op(if t.hc { b.card } else { white }));
                }
                let k = self.w.pics.view.windows.iter().filter(|(d, ws, _)| *d == sc.device && *ws == i).count().min(3);
                for (j, sample) in sample_titles.iter().enumerate().take(k) {
                    let (wx, wy) = (x + 6.0 + j as f32 * 20.0, yy + 6.0 + j as f32 * 4.0);
                    self.cx.c.fill_rr((wx, wy, 34.0, 22.0), 2.0, ui::color::alpha(if t.hc { b.tx } else { white }, if t.hc { 1.0 } else { 0.92 }));
                    let show = labels == "always" || (labels == "hover" && r == 0 && i == a && j + 1 == k);
                    if show {
                        self.cx.c.fill_rr((wx - 4.0, wy + 23.0, 42.0, 16.0), 3.0, op(chip));
                        let sw = self.cx.c.width(sample, F::Small);
                        self.cx.c.text(wx + 17.0 - sw / 2.0, wy + 23.0, 16.0, sample, F::Small, chip_fg);
                    }
                }
                if self.cx.hovered(ctl) && self.clicks_open_the_color_picker() && i != a {
                    self.cx.cue((x, yy, tw, th), 0x14141A);
                }
            }
        }
        14.0 + h2 + 6.0
    }

    fn draw_empty_slot_as_for_a_screen_not_plugged_in(&mut self, (x, yy, tw, th): Bx, white: u32) {
        let t = self.cx.c.t;
        let b = t.b;
        if t.hc {
            self.cx.c.boxed((x, yy, tw, th), 4.0, b.bezel, Some(b.card));
        } else {
            self.cx.c.fill_rr((x, yy, tw, th), 4.0, ui::color::alpha(white, 0.06));
            self.cx.c.stroke_rr((x + 0.5, yy + 0.5, tw - 1.0, th - 1.0), 3.5, 1.0, ui::color::alpha(white, 0.22));
        }
    }
}

#[cfg(test)]
mod tests;
