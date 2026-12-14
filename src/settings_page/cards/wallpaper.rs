use super::*;
use crate::settings_page::choosers::{Lead, Mark, chooser_lines};
use crate::settings_page::rows::{Card, MINUTES_IN_WORDS, SLIDESHOW_MINUTES_LADDER, ladder_step, minutes};
use super::names::{NameChoice, name_choices};

const WALL_MENU_BUTTON_W: f32 = 264.0;
const WALL_TIME_PER_PICTURE_W: f32 = 148.0;
const PREVIEW_W: f32 = 64.0;
const PREVIEW_H: f32 = 40.0;
const PREVIEW_ASPECT: f32 = 1.6;
const MENU_PICTURES_AT_MOST: usize = 10;
const WHEEL_NOTCH: f32 = 120.0;
const PICTURES_PER_NOTCH: f32 = 3.0;

pub(in crate::settings_page) const TIME_PER_PICTURE_KEYS: [&str; 9] = ["wallpaper.intervals.ws1", "wallpaper.intervals.ws2", "wallpaper.intervals.ws3", "wallpaper.intervals.ws4", "wallpaper.intervals.ws5", "wallpaper.intervals.ws6", "wallpaper.intervals.ws7", "wallpaper.intervals.ws8", "wallpaper.intervals.ws9"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum WallState {
    AllScreensRow,
    FollowsAllScreens,
    OwnEvenIfEqualToAllScreens,
    WindowsWallpaperOnThisScreen,
}

pub(crate) fn wall_state_and_value(s: &Settings, screen: Option<&str>, k: usize) -> (WallState, Pick) {
    let all = s.wallpaper[k].clone();
    let Some(id) = screen else { return (WallState::AllScreensRow, all) };
    match s.wallpaper_screens.get(id).and_then(|a| a[k].clone()) {
        None => (WallState::FollowsAllScreens, all),
        Some(Pick::None) => (WallState::WindowsWallpaperOnThisScreen, Pick::None),
        Some(p) => (WallState::OwnEvenIfEqualToAllScreens, p),
    }
}

fn wall_value_name(p: &Pick) -> String {
    match p {
        Pick::None => String::new(),
        Pick::Picture(f) | Pick::Folder(f) => f.clone(),
        Pick::Set(v) => format!("{} pictures", v.len()),
    }
}

fn why_it_cant_show(p: &Pick, problem: crate::wallpaper::Problem) -> &'static str {
    use crate::wallpaper::Problem;
    match (p, problem) {
        (Pick::Set(_), Problem::Missing) => "none are in the folder",
        (Pick::Set(_), Problem::Unreadable) => "none can be read",
        _ => problem.why(),
    }
}

fn as_the_file_holds_it(p: &Pick) -> toml_edit::Value {
    match p {
        Pick::None => "".into(),
        Pick::Picture(f) | Pick::Folder(f) => f.as_str().into(),
        Pick::Set(v) => {
            let mut list: toml_edit::Array = v.iter().map(String::as_str).collect();
            list.fmt();
            list.into()
        }
    }
}

pub(in crate::settings_page) fn wall_path(screen: Option<&str>, k: usize) -> Vec<String> {
    let key = format!("ws{}", k + 1);
    match screen {
        Some(id) => vec!["wallpaper".into(), "screens".into(), id.into(), key],
        None => vec!["wallpaper".into(), key],
    }
}

pub(in crate::settings_page) fn wall_use_edit(s: &Settings, plugged_in: &[String], k: usize) -> Option<Edit> {
    plugged_in
        .iter()
        .filter(|id| s.wallpaper_screens.get(*id).is_some_and(|o| o[k].is_some()))
        .map(|id| Edit::Remove(wall_path(Some(id), k)))
        .reduce(|a, b| Edit::Pair(Box::new(a), Box::new(b)))
}

pub(crate) fn wall_edit(s: &Settings, screen: Option<&str>, k: usize, pick: &Pick) -> Option<Edit> {
    let path = wall_path(screen, k);
    let (all, key) = (s.wallpaper[k].key(), pick.key());
    let Some(id) = screen else {
        return match pick {
            Pick::None => {
                let every_screens_own_too = s.wallpaper_screens.iter().filter(|(_, o)| o[k].is_some()).map(|(id, _)| Edit::Remove(wall_path(Some(id), k)));
                (!all.is_empty()).then_some(Edit::Remove(path)).into_iter().chain(every_screens_own_too).reduce(|a, b| Edit::Pair(Box::new(a), Box::new(b)))
            }
            _ => (key != all).then(|| Edit::At(path, as_the_file_holds_it(pick))),
        };
    };
    let own = s.wallpaper_screens.get(id).and_then(|a| a[k].as_ref().map(Pick::key));
    match own {
        _ if key == all => own.is_some().then_some(Edit::Remove(path)),
        Some(o) if o == key => None,
        _ => Some(Edit::At(path, as_the_file_holds_it(pick))),
    }
}

pub(crate) fn wall_tick(s: &Settings, screen: Option<&str>, k: usize, file: &str) -> Option<Edit> {
    let mut names = match wall_state_and_value(s, screen, k).1 {
        Pick::Picture(f) => vec![f],
        Pick::Set(v) => v,
        Pick::None | Pick::Folder(_) => vec![],
    };
    match names.iter().position(|n| n == file) {
        Some(i) => {
            names.remove(i);
        }
        None => names.push(file.to_string()),
    }
    names.sort_by(|a, b| settings::parse::name_order(a, b));
    let pick = match names.len() {
        0 => Pick::None,
        1 => Pick::Picture(names.remove(0)),
        _ => Pick::Set(names),
    };
    wall_edit(s, screen, k, &pick)
}

pub(crate) fn wall_interval_edit(s: &Settings, k: usize, up: bool) -> Option<Edit> {
    let v = s.interval_for(k) as i64;
    let n = ladder_step(SLIDESHOW_MINUTES_LADDER, v, up);
    let path = vec!["wallpaper".to_string(), "intervals".to_string(), format!("ws{}", k + 1)];
    match n {
        n if n == v => None,
        n if n == s.wallpaper_interval as i64 => s.wallpaper_intervals[k].is_some().then_some(Edit::Remove(path)),
        n => Some(Edit::At(path, n.into())),
    }
}

fn is_main_display_at_0_0(p: &&crate::ws::views::Present) -> bool {
    p.full.left <= 0 && p.full.top <= 0 && p.full.right > 0 && p.full.bottom > 0
}

fn preview_screen_rect(v: &crate::ws::views::View, screen: Option<&str>) -> Option<RECT> {
    screen.and_then(|id| v.present.iter().find(|p| p.id == id)).or_else(|| v.present.iter().find(is_main_display_at_0_0)).or_else(|| v.present.first()).map(|p| p.full)
}

fn screen_whose_slideshow_the_preview_shows(v: &crate::ws::views::View, screen: Option<&str>) -> Option<String> {
    match screen {
        Some(id) => v.present.iter().find(|p| p.id == id).map(|p| p.id.clone()),
        None => v.present.iter().find(is_main_display_at_0_0).or_else(|| v.present.first()).map(|p| p.id.clone()),
    }
}

fn preview_size_dip(rect: Option<RECT>) -> (f32, f32) {
    let aspect = rect.map_or(PREVIEW_ASPECT, |r| (r.right - r.left) as f32 / (r.bottom - r.top).max(1) as f32);
    if aspect >= PREVIEW_ASPECT { (PREVIEW_W, (PREVIEW_W / aspect).round()) } else { ((PREVIEW_H * aspect).round(), PREVIEW_H) }
}

fn preview_size_px_to_decode(rect: Option<RECT>, scale: f32) -> (i32, i32) {
    let (w, h) = preview_size_dip(rect);
    ((w * scale).round() as i32, (h * scale).round() as i32)
}

fn menu_list_places_with_the_slideshows_heading(pictures: usize, folders: usize) -> usize {
    pictures + folders + usize::from(folders > 0)
}

fn menu_line_as_list_place(line: usize, pictures: usize, folders: usize) -> usize {
    if line > pictures && folders > 0 { line + 1 } else { line }
}

fn menu_places_in_view(vh: f32, n: usize) -> usize {
    (((vh - 200.0) / 28.0).floor().max(3.0) as usize).min(MENU_PICTURES_AT_MOST).min(n)
}

fn first_place_keeping_line_in_view(top: usize, line: usize, n: usize, rows: usize) -> usize {
    let top = match line {
        l if l == 0 || l > n => top,
        l if l - 1 < top => l - 1,
        l if l > top + rows => l - rows,
        _ => top,
    };
    top.min(n.saturating_sub(rows))
}

pub(in crate::settings_page) fn pictures_in_the_wallpapers_folder() -> Vec<String> {
    names_in_slideshow_order(&crate::ws::store::data_dir().join("wallpapers"), true, settings::parse::is_picture_name)
}

pub(in crate::settings_page) fn slideshow_folders_and_counts() -> Vec<(String, usize)> {
    let dir = crate::ws::store::data_dir().join("wallpapers");
    names_in_slideshow_order(&dir, false, settings::parse::is_folder_name)
        .into_iter()
        .map(|f| {
            let n = pictures_in_slideshow_folder(&f);
            (f, n)
        })
        .collect()
}

pub(in crate::settings_page) fn pictures_in_slideshow_folder(name: &str) -> usize {
    names_in_slideshow_order(&crate::ws::store::data_dir().join("wallpapers").join(name), true, settings::parse::is_picture_name).len()
}

fn names_in_slideshow_order(dir: &std::path::Path, files: bool, keep: fn(&str) -> bool) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| if files { t.is_file() } else { t.is_dir() }))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| keep(n))
        .collect();
    names.sort_by(|a, b| settings::parse::name_order(a, b));
    names
}

pub(in crate::settings_page) fn previews_wanted(w: &Win, s: &Settings) -> Option<(RECT, (i32, i32), Vec<String>)> {
    let screen = wall_screen(w, s);
    let rect = preview_screen_rect(&w.pics.view, screen.as_deref())?;
    let mut files: Vec<String> = (0..wall_ws_count(s, screen.as_deref())).filter_map(|k| picture_row_shows(w, s, screen.as_deref(), k)).filter(|f| !f.is_empty()).collect();
    files.sort();
    files.dedup();
    Some((rect, preview_size_px_to_decode(Some(rect), w.scale), files))
}

fn picture_row_shows(w: &Win, s: &Settings, screen: Option<&str>, k: usize) -> Option<String> {
    let pick = wall_state_and_value(s, screen, k).1;
    let showing_now_if_that_screen_runs_this_slideshow = || {
        let id = screen_whose_slideshow_the_preview_shows(&w.pics.view, screen)?;
        (wall_state_and_value(s, Some(&id), k).1 == pick).then(|| w.pics.wall_now.get(&(id, k)).cloned())?
    };
    match pick {
        Pick::None => Some(String::new()),
        Pick::Picture(f) => Some(f),
        Pick::Folder(_) => showing_now_if_that_screen_runs_this_slideshow(),
        Pick::Set(ref v) => showing_now_if_that_screen_runs_this_slideshow().or_else(|| v.first().cloned()),
    }
}

impl Ctx<'_, '_> {
    pub(super) fn wallpaper(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let (list, i) = wall_chosen(self.w);
        let two = wall_two(self.w, self.s);
        self.out.card_tops.push((Card::Wallpaper, y - self.column_top));
        self.header(y, "Wallpaper", None, "");
        if two {
            let who = if i == 0 { "all screens".to_string() } else { list[i].name.clone() };
            let rw = self.cx.c.width("For ", F::Small) + self.cx.c.width(&who, F::SmallBold);
            self.cx.c.para(COLUMN_X + self.column_w - 16.0 - rw, y + 11.0, rw + 1.0, 16.0, &[("For ", F::Small, b.tx2), (&who, F::SmallBold, b.tx)]);
        }
        let mut h = 38.0;
        if self.w.pics.wall_cant_draw {
            h += self.cant_draw_behind_the_icons_note(y + h);
            self.sep(y + h);
        }
        if two {
            h += self.wall_chooser_row(y + h, &list, i);
        }
        let screen = wall_screen(self.w, self.s);
        let n = wall_ws_count(self.s, screen.as_deref());
        let menus_line_up_past_a_slideshows_time = (0..n).any(|k| matches!(wall_state_and_value(self.s, screen.as_deref(), k).1, Pick::Folder(_) | Pick::Set(_)));
        for k in 0..n {
            if k > 0 || two || self.w.pics.wall_cant_draw {
                self.sep(y + h);
            }
            h += self.wall_row(y + h, k, menus_line_up_past_a_slideshows_time);
        }
        for key in ["wallpaper.fit", "wallpaper.dim", "wallpaper.transition", "wallpaper.interval", "wallpaper.shuffle"] {
            self.sep(y + h);
            h += self.setting(key, y + h);
        }
        h
    }

    fn cant_draw_behind_the_icons_note(&mut self, top: f32) -> f32 {
        let n = NoteSpec {
            tone: Tone::Warn,
            icon: I_WARN,
            title: "des-k can't draw behind your desktop icons right now.".into(),
            lines: vec![t("Every screen shows your Windows wallpaper. des-k keeps trying every 5 seconds and right after explorer restarts; your choices below stay as they are.")],
            buttons: vec![],
            group: IN_COLUMN,
        };
        12.0 + self.cx.note_body(COLUMN_X + 16.0, top + 12.0, self.column_w - 32.0, &n) + 12.0
    }

    fn wall_chooser_row(&mut self, y: f32, list: &[NameChoice], i: usize) -> f32 {
        let cap = match &list[i].id {
            None => "Pictures every screen shows, unless it has its own. They come from des-k's wallpapers folder; each row's menu opens it.".to_string(),
            Some(id) => {
                let own = self.s.wallpaper_screens.get(id);
                match (0..self.s.count_for(id)).filter(|&k| own.is_some_and(|o| o[k].is_some())).count() {
                    0 => "Every row follows all screens.".to_string(),
                    1 => "1 workspace differs on this screen. Other rows follow all screens.".to_string(),
                    n => format!("{n} workspaces differ on this screen. Other rows follow all screens."),
                }
            }
        };
        let name = list[i].name.clone();
        self.cx.say(Ctl::WallScreens, UIA_ComboBoxControlTypeId, "Screen", &cap, false, (None, Some(name.clone())));
        self.row(y, "Screen", &[t(cap)], (WALL_MENU_BUTTON_W, 32.0), |c, x, y| c.screen_picker(Ctl::WallScreens, x, y, WALL_MENU_BUTTON_W, &name), None)
    }

    fn wall_row(&mut self, y: f32, k: usize, keeps_time_space: bool) -> f32 {
        let screen = wall_screen(self.w, self.s);
        let (state, pick) = wall_state_and_value(self.s, screen.as_deref(), k);
        let key = pick.key();
        let name = wall_value_name(&pick);
        let problem = self.w.pics.wall_problems.iter().find(|(f, _)| !key.is_empty() && *f == key).map(|p| p.1);
        let show = matches!(pick, Pick::Folder(_) | Pick::Set(_));
        let cap = self.wall_caption(k, state, &pick, problem, &name, show);
        let (label, grey) = match state {
            WallState::FollowsAllScreens => (format!("{} · all screens", if key.is_empty() { "Windows wallpaper" } else { name.as_str() }), true),
            _ if key.is_empty() => ("Windows wallpaper".to_string(), true),
            _ => (name.clone(), false),
        };
        let mark = match pick {
            Pick::Folder(_) => Mark::Glyph(I_FOLDER),
            Pick::Set(_) => Mark::PictureSet,
            _ => Mark::Glyph(I_PIC),
        };
        let help: String = cap.iter().map(|p| match p { P::T(s) | P::Why(s) | P::Link(s, _) | P::Mono(s) | P::Warn(s) => s.as_str(), P::Icon(..) => "" }).collect();
        self.cx.say(Ctl::WallPick(k), UIA_ComboBoxControlTypeId, &format!("Workspace {} wallpaper", k + 1), help.trim(), self.cx.read_only, (None, Some(label.clone())));
        let windows_wallpaper_when_it_cant_show = if problem.is_some() { Some(String::new()) } else { picture_row_shows(self.w, self.s, screen.as_deref(), k) };
        let rect = preview_screen_rect(&self.w.pics.view, screen.as_deref());
        let chip = self.ws_chip_w(k) + 10.0;
        let cw = chip + PREVIEW_W + 10.0 + WALL_MENU_BUTTON_W + if keeps_time_space { 10.0 + WALL_TIME_PER_PICTURE_W } else { 0.0 };
        let iv = self.s.interval_for(k) as i64;
        let follows_the_interval_row = self.s.wallpaper_intervals[k].is_none();
        if show {
            self.cx.say(Ctl::Stepper(TIME_PER_PICTURE_KEYS[k]), UIA_SpinnerControlTypeId, &format!("Workspace {} time per picture", k + 1), "", self.cx.read_only, (None, Some(minutes(iv))));
        }
        let ends = (SLIDESHOW_MINUTES_LADDER[0], SLIDESHOW_MINUTES_LADDER[SLIDESHOW_MINUTES_LADDER.len() - 1]);
        self.row(y, &format!("Workspace {}", k + 1), &cap, (cw, 40.0), |c, x, y| {
            c.ws_chip(x, y + 11.0, k);
            c.wall_preview(x + chip, y, rect, windows_wallpaper_when_it_cant_show.as_deref());
            let px = x + chip + 74.0;
            c.menu_button(Ctl::WallPick(k), (px, y + 4.0, WALL_MENU_BUTTON_W), mark, &label, grey);
            if show {
                c.cx.stepper(Ctl::steps(TIME_PER_PICTURE_KEYS[k]), px + WALL_MENU_BUTTON_W + 10.0, y + 4.0, step_words(iv, MINUTES_IN_WORDS), (iv > ends.0, iv < ends.1), false, follows_the_interval_row, None);
            }
        }, None)
    }

    fn wall_caption(&self, k: usize, state: WallState, pick: &Pick, problem: Option<crate::wallpaper::Problem>, name: &str, show: bool) -> Vec<P> {
        let all_none = self.s.wallpaper[k] == Pick::None;
        let same = |ro: bool| (!ro).then(|| P::Link(" Same as all screens".into(), Ctl::WallSame(k)));
        let count = match pick {
            Pick::Set(v) => v.len(),
            Pick::Folder(f) => self.w.pics.wall_folder_counts.iter().find(|(n, _)| n == f).map_or(0, |c| c.1),
            _ => 0,
        };
        let pictures = if count == 1 { "1 picture".to_string() } else { format!("{count} pictures") };
        match (problem, state) {
            (Some(p), _) => vec![P::Warn(format!(" Can't show {name} · {}", why_it_cant_show(pick, p)))],
            (None, WallState::AllScreensRow) => {
                let mut cap = vec![];
                if show {
                    let ticked = if matches!(pick, Pick::Set(_)) { " you ticked" } else { "" };
                    let time = if self.s.wallpaper_intervals[k].is_some() { "its own time" } else { "the default time below" };
                    cap.push(t(format!("Slideshow of {pictures}{ticked}, each for {time}.")));
                }
                let present = &self.w.pics.view.present;
                let shows_nowhere_since_every_screen_has_its_own = !present.is_empty() && present.iter().all(|p| self.s.wallpaper_screens.get(&p.id).is_some_and(|o| o[k].is_some()));
                if shows_nowhere_since_every_screen_has_its_own {
                    cap.push(P::Why(format!("{}Not in use: ", if cap.is_empty() { "" } else { " " })));
                    cap.push(t(if present.len() == 1 { "your only screen has its own." } else { "every screen you have has its own." }));
                }
                let differ = self.screens_whose_own_differs(k);
                if !differ.is_empty() {
                    cap.push(t(format!("{}{differ}", if cap.is_empty() { "" } else { " " })));
                }
                if shows_nowhere_since_every_screen_has_its_own && !self.cx.read_only {
                    cap.push(P::Link(" Use this there too".into(), Ctl::WallUse(k)));
                }
                cap
            }
            (None, WallState::FollowsAllScreens) if all_none => vec![t("Follows all screens, which has no picture for it.")],
            (None, WallState::FollowsAllScreens) if show => vec![t(format!("Follows all screens: a slideshow of {pictures}."))],
            (None, WallState::FollowsAllScreens) => vec![t("Follows all screens.")],
            (None, WallState::OwnEvenIfEqualToAllScreens) if show => [Some(t("Its own slideshow on this screen.")), same(self.cx.read_only)].into_iter().flatten().collect(),
            (None, WallState::OwnEvenIfEqualToAllScreens) => [Some(t("Its own picture on this screen.")), same(self.cx.read_only)].into_iter().flatten().collect(),
            (None, WallState::WindowsWallpaperOnThisScreen) => [Some(t("Your Windows wallpaper on this screen.")), same(self.cx.read_only)].into_iter().flatten().collect(),
        }
    }
    fn screens_whose_own_differs(&self, k: usize) -> String {
        let line: Vec<String> = self
            .s
            .wallpaper_screens
            .iter()
            .filter_map(|(id, o)| match o[k].as_ref()? {
                Pick::None => Some(format!("{}: Windows wallpaper there.", self.screen_called(id))),
                own => Some(format!("{} has its own: {}.", self.screen_called(id), wall_value_name(own))),
            })
            .collect();
        line.join(" ")
    }

    fn wall_preview(&mut self, x: f32, y: f32, rect: Option<RECT>, file_or_none_for_a_folder_tile: Option<&str>) {
        let b = self.cx.c.t.b;
        let (w, h) = preview_size_dip(rect);
        let bx = (x + (PREVIEW_W - w) / 2.0, y + (PREVIEW_H - h) / 2.0, w, h);
        let size = preview_size_px_to_decode(rect, self.w.scale);
        let Some(file) = file_or_none_for_a_folder_tile else {
            self.cx.c.fill_rr(bx, 3.0, op(b.track));
            let gw = self.cx.c.width(I_FOLDER, F::IconSmall);
            self.cx.icon(bx.0 + (w - gw) / 2.0, bx.1, h, I_FOLDER, F::IconSmall, b.tx2);
            self.draw_preview_edge(bx);
            return;
        };
        let mut drawn = false;
        match rect {
            Some(r) if !file.is_empty() => {
                if let Some(p) = crate::wallpaper::cached_ws(r, file, size) {
                    self.cx.c.picture_rr(bx, 3.0, &p);
                    let a = crate::backdrop::paint::dim_alpha(self.s.wallpaper_dim);
                    if a > 0 {
                        self.cx.c.fill_rr(bx, 3.0, ui::color::alpha(0, a as f32 / 255.0));
                    }
                    drawn = true;
                }
            }
            Some(r) => match crate::wallpaper::cached_face(r, size) {
                Some(crate::wallpaper::Face::Picture(p)) => {
                    self.cx.c.picture_rr(bx, 3.0, &p);
                    drawn = true;
                }
                Some(crate::wallpaper::Face::Color(c)) => {
                    self.cx.c.fill_rr(bx, 3.0, op(c));
                    drawn = true;
                }
                _ => {}
            },
            None => {}
        }
        if !drawn {
            self.cx.c.fill_rr(bx, 3.0, op(b.track));
        }
        self.draw_preview_edge(bx);
    }

    fn draw_preview_edge(&mut self, bx: Bx) {
        let b = self.cx.c.t.b;
        let edge = if self.cx.c.t.hc { op(b.line) } else { ui::color::alpha(b.tx, 0.18) };
        self.cx.c.stroke_rr((bx.0 + 0.5, bx.1 + 0.5, bx.2 - 1.0, bx.3 - 1.0), 3.0, 1.0, edge);
    }

    pub(in crate::settings_page) fn wall_menu(&mut self) {
        let Some((Ctl::WallPick(k), at, focus)) = self.w.chooser else { return };
        let t = self.cx.c.t;
        let b = t.b;
        let screen = wall_screen(self.w, self.s);
        let files = self.w.wall_files.clone();
        let dirs = self.w.wall_dirs.clone();
        let (n, m) = (files.len(), dirs.len());
        let total = menu_list_places_with_the_slideshows_heading(n, m);
        let (_, cur) = chooser_lines(self.w, self.s, Ctl::WallPick(k));
        let held = wall_state_and_value(self.s, screen.as_deref(), k).1;
        let ticked = |f: &str| match &held {
            Pick::Picture(p) => p == f,
            Pick::Set(v) => v.iter().any(|x| x == f),
            _ => false,
        };
        let all = self.s.wallpaper[k].key();
        let rows = menu_places_in_view(self.w.client_h, total);
        let top = self.w.wall_menu_top.min(total.saturating_sub(rows));
        let mw = at.2.max(if screen.is_some() { 320.0 } else { 300.0 });
        let empty = "No pictures yet. Put .jpg, .png, .bmp or .gif files in the folder, or a folder of them for a slideshow.";
        let foot_text = how_ticking_works(n > 0, screen.is_some() && total > 0);
        let para_h = |c: &mut Self, text: &str| c.measured(|c| c.cx.c.para(0.0, 0.0, mw - 28.0, 16.0, &[(text, F::Small, b.tx2)]));
        let slot = if total == 0 { para_h(self, empty) + 12.0 } else { rows as f32 * 28.0 };
        let foot = if foot_text.is_empty() { 0.0 } else { para_h(self, &foot_text) + 12.0 };
        let mh = 4.0 + 24.0 + 28.0 + 9.0 + slot + 9.0 + 28.0 + foot + 4.0;
        let below = at.1 + at.3 + 4.0;
        let my = if below + mh <= self.w.client_h - 8.0 { below } else { (at.1 - mh - 4.0).max(8.0) };
        let mx = at.0.min(self.w.client_w - mw - 16.0).max(SIDE_LIST_W);
        self.draw_menu_card((mx, my, mw, mh), "Picture");
        let (x, w) = (mx + 4.0, mw - 8.0);
        let all_screens_tag_on_one_screen = |name: &str| -> &'static str { if screen.is_some() && name == all { "All screens" } else { "" } };
        let mut ly = my + 28.0;
        self.wall_line(0, (x, ly, w), "Windows wallpaper", all_screens_tag_on_one_screen(""), Lead::Check(cur == Some(0)), focus == 0);
        ly += 28.0;
        self.cx.c.rule(mx + 10.0, ly + 4.0, mw - 20.0, op(b.line));
        ly += 9.0;
        if total == 0 {
            self.cx.c.para(mx + 14.0, ly + 6.0, mw - 28.0, 16.0, &[(empty, F::Small, b.tx2)]);
        } else {
            for (row, place) in (top..total).take(rows).enumerate() {
                let ry = ly + row as f32 * 28.0;
                if place < n {
                    let name = &files[place];
                    self.wall_line(place + 1, (x, ry, w), name, all_screens_tag_on_one_screen(name), Lead::Tick(ticked(name)), focus == place + 1);
                } else if place == n {
                    if n > 0 {
                        self.cx.c.rule(mx + 10.0, ry + 4.0, mw - 20.0, op(b.line));
                    }
                    self.cx.c.text(mx + 14.0, ry + 8.0, 20.0, "Slideshows", F::Small, b.tx2);
                } else {
                    let (name, count) = &dirs[place - n - 1];
                    let i = place;
                    let side = match all_screens_tag_on_one_screen(name) {
                        "" if *count == 1 => "1 picture".to_string(),
                        "" => format!("{count} pictures"),
                        tagged => tagged.to_string(),
                    };
                    self.wall_line(i, (x, ry, w), name, &side, Lead::Folder(cur == Some(i)), focus == i);
                }
            }
            if total > rows {
                self.draw_menu_scroll_thumb((mx, ly, mw, slot), rows, total, top);
            }
        }
        ly += slot;
        self.cx.c.rule(mx + 10.0, ly + 4.0, mw - 20.0, op(b.line));
        ly += 9.0;
        self.wall_line(n + m + 1, (x, ly, w), "Open folder", "", Lead::Open, focus == n + m + 1);
        ly += 28.0;
        if foot > 0.0 {
            self.cx.c.para(mx + 14.0, ly + 6.0, mw - 28.0, 16.0, &[(&foot_text, F::Small, b.tx2)]);
        }
        self.cx.hit(Ctl::ScreenItem(BETWEEN_MENU_LINES), (mx, my, mw, mh), IN_OPEN_MENU);
    }

    fn draw_menu_scroll_thumb(&mut self, (mx, ly, mw, slot): Bx, rows: usize, total: usize, top: usize) {
        let b = self.cx.c.t.b;
        let th = (slot * rows as f32 / total as f32).max(16.0);
        let ty = ly + (slot - th) * top as f32 / (total - rows) as f32;
        self.cx.c.fill_rr((mx + mw - 6.0, ty + 2.0, 3.0, th - 4.0), 1.5, op(b.tx3));
    }

    fn wall_line(&mut self, i: usize, (x, y, w): (f32, f32, f32), name: &str, side: &str, lead: Lead, focus: bool) {
        let t = self.cx.c.t;
        let b = t.b;
        let ctl = Ctl::ScreenItem(i);
        let on = matches!(lead, Lead::Check(true) | Lead::Folder(true));
        let hot = self.cx.hovered(ctl) || self.cx.hovered(Ctl::WallTick(i)) || (self.w.last_input_was_a_key && focus);
        let (fill, ink) = match () {
            _ if on && t.hc => (Some(b.hi), b.on_acc),
            _ if on => (Some(b.track), b.tx),
            _ if hot => (Some(mix(b.card, b.tx, 0.05)), b.tx),
            _ => (None, b.tx),
        };
        if let Some(f) = fill {
            self.cx.c.fill_rr((x, y, w, 28.0), 4.0, op(f));
        }
        if on {
            self.cx.icon(x + 10.0, y, 28.0, I_OK, F::IconSmall, if t.hc { b.on_acc } else { b.acc });
        }
        let mut nx = x + 30.0;
        let side_ink = if on && t.hc { b.on_acc } else { b.tx2 };
        match lead {
            Lead::Tick(ticked) => {
                self.draw_tick_box(i, x, y, ticked);
                nx = x + 34.0;
                self.cx.hit(Ctl::WallTick(i), (x, y, 30.0, 28.0), IN_OPEN_MENU);
            }
            Lead::Folder(_) => {
                self.cx.icon(nx, y, 28.0, I_FOLDER, F::IconSmall, side_ink);
                nx += 24.0;
            }
            Lead::Open => {
                self.cx.icon(nx, y, 28.0, I_FOLDER, F::IconSmall, side_ink);
                nx += 24.0;
                let ow = self.cx.c.width(I_OUT, F::IconSmall);
                self.cx.icon(x + w - 10.0 - ow, y, 28.0, I_OUT, F::IconSmall, side_ink);
            }
            Lead::Check(_) => {}
        }
        let sw = if side.is_empty() { 0.0 } else { self.cx.c.width(side, F::Small) + 10.0 };
        let shown = self.cx.c.fit(name, F::Body, x + w - nx - 6.0 - sw);
        self.cx.c.text(nx, y, 28.0, &shown, F::Body, ink);
        if !side.is_empty() {
            self.cx.c.text(x + w - sw, y, 28.0, side, F::Small, side_ink);
        }
        if self.w.last_input_was_a_key && focus {
            self.cx.c.stroke_rr((x + 1.0, y + 1.0, w - 2.0, 26.0), 4.0, 2.0, op(b.tx));
        }
        self.cx.hit(ctl, (x, y, w, 28.0), IN_OPEN_MENU);
    }

    fn draw_tick_box(&mut self, i: usize, x: f32, y: f32, ticked: bool) {
        let t = self.cx.c.t;
        let b = t.b;
        let bx = (x + 8.0, y + 6.0, 16.0, 16.0);
        if ticked {
            self.cx.c.fill_rr(bx, 3.0, op(if t.hc { b.hi } else { b.acc }));
            let iw = self.cx.c.width(I_OK, F::IconTiny);
            self.cx.icon(bx.0 + (16.0 - iw) / 2.0, y, 28.0, I_OK, F::IconTiny, b.on_acc);
        } else {
            self.cx.c.fill_rr(bx, 3.0, op(b.card));
            let edge = if self.cx.hovered(Ctl::WallTick(i)) { b.tx } else { b.tx2 };
            self.cx.c.stroke_rr((bx.0 + 0.5, bx.1 + 0.5, 15.0, 15.0), 3.0, 1.0, op(edge));
        }
    }
}

fn how_ticking_works(has_pictures: bool, on_one_screen_with_lines: bool) -> String {
    let hint = "Tick pictures for a slideshow of them. Click a name to pick just that one.";
    let follow = "Choosing All screens' picture makes this row follow all screens again.";
    match (has_pictures, on_one_screen_with_lines) {
        (true, true) => format!("{hint} {follow}"),
        (true, false) => hint.to_string(),
        (false, true) => follow.to_string(),
        (false, false) => String::new(),
    }
}

pub(in crate::settings_page) fn wall_chosen(w: &Win) -> (Vec<NameChoice>, usize) {
    let list = name_choices(&w.pics.view);
    let i = w.wall_screen.as_ref().and_then(|id| list.iter().position(|c| c.id.as_ref() == Some(id))).unwrap_or(0);
    (list, i)
}

fn wall_two(w: &Win, s: &Settings) -> bool {
    let (list, _) = wall_chosen(w);
    list.len() > 2 || list.get(1).and_then(|c| c.id.as_ref()).is_some_and(|id| s.wallpaper_screens.get(id).is_some_and(|o| o.iter().any(Option::is_some)))
}

pub(in crate::settings_page) fn wall_ws_count(s: &Settings, screen: Option<&str>) -> usize {
    screen.map_or(s.most(), |id| s.count_for(id))
}

pub(in crate::settings_page) fn wall_screen(w: &Win, s: &Settings) -> Option<String> {
    let (list, i) = wall_chosen(w);
    if wall_two(w, s) { list[i].id.clone() } else { None }
}

pub(in crate::settings_page) fn row_whose_wall_menu_is_open(w: &Win) -> Option<usize> {
    match w.chooser {
        Some((Ctl::WallPick(k), ..)) => Some(k),
        _ => None,
    }
}

pub(in crate::settings_page) fn scroll_wall_menu_to_line(w: &mut Win, line: usize, from_the_top: bool) {
    let (n, m) = (w.wall_files.len(), w.wall_dirs.len());
    let total = menu_list_places_with_the_slideshows_heading(n, m);
    let top = if from_the_top { 0 } else { w.wall_menu_top };
    w.wall_menu_top = first_place_keeping_line_in_view(top, menu_line_as_list_place(line, n, m), total, menu_places_in_view(w.client_h, total));
}

pub(in crate::settings_page) fn choose_wall(k: usize, i: usize) {
    let Some((pick_or_none_for_open_folder, screen)) = get(|w| {
        let (n, m) = (w.wall_files.len(), w.wall_dirs.len());
        let pick = match i {
            0 => Some(Pick::None),
            i if i <= n => Some(Pick::Picture(w.wall_files[i - 1].clone())),
            i if i <= n + m => Some(Pick::Folder(w.wall_dirs[i - n - 1].0.clone())),
            _ => None,
        };
        (pick, wall_screen(w, &settings::get()))
    }) else { return };
    let _ = set(|w| {
        w.chooser = None;
        w.focus = Some(Ctl::WallPick(k));
    });
    layout();
    match pick_or_none_for_open_folder {
        None => open_the_wallpapers_folder_making_it_if_missing(),
        Some(p) => {
            if let Some(edit) = wall_edit(&settings::get(), screen.as_deref(), k, &p) {
                commit(edit, &format!("Workspace {} wallpaper", k + 1));
            }
        }
    }
}

pub(in crate::settings_page) fn tick_wall(i: usize) {
    let Some(Some((k, file, screen))) = get(|w| Some((row_whose_wall_menu_is_open(w)?, w.wall_files.get(i.checked_sub(1)?)?.clone(), wall_screen(w, &settings::get())))) else { return };
    let _ = set(|w| {
        if let Some((from, at, _)) = w.chooser {
            w.chooser = Some((from, at, i));
        }
    });
    if let Some(edit) = wall_tick(&settings::get(), screen.as_deref(), k, &file) {
        commit(edit, &format!("Workspace {} wallpaper", k + 1));
    } else {
        layout();
    }
}

fn open_the_wallpapers_folder_making_it_if_missing() {
    let dir = crate::ws::store::data_dir().join("wallpapers");
    if !dir.is_dir()
        && let Err(e) = std::fs::create_dir(&dir)
    {
        warn!("settings page: the wallpapers folder was not made ({e})");
    }
    crate::tray::open(&dir);
}

pub(in crate::settings_page) fn wall_wheel(delta: f32) {
    let moved = set(|w| {
        let n = menu_list_places_with_the_slideshows_heading(w.wall_files.len(), w.wall_dirs.len());
        let rows = menu_places_in_view(w.client_h, n);
        let notches = (-delta / WHEEL_NOTCH * PICTURES_PER_NOTCH).round() as isize;
        let top = (w.wall_menu_top as isize + notches).clamp(0, n.saturating_sub(rows) as isize) as usize;
        std::mem::replace(&mut w.wall_menu_top, top) != top
    });
    if moved == Some(true) {
        layout();
    }
}

pub(in crate::settings_page) fn ask_for_untried_previews_and_paint_once_ready() {
    let s = settings::get();
    let Some((want, waiting)) = get(|w| (previews_wanted(w, &s), w.wall_still_decoding)) else { return };
    let missing = want.as_ref().is_some_and(|(r, size, files)| crate::wallpaper::cached_face(*r, *size).is_none() || files.iter().any(|f| !crate::wallpaper::tried_ws(*r, f, *size, s.wallpaper_fit)));
    if missing && let Some(want) = want {
        crate::wallpaper::check(vec![want], s.wallpaper_fit);
    }
    let _ = set(|w| w.wall_still_decoding = missing);
    if waiting {
        layout();
    }
}

#[cfg(test)]
mod tests;
