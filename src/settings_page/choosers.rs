use super::*;
use crate::settings_page::cards::apps::{LEAVE_ALONE, app_choice, app_rows, open_apps_without_a_row, rule_screen_lines_and_the_id_each_writes, workspaces_a_rule_lists};
use crate::settings_page::cards::names::names_chosen;
use crate::settings_page::cards::wallpaper::{choose_wall, row_whose_wall_menu_is_open, tick_wall, wall_chosen, slideshow_folders_and_counts, pictures_in_the_wallpapers_folder, wall_state_and_value, wall_screen, scroll_wall_menu_to_line};
use crate::settings_page::cards::workspaces::ws_label_and_is_grey;
use super::menu::close_menu;

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ScreenChoice {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) side: &'static str,
    pub(crate) place_in_present: Option<usize>,
}

pub(crate) fn screen_choices(view: &crate::ws::views::View, s: &Settings) -> Vec<ScreenChoice> {
    let own = |id: &str| if s.indicator_screens.contains_key(id) { "Own place" } else { "" };
    let mut out = vec![ScreenChoice { id: None, name: "All screens".into(), side: "", place_in_present: None }];
    for (i, p) in view.present.iter().enumerate() {
        out.push(ScreenChoice { id: Some(p.id.clone()), name: p.name.clone(), side: own(&p.id), place_in_present: Some(i) });
    }
    for w in view.waiting.iter().filter(|w| !view.present.iter().any(|p| p.id == w.id)) {
        out.push(ScreenChoice { id: Some(w.id.clone()), name: w.name.clone(), side: "Not plugged in", place_in_present: None });
    }
    let unknown: Vec<&String> = s.indicator_screens.keys().filter(|id| !out.iter().any(|c| c.id.as_deref() == Some(id.as_str()))).collect();
    for id in unknown {
        out.push(ScreenChoice { id: Some(id.clone()), name: id.clone(), side: "Unknown screen", place_in_present: None });
    }
    out
}

impl Ctx<'_, '_> {
    pub(super) fn chooser_row(&mut self, y: f32, choices: &[ScreenChoice], i: usize) -> f32 {
        let ch = &choices[i];
        let mut cap = vec![];
        match &ch.id {
            None => {
                cap.push(t("The place and size for every screen without its own."));
                let named: Vec<String> = settings::store::problems()
                    .iter()
                    .filter_map(|p| p.key.strip_prefix("indicator.screens.\"")?.split('"').next().map(String::from))
                    .filter_map(|id| choices.iter().find(|c| c.id.as_deref() == Some(id.as_str())).map(|c| c.name.clone()))
                    .collect();
                if let Some(n) = named.first() {
                    cap.push(P::Why(format!(" {n} has a value des-k can't use.")));
                }
            }
            Some(id) => {
                let has = self.s.indicator_screens.contains_key(id);
                cap.push(t(match (ch.side, has) {
                    ("Not plugged in", _) => "Not plugged in. Its place and size are kept for when it's back.",
                    ("Unknown screen", _) => "des-k hasn't seen this screen. Its place and size are kept.",
                    (_, true) => "This screen has its own place or size.",
                    _ => "This screen uses All screens' place and size.",
                }));
                if has {
                    cap.push(P::Link(" Same as all screens".into(), Ctl::SameAll));
                }
            }
        }
        let pw = 240.0;
        let name = ch.name.clone();
        self.cx.say(Ctl::Screens, UIA_ComboBoxControlTypeId, "Screen", "", false, (None, Some(name.clone())));
        self.row(y, "Screen", &cap, (pw, 32.0), |c, x, y| c.screen_picker(Ctl::Screens, x, y, pw, &name), None)
    }

    pub(super) fn screen_picker(&mut self, ctl: Ctl, x: f32, y: f32, w: f32, name: &str) {
        let b = self.cx.c.t.b;
        if matches!(self.w.chooser, Some((from, ..)) if from == ctl) {
            self.cx.field((x, y, w, 32.0), b.card, Some(b.acc));
        } else {
            let fill = if self.cx.hovered(ctl) { mix(b.track, b.tx, 0.05) } else { b.track };
            self.cx.field((x, y, w, 32.0), fill, None);
        }
        self.cx.icon(x + 10.0, y, 32.0, "\u{E7F4}", F::Icon, b.tx2);
        let shown = self.cx.c.fit(name, F::Body, w - 36.0 - 26.0);
        self.cx.c.text(x + 36.0, y, 32.0, &shown, F::Body, b.tx);
        let cw = self.cx.c.width(I_CHEV, F::IconTiny);
        self.cx.icon(x + w - 10.0 - cw, y, 32.0, I_CHEV, F::IconTiny, b.tx2);
        self.cx.ring((x, y, w, 32.0), 6.0, ctl);
        self.cx.hit(ctl, (x, y, w, 32.0), IN_COLUMN);
    }

    fn screen_menu_box(&self, from: Ctl, at: Bx, cur: Option<usize>, lines: usize) -> (Bx, usize, f32) {
        let add = from == Ctl::AppAdd;
        let lines_per_column = (((self.w.client_h - 16.0 - 32.0) / 28.0).floor() as usize).max(1);
        let cols = lines.div_ceil(lines_per_column).max(1);
        let rows = lines.div_ceil(cols);
        let col_w = if add { 420.0f32.min((self.w.client_w - SIDE_LIST_W - 32.0) / cols as f32) } else { at.2.max(320.0) };
        let mw = col_w * cols as f32;
        let mh = 4.0 + 24.0 + rows as f32 * 28.0 + 4.0;
        let chosen_line_over_the_chooser_or_under_add = cur.map_or(at.1 + at.3 + 4.0, |c| at.1 - 28.0 - c as f32 * 28.0);
        let my = chosen_line_over_the_chooser_or_under_add.clamp(8.0, (self.w.client_h - mh - 8.0).max(8.0));
        let left = if add { at.0 + at.2 - mw } else { at.0 };
        let mx = left.min(self.w.client_w - mw - 16.0).max(SIDE_LIST_W);
        ((mx, my, mw, mh), rows, col_w)
    }

    fn draw_choice_line(&mut self, i: usize, line: &Choice, (x, y, w): (f32, f32, f32), on: bool, focused: bool, add: bool) {
        let t = self.cx.c.t;
        let b = t.b;
        let (name, side) = (&line.name, &line.side);
        let ctl = Ctl::ScreenItem(i);
        let ink = self.draw_menu_line_back(ctl, (x, y, w), on, focused);
        let mut nx = x + 30.0;
        if let Some(icon) = line.icon {
            self.cx.c.icon(x + 8.0, y + 6.0, 16.0, icon);
            nx = x + 32.0;
        }
        let side_chip = line.chip.filter(|_| add);
        if let Some(k) = line.chip.filter(|_| !add) {
            self.ws_chip(nx, y + 5.0, k);
            nx += self.ws_chip_w(k) + 8.0;
        }
        let sw = if side.is_empty() { 0.0 } else { self.cx.c.width(side, F::Small) + 10.0 };
        let cw = side_chip.map_or(0.0, |k| self.ws_chip_w(k) + 6.0);
        let shown = self.cx.c.fit(name, F::Body, x + w - nx - 6.0 - sw - cw);
        let ink = if line.grey && !(on && t.hc) { if add { b.tx3 } else { b.tx2 } } else { ink };
        self.cx.c.text(nx, y, 28.0, &shown, F::Body, ink);
        if let Some(k) = side_chip {
            self.ws_chip(x + w - sw - cw, y + 5.0, k);
        }
        if !side.is_empty() {
            self.cx.c.text(x + w - sw, y, 28.0, side, F::Small, if on && t.hc { b.on_acc } else { b.tx2 });
        }
        self.ring_and_hit_menu_line(ctl, (x, y, w), focused);
    }

    pub(super) fn screens_menu(&mut self) {
        let Some((from, at, focus)) = self.w.chooser else { return };
        if matches!(from, Ctl::WallPick(_)) {
            return self.wall_menu();
        }
        let (choices, cur) = chooser_lines(self.w, self.s, from);
        let add = from == Ctl::AppAdd;
        let (card, rows, col_w) = self.screen_menu_box(from, at, cur, choices.len());
        let (mx, my, ..) = card;
        let title = match from {
            Ctl::AppWs(_) => "Workspace",
            Ctl::AppAdd => "Apps open now",
            _ => "Screen",
        };
        self.draw_menu_card(card, title);
        for (i, line) in choices.iter().enumerate() {
            let at = (mx + 4.0 + (i / rows) as f32 * col_w, my + 28.0 + (i % rows) as f32 * 28.0, col_w - 8.0);
            let focused = self.w.last_input_was_a_key && focus == i;
            self.draw_choice_line(i, line, at, cur == Some(i), focused, add);
        }
        self.cx.hit(Ctl::ScreenItem(BETWEEN_MENU_LINES), card, IN_OPEN_MENU);
    }

    pub(super) fn draw_picker_mark(&self, x: f32, y: f32, r: f32, fill: u32, focus: bool) {
        self.cx.c.circle(x, y, r + 1.5, Some(ui::color::alpha(0, 0.45)), None);
        self.cx.c.circle(x, y, r, Some(op(0xFFFFFF)), None);
        self.cx.c.circle(x, y, r - 3.0, Some(op(fill)), None);
        if focus {
            self.cx.c.circle(x, y, r + 4.5, None, Some((op(self.cx.c.t.b.tx), 2.0)));
        }
    }
}

pub(super) fn place_screen_choices(w: &Win, s: &Settings) -> (Vec<ScreenChoice>, usize) {
    let list = screen_choices(&w.pics.view, s);
    let i = w.place_screen.as_ref().and_then(|id| list.iter().position(|c| c.id.as_ref() == Some(id))).unwrap_or(0);
    (list, i)
}

#[derive(Clone, Copy)]
pub(super) enum Lead {
    Check(bool),
    Tick(bool),
    Folder(bool),
    Open,
}

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Chip(usize),
    Glyph(&'static str),
    PictureSet,
}

#[derive(Clone, Default)]
pub(super) struct Choice {
    pub(super) name: String,
    pub(super) side: String,
    icon: Option<HICON>,
    chip: Option<usize>,
    grey: bool,
}

impl Choice {
    pub(super) fn new(name: &str, side: &str) -> Choice {
        Choice { name: name.into(), side: side.into(), ..Choice::default() }
    }
}

fn wall_menu_lines(w: &Win, s: &Settings, k: usize) -> (Vec<Choice>, Option<usize>) {
    let (_, pick) = wall_state_and_value(s, wall_screen(w, s).as_deref(), k);
    let n = w.wall_files.len();
    let mut lines = vec![Choice::new("Windows wallpaper", "")];
    lines.extend(w.wall_files.iter().map(|f| Choice::new(f, "")));
    lines.extend(w.wall_dirs.iter().map(|(f, _)| Choice::new(f, "")));
    lines.push(Choice::new("Open folder", ""));
    let checked_unless_a_set = match &pick {
        Pick::None => Some(0),
        Pick::Picture(p) => w.wall_files.iter().position(|f| f == p).map(|i| i + 1),
        Pick::Folder(d) => w.wall_dirs.iter().position(|(f, _)| f == d).map(|i| n + i + 1),
        Pick::Set(_) => None,
    };
    (lines, checked_unless_a_set)
}

fn app_workspaces_then_leave_alone(s: &Settings, r: usize) -> (Vec<Choice>, Option<usize>) {
    let Some(&(_, rule)) = app_rows(s).get(r) else { return (vec![], None) };
    let n = rule.map_or(s.most(), |rule| workspaces_a_rule_lists(s, rule));
    let screen = rule.and_then(|rule| rule.screen.as_deref());
    let mut lines: Vec<Choice> = (0..n)
        .map(|k| {
            let (name, grey) = ws_label_and_is_grey(s, screen, k);
            Choice { name, chip: Some(k), grey, ..Choice::default() }
        })
        .collect();
    lines.push(Choice::new(LEAVE_ALONE, ""));
    (lines, rule.map_or(Some(n), |rule| (rule.workspace < n).then_some(rule.workspace)))
}

fn app_screen_lines(w: &Win, s: &Settings, r: usize) -> (Vec<Choice>, Option<usize>) {
    let Some(rule) = app_rows(s).get(r).and_then(|&(_, rule)| rule) else { return (vec![], None) };
    let list = rule_screen_lines_and_the_id_each_writes(&w.pics.view, rule);
    let i = list.iter().position(|(id, _)| *id == rule.screen);
    (list.into_iter().map(|(_, c)| c).collect(), i)
}

fn addable_app_lines(w: &Win, s: &Settings) -> (Vec<Choice>, Option<usize>) {
    let list = open_apps_without_a_row(w, s);
    if list.is_empty() {
        return (vec![Choice { name: "Every open app has a rule".into(), grey: true, ..Choice::default() }], None);
    }
    let lines = list
        .into_iter()
        .map(|a| {
            let screen = w.pics.view.present.iter().find(|p| p.device == a.device);
            let side = format!("{} · {}", ws_label_and_is_grey(s, screen.map(|p| p.id.as_str()), a.ws).0, screen.map_or("", |p| p.name.as_str()));
            Choice { name: a.name.clone(), side, icon: Some(a.icon), chip: Some(a.ws), grey: false }
        })
        .collect();
    (lines, None)
}

pub(super) fn chooser_lines(w: &Win, s: &Settings, from: Ctl) -> (Vec<Choice>, Option<usize>) {
    match from {
        Ctl::NameScreens => {
            let (list, i) = names_chosen(w);
            (list.into_iter().map(|c| Choice::new(&c.name, &c.side)).collect(), Some(i))
        }
        Ctl::WallScreens => {
            let (list, i) = wall_chosen(w);
            (list.into_iter().map(|c| Choice::new(&c.name, &c.side)).collect(), Some(i))
        }
        Ctl::WallPick(k) => wall_menu_lines(w, s, k),
        Ctl::AppWs(r) => app_workspaces_then_leave_alone(s, r),
        Ctl::AppScreen(r) => app_screen_lines(w, s, r),
        Ctl::AppAdd => addable_app_lines(w, s),
        _ => {
            let (list, i) = place_screen_choices(w, s);
            (list.into_iter().map(|c| Choice::new(&c.name, c.side)).collect(), Some(i))
        }
    }
}

pub(super) fn after_a_screen_table_changed(keep_focus: bool) {
    let _ = set(|w| {
        let list = screen_choices(&w.pics.view, &settings::get());
        let gone = w.place_screen.as_ref().is_some_and(|id| !list.iter().any(|c| c.id.as_ref() == Some(id)));
        if gone {
            w.place_screen = None;
        }
        if gone || keep_focus {
            w.focus = Some(if list.len() > 2 { Ctl::Screens } else { Ctl::Picture });
        }
    });
    layout();
}

fn first_ticked_picture_of_a_set(w: &Win) -> Option<usize> {
    match row_whose_wall_menu_is_open(w).map(|k| wall_state_and_value(&settings::get(), wall_screen(w, &settings::get()).as_deref(), k).1) {
        Some(Pick::Set(v)) => w.wall_files.iter().position(|f| v.contains(f)).map(|p| p + 1),
        _ => None,
    }
}

pub(super) fn open_chooser(from: Ctl) {
    let Some(at) = get(|w| w.hits.iter().find(|h| h.ctl == from).map(|h| h.at)).flatten() else { return };
    let wall_folder_as_it_is_now = matches!(from, Ctl::WallPick(_)).then(|| (pictures_in_the_wallpapers_folder(), slideshow_folders_and_counts()));
    let _ = set(|w| {
        if let Some((files, dirs)) = wall_folder_as_it_is_now {
            w.wall_files = files;
            w.wall_dirs = dirs;
        }
        let (_, i) = chooser_lines(w, &settings::get(), from);
        let i = i.or_else(|| first_ticked_picture_of_a_set(w));
        let i = i.unwrap_or(0);
        w.chooser = Some((from, at, i));
        scroll_wall_menu_to_line(w, i, true);
    });
    layout();
}

fn is_an_apps_menu(c: Ctl) -> bool {
    matches!(c, Ctl::AppAdd | Ctl::AppWs(_) | Ctl::AppScreen(_))
}

fn choose_app_line(from: Ctl, edit: Option<Edit>) {
    let _ = set(|w| {
        w.chooser = None;
        w.focus = Some(from);
    });
    layout();
    if let Some(edit) = edit {
        commit(edit, "Apps");
    }
}

fn choose_screen_line(w: &mut Win, i: usize) {
    let Some((from, ..)) = w.chooser else { return };
    if from == Ctl::NameScreens {
        let (list, cur) = names_chosen(w);
        if let Some(c) = list.get(i).filter(|_| i != cur) {
            w.names_screen = c.id.clone();
            w.unsaved_names.clear();
        }
    } else if from == Ctl::WallScreens {
        if let Some(c) = wall_chosen(w).0.get(i) {
            w.wall_screen = c.id.clone();
        }
    } else if let Some(c) = place_screen_choices(w, &settings::get()).0.get(i) {
        w.place_screen = c.id.clone();
    }
    w.chooser = None;
    w.focus = Some(from);
}

pub(super) fn choose_screen(i: usize) {
    if let Some(Some((Ctl::WallPick(k), ..))) = get(|w| w.chooser) {
        return choose_wall(k, i);
    }
    if let Some((from, edit)) = get(|w| w.chooser.filter(|(from, ..)| is_an_apps_menu(*from)).map(|(from, ..)| (from, app_choice(w, &settings::get(), from, i)))).flatten() {
        return choose_app_line(from, edit);
    }
    let _ = set(|w| choose_screen_line(w, i));
    layout();
}

fn space_ticks_a_picture(from: Ctl, focus: usize) -> bool {
    matches!(from, Ctl::WallPick(_)) && get(|w| (1..=w.wall_files.len()).contains(&focus)) == Some(true)
}

pub(super) fn chooser_key(vk: VIRTUAL_KEY) {
    let Some((from, at, f, n)) = get(|w| w.chooser.map(|(from, at, f)| (from, at, f, chooser_lines(w, &settings::get(), from).0.len()))).flatten() else { return };
    match vk {
        VK_ESCAPE => close_menu(),
        VK_UP | VK_DOWN | VK_HOME | VK_END => {
            let f = match vk {
                VK_UP => f.saturating_sub(1),
                VK_DOWN => (f + 1).min(n - 1),
                VK_HOME => 0,
                _ => n - 1,
            };
            let _ = set(|w| {
                w.chooser = Some((from, at, f));
                scroll_wall_menu_to_line(w, f, false);
            });
            layout();
        }
        VK_SPACE if space_ticks_a_picture(from, f) => tick_wall(f),
        VK_RETURN | VK_SPACE => choose_screen(f),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
