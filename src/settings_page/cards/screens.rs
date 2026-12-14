use super::*;
use crate::ws::screens::Moved;

impl Ctx<'_, '_> {
    pub(super) fn screen_called(&self, id: &str) -> String {
        screen_called(&self.w.pics.view, self.s, id)
    }

    pub(super) fn a_screen_can_have_its_own_count(&self) -> bool {
        tile_rows(self.w) > 1 || self.s.count_by_screen.values().any(|&n| n != self.s.shared_count)
    }

    pub(super) fn row_count(&self, r: usize) -> usize {
        row_id(self.w, r).map_or(self.s.shared_count, |id| self.s.count_for(&id))
    }

    pub(super) fn what_a_removal_moves(&self, what: Removal) -> NoteSpec {
        let (shared, d) = (self.s.shared_count, DEFAULTS.shared_count);
        let every = if self.a_screen_can_have_its_own_count() { "every screen without its own count" } else { "every screen" };
        let removals = &self.w.pics.view.removals;
        let (title, list, to, one) = match what {
            Removal::LastOfRow(r) => {
                let id = row_id(self.w, r).unwrap_or_default();
                let (n, name) = (self.s.count_for(&id), self.screen_called(&id));
                let title = if self.cx.focused(Ctl::Tiles(r)) { format!("Delete or Left removes workspace {n} from {name}") } else { format!("× removes workspace {n} from {name}") };
                let list: Vec<Moved> = removals.get(2).map(|l| l.iter().filter(|m| m.id == id).cloned().collect()).unwrap_or_default();
                (title, list, n - 1, true)
            }
            Removal::SharedMinus => (format!("− removes workspace {shared} from {every}"), removals.first().cloned().unwrap_or_default(), shared - 1, true),
            Removal::SharedReset => (format!("Reset goes back to {d} and removes workspaces {} to {shared} from {every}", d + 1), removals.get(1).cloned().unwrap_or_default(), d, false),
        };
        let mut parts = vec![if one { format!("Its windows move to workspace {to}.") } else { format!("Their windows move to workspace {to}.") }];
        let win = |k: usize| if k == 1 { "1 window".to_string() } else { format!("{k} windows") };
        for m in list.iter().filter(|m| m.windows > 0 && !m.unplugged) {
            parts.push(format!("{}: {}.", m.name, win(m.windows)));
        }
        for m in list.iter().filter(|m| m.windows > 0 && m.unplugged) {
            parts.push(format!("{} (not plugged in): {}.", m.name, win(m.windows)));
        }
        for m in list.iter().filter(|m| m.windows == 0 && !m.unplugged) {
            parts.push(format!("{}: nothing moves.", m.name));
        }
        parts.push(format!("A screen showing a removed workspace switches to {to}. There is no undo."));
        NoteSpec { tone: Tone::Warn, icon: I_WARN, title, lines: vec![t(parts.join(" "))], buttons: vec![], group: IN_COLUMN }
    }

    pub(super) fn name_of(&self, sc: &crate::ws::views::ScreenInfo) -> String {
        self.w.pics.view.names.iter().find(|(d, _)| *d == sc.device).map_or_else(|| sc.name.clone(), |(_, n)| n.clone())
    }

    pub(super) fn names_here(&self, device: &str) -> Vec<String> {
        let Some(p) = self.w.pics.view.present.iter().find(|p| p.device == device) else { return vec![] };
        (0..self.s.count_for(&p.id)).map(|i| self.s.ws_name(&p.id, i).unwrap_or_default().to_string()).collect()
    }

    pub(super) fn active_on(&self, device: &str) -> usize {
        self.w.pics.view.active.iter().find(|(d, _)| d == device).map_or(0, |(_, a)| *a)
    }

    fn tiles_w(&self, n: usize, add: bool) -> f32 {
        let tw = if n > 6 { 40.0 } else { 48.0 };
        n as f32 * tw + (n as f32 - 1.0) * 6.0 + if add { 6.0 + tw } else { 0.0 }
    }

    fn row_title(&self, id: &str, name: String) -> String {
        if self.s.follows_shared(id) { name } else { format!("{name} · its own count") }
    }

    pub(super) fn screen_row(&mut self, y: f32, row: usize, sc: &crate::ws::views::ScreenInfo, gone: &[usize]) -> f32 {
        let id = row_id(self.w, row).unwrap_or_default();
        let n = self.s.count_for(&id);
        let name = self.row_title(&id, self.name_of(sc));
        let a = self.active_on(&sc.device);
        let (rw, rh) = (sc.rect.right - sc.rect.left, sc.rect.bottom - sc.rect.top);
        let cap = vec![t(format!("{rw} × {rh} · {}% · on workspace {}", sc.scale, a + 1))];
        let counts: Vec<usize> = (0..n).map(|ws| self.w.pics.view.windows.iter().filter(|(d, k, _)| *d == sc.device && *k == ws).count()).collect();
        let add = n < 9;
        let tw = self.tiles_w(n, add);
        let label = self.name_of(sc);
        let mut h = self.row(y, &name, &cap, (tw, 34.0), |c, x, y| c.tiles(x, y, &counts, (row, &label), Some(a), gone, add), None);
        h = h.max(60.0);
        h
    }

    #[allow(clippy::too_many_arguments)]
    fn tiles(&mut self, x: f32, y: f32, counts: &[usize], (row, label): (usize, &str), in_view_if_plugged_in: Option<usize>, gone: &[usize], add: bool) {
        let t = self.cx.c.t;
        let b = t.b;
        let n = counts.len();
        let tw = if n > 6 { 40.0 } else { 48.0 };
        let away = in_view_if_plugged_in.is_none();
        let device = if away { String::new() } else { self.w.pics.screens.get(row).map(|s| s.device.clone()).unwrap_or_default() };
        for (i, &k) in counts.iter().enumerate() {
            let tx = x + i as f32 * (tw + 6.0);
            let bx = (tx, y, tw, 34.0);
            let cur = in_view_if_plugged_in == Some(i);
            let (fill, ink) = match () {
                _ if away => (b.track, b.tx2),
                _ if t.hc && cur => (b.hi, b.on_acc),
                _ if t.hc => (b.card, b.tx),
                _ => (b.ws[i], b.on_ws[i]),
            };
            if cur && !t.hc {
                self.cx.c.fill_rr((tx - 4.0, y - 4.0, tw + 8.0, 42.0), 8.0, op(b.tx));
                self.cx.c.fill_rr((tx - 2.0, y - 2.0, tw + 4.0, 38.0), 6.0, op(b.card));
            }
            if away || t.hc {
                self.cx.c.boxed(bx, 4.0, fill, Some(if away { b.line } else { b.tx }));
            } else {
                self.cx.c.fill_rr(bx, 4.0, op(fill));
            }
            self.cx.c.text(tx + 6.0, y + 34.0 - 19.0, 16.0, &(i + 1).to_string(), F::SmallBold, ink);
            let marks = k.min(3);
            for m in 0..marks {
                let mx = tx + tw - 4.0 - (marks - m) as f32 * 10.0 + 2.0;
                let col = if away { b.tx3 } else if t.hc { if cur { b.on_acc } else { b.tx } } else { b.marks_on_ws[i] };
                self.cx.c.fill_rr((mx, y + 4.0, 8.0, 10.0), 2.0, ui::color::alpha(col, if away || t.hc { 1.0 } else { 0.9 }));
            }
            if gone.contains(&i) {
                self.cx.c.stroke_dash((tx + 1.0, y + 1.0, tw - 2.0, 32.0), 3.0, 2.0, op(b.tx), DashStyleDash);
            }
            let ctl = if away { Ctl::Tiles(row) } else { Ctl::WsTile(row, i) };
            if !away {
                if self.cx.hovered(ctl) && self.clicks_open_the_color_picker() && !cur {
                    self.cx.cue(bx, ink);
                }
                self.cx.hit(ctl, bx, IN_COLUMN);
                self.out.picker_anchors.tiles.push((device.clone(), i, bx));
            } else if i + 1 == n {
                self.cx.hit(ctl, bx, IN_COLUMN);
            }
            if i + 1 == n && n > 2 && !self.cx.read_only {
                let show = self.cx.hovered(ctl) || self.cx.hovered(Ctl::TileRemove(row)) || self.cx.focused(Ctl::Tiles(row));
                if show {
                    let (cx, cy) = (tx + tw + 2.0, y - 2.0);
                    let hov = self.cx.hovered(Ctl::TileRemove(row));
                    let (bg, fg) = if hov { (b.tx, b.card) } else { (b.card, b.tx) };
                    self.cx.c.circle(cx, cy, 9.0, Some(op(bg)), Some((op(b.tx3), 1.0)));
                    self.cx.c.lines(&[(cx - 3.0, cy - 3.0), (cx + 3.0, cy + 3.0)], 1.2, op(fg));
                    self.cx.c.lines(&[(cx + 3.0, cy - 3.0), (cx - 3.0, cy + 3.0)], 1.2, op(fg));
                    self.cx.hit(Ctl::TileRemove(row), (cx - 10.0, cy - 10.0, 20.0, 20.0), IN_COLUMN);
                }
            }
        }
        if !away {
            self.out.picker_anchors.plugged_in_tile_rows.push((device, (x, y, self.tiles_w(n, add), 34.0)));
        }
        if add {
            let ax = x + n as f32 * (tw + 6.0);
            let off = self.cx.read_only;
            let fill = if self.cx.hovered(Ctl::TileAdd(row)) && !off { mix(b.card, b.tx, 0.06) } else { b.card };
            self.cx.c.boxed((ax, y, tw, 34.0), 4.0, fill, Some(b.tx3));
            let iw = self.cx.c.width(I_ADD, F::IconSmall);
            self.cx.icon(ax + (tw - iw) / 2.0, y, 34.0, I_ADD, F::IconSmall, if off { b.tx3 } else { b.tx2 });
            self.cx.hit(Ctl::TileAdd(row), (ax, y, tw, 34.0), IN_COLUMN);
        }
        let w = self.tiles_w(n, add);
        self.cx.ring((x - 3.0, y - 3.0, w + 6.0, 40.0), 6.0, Ctl::Tiles(row));
        if !self.cx.narrator_reads.iter().any(|(c, _)| *c == Ctl::Tiles(row)) {
            let name = format!("{label} workspaces, {n}");
            self.cx.say(Ctl::Tiles(row), UIA_SpinnerControlTypeId, &name, "Right adds one to this screen; Left or Delete removes its last.", self.cx.read_only, (None, Some(n.to_string())));
        }
    }

    pub(super) fn away_row(&mut self, y: f32, i: usize, a: &crate::ws::views::Waiting, gone: &[usize]) -> f32 {
        let row = self.w.pics.screens.len() + i;
        let n = self.s.count_for(&a.id);
        let total: usize = a.windows.iter().sum();
        let wait = if total == 1 { "1 window waits".to_string() } else { format!("{total} windows wait") };
        let cap = vec![t(format!("Not plugged in · {wait} for it and go back when you plug it in. Forget leaves them where they are now."))];
        let counts: Vec<usize> = (0..n).map(|ws| a.windows.get(ws).copied().unwrap_or(0)).collect();
        let add = n < 9;
        let tw = self.tiles_w(n, add);
        let fw = self.cx.btn_w("Forget", None);
        let title = self.row_title(&a.id, a.name.clone());
        self.row(y, &title, &cap, (tw + 16.0 + fw, 34.0), |c, x, y| {
            c.tiles(x, y, &counts, (row, &a.name), None, gone, add);
            c.cx.button(Ctl::Forget(i), x + tw + 16.0, y + 1.0, "Forget", None, false, 1);
        }, None)
        .max(60.0)
    }

    pub(super) fn screens_art(&mut self, y: f32) -> f32 {
        let list = self.w.pics.screens.clone();
        if list.is_empty() {
            return 0.0;
        }
        let b = self.cx.c.t.b;
        let (wd, ht) = (420.0, 150.0);
        let bx = list.iter().map(|s| s.rect.left).min().unwrap_or(0) as f32;
        let by = list.iter().map(|s| s.rect.top).min().unwrap_or(0) as f32;
        let bw = list.iter().map(|s| s.rect.right).max().unwrap_or(1) as f32 - bx;
        let bh = list.iter().map(|s| s.rect.bottom).max().unwrap_or(1) as f32 - by;
        let sc = ((wd - 4.0) / bw).min((ht - 18.0) / bh).min(0.09);
        let ox = COLUMN_X + (self.column_w - wd) / 2.0 + (wd - bw * sc) / 2.0;
        let oy = y + 12.0 + (ht - (bh * sc + 16.0)) / 2.0;
        for s in &list {
            let x = ox + (s.rect.left as f32 - bx) * sc + 3.0;
            let yy = oy + (s.rect.top as f32 - by) * sc + 3.0;
            let (w, h) = ((s.rect.right - s.rect.left) as f32 * sc - 6.0, (s.rect.bottom - s.rect.top) as f32 * sc - 6.0);
            let below = list.iter().any(|o| o.device != s.device && (o.rect.top - s.rect.bottom).abs() < 2 && o.rect.left < s.rect.right && o.rect.right > s.rect.left);
            let laptop = s.name == "Built-in display";
            if !below {
                if laptop {
                    let pts = [(x - 6.0, yy + h), (x + w + 6.0, yy + h), (x + w + 3.0, yy + h + 4.0), (x - 3.0, yy + h + 4.0)];
                    self.cx.c.fill_rr((pts[0].0, pts[0].1, w + 12.0, 4.0), 2.0, op(b.stand));
                } else {
                    self.cx.c.fill_rr((x + w / 2.0 - 8.0, yy + h, 16.0, 9.0), 0.0, op(b.stand));
                    self.cx.c.fill_rr((x + w / 2.0 - 22.0, yy + h + 9.0, 44.0, 3.0), 1.5, op(b.stand));
                }
            }
            let a = self.active_on(&s.device);
            self.cx.c.fill_rr((x, yy, w, h), 6.0, op(b.bezel));
            let (fill, ink) = if self.cx.c.t.hc { (b.card, b.tx) } else { (b.ws[a.min(8)], b.on_ws[a.min(8)]) };
            self.cx.c.fill_rr((x + 2.0, yy + 2.0, w - 4.0, h - 4.0), 4.0, op(fill));
            let name = self.name_of(s);
            if h >= 45.0 && self.cx.c.width(&name, F::Small) <= w - 16.0 {
                self.cx.c.text(x + 9.0, yy + 7.0, 16.0, &name, F::Small, ink);
            }
            self.cx.c.text(x + 9.0, yy + h - 32.0, 28.0, &(a + 1).to_string(), F::Title, ink);
        }
        12.0 + ht + 4.0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::settings_page) enum Removal {
    LastOfRow(usize),
    SharedMinus,
    SharedReset,
}

pub(in crate::settings_page) fn tile_rows(w: &Win) -> usize {
    w.pics.screens.len() + w.pics.view.waiting.len()
}

pub(in crate::settings_page) fn row_id(w: &Win, r: usize) -> Option<String> {
    match w.pics.screens.get(r) {
        Some(sc) => w.pics.view.present.iter().find(|p| p.device == sc.device).map(|p| p.id.clone()),
        None => w.pics.view.waiting.get(r - w.pics.screens.len()).map(|a| a.id.clone()),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::settings_page) enum RowWrite {
    SharedCountOfTheOnlyRow(usize),
    OwnLine(usize),
    LineOutSinceItEqualsTheSharedCount,
}

pub(in crate::settings_page) fn row_write(rows: usize, has_line: bool, new: usize, shared: usize) -> RowWrite {
    match () {
        _ if rows == 1 && !has_line => RowWrite::SharedCountOfTheOnlyRow(new),
        _ if new == shared => RowWrite::LineOutSinceItEqualsTheSharedCount,
        _ => RowWrite::OwnLine(new),
    }
}

pub(in crate::settings_page) fn shared_edit(s: &Settings, new: usize) -> Edit {
    let set = Edit::Value("workspaces", toml_edit::Value::from(new as i64));
    s.count_by_screen.iter().filter(|&(_, &n)| n == s.shared_count).fold(set, |e, (id, _)| Edit::Pair(Box::new(e), Box::new(line_out(id))))
}

fn line_out(id: &str) -> Edit {
    Edit::Remove(vec!["workspaces_per_screen".into(), id.into()])
}

pub(in crate::settings_page) fn row_edit(s: &Settings, rows: usize, id: &str, new: usize) -> Edit {
    match row_write(rows, !s.follows_shared(id), new, s.shared_count) {
        RowWrite::SharedCountOfTheOnlyRow(n) => shared_edit(s, n),
        RowWrite::LineOutSinceItEqualsTheSharedCount => line_out(id),
        RowWrite::OwnLine(n) => Edit::At(vec!["workspaces_per_screen".into(), id.into()], toml_edit::Value::from(n as i64)),
    }
}

pub(in crate::settings_page) fn screen_called(v: &crate::ws::views::View, s: &Settings, id: &str) -> String {
    v.present
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.name.clone())
        .or_else(|| v.waiting.iter().find(|w| w.id == id).map(|w| w.name.clone()))
        .or_else(|| s.screen_rename(id).map(String::from))
        .unwrap_or_else(|| id.to_string())
}

#[cfg(test)]
mod tests;
