use super::*;
use crate::settings_page::rows::{SECTIONS, Section, section_of_problem_key};

impl Ctx<'_, '_> {
    pub(in crate::settings_page) fn side(&mut self) {
        self.draw_sections_with_their_problem_counts();
        self.draw_welcome_whats_new_and_the_file_at_the_foot();
    }

    fn draw_sections_with_their_problem_counts(&mut self) {
        let t = self.cx.c.t;
        let b = t.b;
        let problems = settings::store::problems();
        let count = |sec: Option<Section>| problems.iter().filter(|p| section_of_problem_key(&p.key) == sec).count();
        let mut items: Vec<(Option<Section>, &str, &str)> = vec![];
        if count(None) > 0 {
            items.push((None, "Notes", I_NOTES));
        }
        items.extend(SECTIONS.iter().map(|s| (Some(*s), s.name(), s.icon())));
        let current = self.section_in_view();
        let mut y = 8.0;
        for (sec, name, icon) in items {
            let ctl = Ctl::Side(sec);
            let bx = (12.0, y, SIDE_LIST_W - 24.0, 36.0);
            let here = current == Some(sec);
            let (ink, ic) = if here && t.hc { (b.on_acc, b.on_acc) } else if here { (b.tx, b.acc) } else { (b.tx, b.tx2) };
            if here {
                self.cx.c.fill_rr(bx, 6.0, op(if t.hc { b.hi } else { mix(b.bg, b.acc, 0.10) }));
                self.cx.c.fill_rr((12.0, y + 10.0, 3.0, 16.0), 1.5, op(if t.hc { b.on_acc } else { b.acc }));
            } else if self.cx.hovered(ctl) {
                self.cx.c.fill_rr(bx, 6.0, op(mix(b.bg, b.tx, 0.05)));
            }
            self.cx.icon(24.0, y, 36.0, icon, F::Icon, ic);
            self.cx.c.text(52.0, y, 36.0, name, if here { F::Bold } else { F::Body }, ink);
            let n = count(sec);
            if n > 0 {
                let label = n.to_string();
                let cw = (self.cx.c.width(&label, F::SmallBold) + 12.0).max(20.0);
                let (fill, fg, edge) = match () {
                    _ if t.hc && here => (b.on_acc, b.hi, b.on_acc),
                    _ if t.hc => (b.card, b.tx, b.tx),
                    _ => (b.card, b.warn, b.warn),
                };
                self.cx.c.boxed((SIDE_LIST_W - 24.0 - cw, y + 8.0, cw, 20.0), 10.0, fill, Some(edge));
                self.cx.c.text(SIDE_LIST_W - 24.0 - cw + (cw - self.cx.c.width(&label, F::SmallBold)) / 2.0, y + 8.0, 20.0, &label, F::SmallBold, fg);
            }
            self.cx.ring(bx, 6.0, ctl);
            self.cx.hit(ctl, bx, IN_SIDE_LIST);
            let spoken = if n > 0 { format!("{name}, {n} {}", if n == 1 { "problem" } else { "problems" }) } else { name.to_string() };
            self.cx.say(ctl, UIA_ListItemControlTypeId, &spoken, "", false, (None, None));
            y += 38.0;
        }
    }

    fn draw_welcome_whats_new_and_the_file_at_the_foot(&mut self) {
        let b = self.cx.c.t.b;
        let vh = self.w.client_h;
        let foot = [(Ctl::Welcome, "Welcome", "\u{EA80}", true), (Ctl::WhatsNew, "What's new", "\u{E734}", false), (Ctl::Open, "Open settings.toml", "\u{E8A5}", true)];
        let mut fy = vh - 14.0 - 38.0 * foot.len() as f32;
        self.cx.c.rule(24.0, fy - 7.0, SIDE_LIST_W - 48.0, op(b.line));
        for (ctl, name, icon, opens_elsewhere) in foot {
            let bx = (12.0, fy, SIDE_LIST_W - 24.0, 36.0);
            if self.cx.hovered(ctl) {
                self.cx.c.fill_rr(bx, 6.0, op(mix(b.bg, b.tx, 0.05)));
            }
            self.cx.icon(24.0, fy, 36.0, icon, F::Icon, b.tx2);
            self.cx.c.text(52.0, fy, 36.0, name, F::Body, b.tx);
            if opens_elsewhere {
                let ow = self.cx.c.width(I_OUT, F::IconSmall);
                self.cx.icon(SIDE_LIST_W - 24.0 - ow, fy, 36.0, I_OUT, F::IconSmall, b.tx2);
            }
            self.cx.ring(bx, 6.0, ctl);
            self.cx.hit(ctl, bx, IN_SIDE_LIST);
            self.cx.say(ctl, UIA_HyperlinkControlTypeId, name, "", false, (None, None));
            fy += 38.0;
        }
    }

    fn section_in_view(&self) -> Option<Option<Section>> {
        side_item_in_view(self.w.scroll, self.out.column_h, self.w.client_h - self.out.banners_h, &self.out.section_tops)
    }
}
