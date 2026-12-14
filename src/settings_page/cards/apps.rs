use super::*;
use crate::settings_page::choosers::{Choice, Mark};
use super::workspaces::ws_label_and_is_grey;
use super::screens::screen_called;

const RULE_WS_MENU_W: f32 = 184.0;
const RULE_SCREEN_MENU_W: f32 = 204.0;

struct RuleColumns {
    icon_x: f32,
    name_x: f32,
    name_w: f32,
    ws_menu_x: f32,
    screen_menu_x: f32,
}

impl Ctx<'_, '_> {
    pub(super) fn app_add(&mut self, y: f32) -> f32 {
        let bw = self.cx.btn_w("Add app", Some(I_ADD));
        self.row(y, "Add an app", &[t("Pick an app that's open now. Its rule starts where its window is now.")], (bw, 32.0), |c, x, y| {
            c.cx.button(Ctl::AppAdd, x, y, "Add app", Some(I_ADD), false, 1);
        }, None)
    }

    fn rule_columns(&self) -> RuleColumns {
        let (x, w) = (COLUMN_X + 16.0, self.column_w - 32.0);
        let remove = x + w - 32.0;
        let screen = remove - 12.0 - RULE_SCREEN_MENU_W;
        let ws = screen - 12.0 - RULE_WS_MENU_W;
        RuleColumns { icon_x: x, name_x: x + 40.0, name_w: (ws - 16.0 - x - 40.0).max(40.0), ws_menu_x: ws, screen_menu_x: screen }
    }

    pub(super) fn app_rules(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let n = app_rows(self.s).len();
        self.header(y, "Rules", Some(n.min(99) as u8), "");
        let (plain, bold) = ("New windows only · ", "your screens stay");
        let rw = self.cx.c.width(plain, F::Small) + self.cx.c.width(bold, F::SmallBold);
        self.cx.c.para(COLUMN_X + self.column_w - 16.0 - rw, y + 11.0, rw + 1.0, 16.0, &[(plain, F::Small, b.tx2), (bold, F::SmallBold, b.tx)]);
        let mut h = 38.0;
        if n == 0 {
            return h + self.no_rules_yet(y + h);
        }
        let cols = self.rule_columns();
        for (text, x) in [("App", cols.name_x), ("Workspace", cols.ws_menu_x), ("Screen", cols.screen_menu_x)] {
            self.cx.c.text(x, y + h, 33.0, text, F::Small, b.tx2);
        }
        h += 33.0;
        for i in 0..n {
            self.sep(y + h);
            h += self.app_row(y + h, i);
        }
        h
    }

    fn app_row(&mut self, y: f32, i: usize) -> f32 {
        let b = self.cx.c.t.b;
        let (key, rule) = app_rows(self.s)[i];
        let RuleColumns { icon_x: x, name_x: nx, name_w: nw, ws_menu_x: wx, screen_menu_x: sx } = self.rule_columns();
        let seen = self.w.pics.open_apps.iter().find(|a| a.key == *key).cloned();
        let name = seen.as_ref().map_or_else(|| key.clone(), |a| a.name.clone());
        let note = rule.and_then(|rule| app_note_and_is_warning(&self.w.pics.view, self.s, rule));
        let note_ink = |warn: bool| if warn { b.warn } else { b.tx2 };
        let sub_h = match &note {
            Some((text, warn)) => self.measured(|c| c.cx.c.para(nx + 18.0, 0.0, nw - 18.0, 16.0, &[(text, F::Small, note_ink(*warn))])),
            None => 16.0,
        };
        let h = (10.0 + 20.0 + 2.0 + sub_h + 10.0).max(60.0);
        let ty = y + (h - 22.0 - sub_h) / 2.0;
        let iy = y + (h - 24.0) / 2.0;
        match &seen {
            Some(a) => self.cx.c.icon(x, iy, 24.0, a.icon),
            None => {
                self.cx.c.stroke_rr((x + 0.5, iy + 0.5, 23.0, 23.0), 6.0, 1.0, op(b.tx3));
                let gw = self.cx.c.width(I_APP, F::IconSmall);
                self.cx.icon(x + (24.0 - gw) / 2.0, iy, 24.0, I_APP, F::IconSmall, b.tx3);
            }
        }
        let shown = self.cx.c.fit(&name, F::Bold, nw);
        self.cx.c.text(nx, ty, 20.0, &shown, F::Bold, b.tx);
        match &note {
            Some((text, warn)) => {
                self.cx.icon(nx, ty + 22.0, 16.0, if *warn { I_WARN } else { I_INFO }, F::IconTiny, note_ink(*warn));
                self.cx.c.para(nx + 18.0, ty + 22.0, nw - 18.0, 16.0, &[(text, F::Small, note_ink(*warn))]);
            }
            None if seen.is_none() => self.cx.c.text(nx, ty + 22.0, 16.0, "Not running", F::Small, b.tx2),
            None => {
                let is_store_app_id = key.contains('!');
                let f = if is_store_app_id { F::Mono } else { F::Small };
                let k = self.cx.c.fit(key, f, nw);
                self.cx.c.text(nx, ty + 22.0, 16.0, &k, f, b.tx2);
            }
        }
        let my = y + (h - 32.0) / 2.0;
        let Some(rule) = rule else {
            self.cx.say(Ctl::AppWs(i), UIA_ComboBoxControlTypeId, &format!("Workspace for {name}"), "", self.cx.read_only, (None, Some(LEAVE_ALONE.into())));
            self.menu_button(Ctl::AppWs(i), (wx, my, RULE_WS_MENU_W), Mark::Glyph(I_ALONE), LEAVE_ALONE, false);
            self.remove_rule_button(i, sx + RULE_SCREEN_MENU_W + 12.0, my, &name);
            return h;
        };
        let (ws, grey) = ws_label_and_is_grey(self.s, rule.screen.as_deref(), rule.workspace);
        let screen = rule.screen.as_deref().map_or_else(|| "Any screen".to_string(), |id| self.screen_called(id));
        let help = note.as_ref().map_or(String::new(), |(text, _)| text.clone());
        self.cx.say(Ctl::AppWs(i), UIA_ComboBoxControlTypeId, &format!("Workspace for {name}"), &help, self.cx.read_only, (None, Some(ws.clone())));
        self.menu_button(Ctl::AppWs(i), (wx, my, RULE_WS_MENU_W), Mark::Chip(rule.workspace), &ws, grey);
        self.cx.say(Ctl::AppScreen(i), UIA_ComboBoxControlTypeId, &format!("Screen for {name}"), "", self.cx.read_only, (None, Some(screen.clone())));
        self.menu_button(Ctl::AppScreen(i), (sx, my, RULE_SCREEN_MENU_W), Mark::Glyph(I_SCREEN), &screen, false);
        self.remove_rule_button(i, sx + RULE_SCREEN_MENU_W + 12.0, my, &name);
        h
    }

    pub(super) fn menu_button(&mut self, ctl: Ctl, (x, y, w): (f32, f32, f32), mark: Mark, label: &str, grey: bool) {
        let b = self.cx.c.t.b;
        let open = matches!(self.w.chooser, Some((from, ..)) if from == ctl);
        let fill = if open { b.card } else if self.cx.hovered(ctl) && !self.cx.read_only { mix(b.track, b.tx, 0.05) } else { b.track };
        if open {
            self.cx.field((x, y, w, 32.0), fill, Some(b.acc));
        } else {
            self.cx.field((x, y, w, 32.0), fill, None);
        }
        let mut tx = x + 10.0;
        match mark {
            Mark::Chip(k) => {
                self.ws_chip(tx, y + 7.0, k);
                tx += self.ws_chip_w(k) + 8.0;
            }
            Mark::Glyph(g) => {
                self.cx.icon(tx, y, 32.0, g, F::Icon, b.tx2);
                tx += 26.0;
            }
            Mark::PictureSet => {
                self.draw_two_pictures_the_front_one_masked_by(fill, tx, y);
                tx += 26.0;
            }
        }
        let cw = self.cx.c.width(I_CHEV, F::IconTiny);
        let shown = self.cx.c.fit(label, F::Body, x + w - 18.0 - cw - tx);
        self.cx.c.text(tx, y, 32.0, &shown, F::Body, if grey || self.cx.read_only { b.tx2 } else { b.tx });
        self.cx.icon(x + w - 10.0 - cw, y, 32.0, I_CHEV, F::IconTiny, b.tx2);
        self.cx.ring((x, y, w, 32.0), 6.0, ctl);
        self.cx.hit(ctl, (x, y, w, 32.0), IN_COLUMN);
    }

    fn draw_two_pictures_the_front_one_masked_by(&mut self, fill: u32, tx: f32, y: f32) {
        let b = self.cx.c.t.b;
        self.cx.icon(tx + 4.0, y - 3.0, 32.0, I_PIC, F::IconSmall, mix(fill, b.tx2, 0.6));
        let gw = self.cx.c.width(I_PIC, F::IconSmall);
        self.cx.c.fill_rr((tx - 1.0, y + 11.0, gw + 2.0, 14.0), 2.0, op(fill));
        self.cx.icon(tx, y + 2.0, 32.0, I_PIC, F::IconSmall, b.tx2);
    }

    fn remove_rule_button(&mut self, i: usize, x: f32, y: f32, name: &str) {
        let b = self.cx.c.t.b;
        let ctl = Ctl::AppX(i);
        let hot = self.cx.hovered(ctl) && !self.cx.read_only;
        if hot {
            self.cx.c.boxed((x, y, 32.0, 32.0), 4.0, mix(b.card, b.tx, 0.06), Some(b.line));
        }
        let iw = self.cx.c.width(I_X, F::IconTiny);
        let ink = match () {
            _ if self.cx.read_only => b.tx3,
            _ if hot => b.tx,
            _ => b.tx2,
        };
        self.cx.icon(x + (32.0 - iw) / 2.0, y, 32.0, I_X, F::IconTiny, ink);
        self.cx.ring((x, y, 32.0, 32.0), 6.0, ctl);
        self.cx.hit(ctl, (x, y, 32.0, 32.0), IN_COLUMN);
        self.cx.say(ctl, UIA_ButtonControlTypeId, &format!("Remove {name}"), "Takes this app out of settings.toml.", self.cx.read_only, (None, None));
    }

    fn no_rules_yet(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let hc = self.cx.c.t.hc;
        let cx = COLUMN_X + self.column_w / 2.0;
        let tile = if hc { b.card } else { mix(b.card, b.acc_a, 0.09) };
        self.cx.c.boxed((cx - 24.0, y + 28.0, 48.0, 48.0), 12.0, tile, hc.then_some(b.line));
        let gw = self.cx.c.width(I_APPS, F::Icon);
        self.cx.icon(cx - gw / 2.0, y + 28.0, 48.0, I_APPS, F::Icon, if hc { b.tx } else { b.acc });
        let mut ly = y + 86.0;
        for (text, f, ink, lh) in [
            ("No rules yet", F::Bold, b.tx, 20.0),
            ("Add an app and its new windows open on the workspace you pick, wherever you are.", F::Small, b.tx2, 16.0),
            ("You can also write rules under [apps] in settings.toml.", F::Small, b.tx2, 16.0),
        ] {
            let tw = self.cx.c.width(text, f);
            self.cx.c.text(cx - tw / 2.0, ly, lh, text, f, ink);
            ly += lh + 2.0;
        }
        ly - y + 26.0
    }
}

pub(in crate::settings_page) fn rule_screen_lines_and_the_id_each_writes(v: &crate::ws::views::View, rule: &settings::Rule) -> Vec<(Option<String>, Choice)> {
    let mut out = vec![(None, Choice::new("Any screen", "Where it opens"))];
    for p in &v.present {
        out.push((Some(p.id.clone()), Choice::new(&p.name, "")));
    }
    for w in v.waiting.iter().filter(|w| !v.present.iter().any(|p| p.id == w.id)) {
        out.push((Some(w.id.clone()), Choice::new(&w.name, "Not plugged in")));
    }
    if let Some(id) = rule.screen.as_ref().filter(|id| !out.iter().any(|(o, _)| o.as_ref() == Some(*id))) {
        out.push((Some(id.clone()), Choice::new(id, "Not seen yet")));
    }
    out
}

pub(in crate::settings_page) fn open_apps_without_a_row<'a>(w: &'a Win, s: &Settings) -> Vec<&'a crate::apps::Seen> {
    w.pics.open_apps.iter().filter(|a| !s.apps.iter().any(|(k, _)| *k == a.key) && !s.alone.contains(&a.key)).collect()
}

pub(in crate::settings_page) const LEAVE_ALONE: &str = "Leave alone";
const I_ALONE: &str = "\u{ED1A}";

pub(in crate::settings_page) fn app_rows(s: &Settings) -> Vec<(&String, Option<&settings::Rule>)> {
    let mut left_alone_by_key: Vec<&String> = s.alone.iter().collect();
    left_alone_by_key.sort();
    s.apps.iter().map(|(k, r)| (k, Some(r))).chain(left_alone_by_key.into_iter().map(|k| (k, None))).collect()
}

pub(in crate::settings_page) fn workspaces_a_rule_lists(s: &Settings, rule: &settings::Rule) -> usize {
    rule.screen.as_deref().map_or(s.most(), |id| s.count_for(id))
}

fn app_note_and_is_warning(v: &crate::ws::views::View, s: &Settings, rule: &settings::Rule) -> Option<(String, bool)> {
    let k = rule.workspace;
    match rule.screen.as_deref() {
        Some(id) if k >= s.count_for(id) => {
            return Some((format!("Waits: {} has {} workspaces", screen_called(v, s, id), s.count_for(id)), false));
        }
        None => {
            let plugged_in_screens_short_of_it: Vec<String> = v.present.iter().filter(|p| k >= s.count_for(&p.id)).map(|p| p.name.clone()).collect();
            return (!plugged_in_screens_short_of_it.is_empty()).then(|| (format!("Waits on {}: fewer workspaces", plugged_in_screens_short_of_it.join(", ")), false));
        }
        Some(_) => {}
    }
    let id = rule.screen.as_deref()?;
    match () {
        _ if v.present.iter().any(|p| p.id == id) => None,
        _ if v.waiting.iter().any(|w| w.id == id) => Some(("Screen not plugged in, windows wait on the main display".into(), false)),
        _ => Some(("des-k hasn't seen this screen yet".into(), true)),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum AppChange {
    Add(usize, Option<String>),
    Ws(usize),
    Screen(Option<String>),
    Remove,
    LeaveAlone,
}

pub(crate) fn app_edit(key: &str, change: AppChange) -> Edit {
    let path = |leaf: Option<&str>| [Some("apps"), Some(key), leaf].into_iter().flatten().map(String::from).collect::<Vec<_>>();
    match change {
        AppChange::Add(ws, screen) => {
            let mut t = toml_edit::InlineTable::new();
            t.insert("workspace", (ws as i64 + 1).into());
            if let Some(id) = screen {
                t.insert("screen", id.into());
            }
            t.fmt();
            Edit::At(path(None), t.into())
        }
        AppChange::Ws(ws) => Edit::At(path(Some("workspace")), (ws as i64 + 1).into()),
        AppChange::Screen(Some(id)) => Edit::At(path(Some("screen")), id.into()),
        AppChange::Screen(None) => Edit::Remove(path(Some("screen"))),
        AppChange::Remove => Edit::Remove(path(None)),
        AppChange::LeaveAlone => Edit::At(path(None), "alone".into()),
    }
}

pub(in crate::settings_page) fn app_choice(w: &Win, s: &Settings, from: Ctl, i: usize) -> Option<Edit> {
    match from {
        Ctl::AppAdd => {
            let a = *open_apps_without_a_row(w, s).get(i)?;
            let screen = w.pics.view.present.iter().find(|p| p.device == a.device).map(|p| p.id.clone());
            Some(app_edit(&a.key, AppChange::Add(a.ws, screen)))
        }
        Ctl::AppWs(r) => {
            let (key, rule) = *app_rows(s).get(r)?;
            let key = settings::edit::app_key_in_file(key);
            match rule {
                Some(rule) if i == workspaces_a_rule_lists(s, rule) => Some(app_edit(&key, AppChange::LeaveAlone)),
                Some(rule) => (i != rule.workspace && i < workspaces_a_rule_lists(s, rule)).then(|| app_edit(&key, AppChange::Ws(i))),
                None => (i < s.most()).then(|| app_edit(&key, AppChange::Add(i, None))),
            }
        }
        Ctl::AppScreen(r) => {
            let (key, rule) = app_rows(s).get(r).and_then(|&(k, r)| Some((k, r?)))?;
            let id = rule_screen_lines_and_the_id_each_writes(&w.pics.view, rule).into_iter().nth(i)?.0;
            (id != rule.screen).then(|| app_edit(&settings::edit::app_key_in_file(key), AppChange::Screen(id)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
