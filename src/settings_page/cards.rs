pub(super) mod apps;
pub(super) mod attention;
pub(super) mod colors;
pub(super) mod indicator;
mod motion;
pub(super) mod names;
mod overview;
pub(super) mod place;
mod restore;
pub(super) mod screens;
mod shortcuts;
mod side;
mod touchpad;
pub(super) mod wallpaper;
pub(super) mod workspaces;

use super::*;
use super::rows::{Kind, MINUTES_IN_WORDS, Section, Why, log_combo_in_words, find_row, fix_line, is_digits, minutes, shortcut, plain_title, section_of_problem_key, shown, its_row_shows_it, title_of, unused, value};

const ONLY_CHANGED_SINCE_THE_PAGE_SHOWS_THEM: [(&str, &str); 5] = [
    ("gestures", "Gestures: changed"),
    ("names", "Workspace names: changed"),
    ("wallpaper", "Wallpapers: changed"),
    ("apps", "App rules: changed"),
    ("workspaces_per_screen", "Workspaces per screen: changed"),
];

pub(super) fn hand_edit_line(key: &str, was: &str, now: &str) -> String {
    if let Some((_, line)) = ONLY_CHANGED_SINCE_THE_PAGE_SHOWS_THEM.iter().find(|(k, _)| *k == key) {
        return (*line).into();
    }
    if let Some(n) = key.strip_prefix("wallpaper.intervals.ws") {
        let minutes_or_as_written = |v: &str| v.parse().map_or(v.to_string(), minutes);
        return format!("Workspace {n} time per picture: {} → {}", minutes_or_as_written(was), minutes_or_as_written(now));
    }
    let name = title_of(key).unwrap_or(key);
    let words = |v: &str| -> String {
        if let Some(r) = find_row(key) {
            return match r.kind {
                Kind::Toggle | Kind::Pair(..) => shown(r, (v == "true") as i64),
                Kind::Choice(list) => list.iter().find(|(w, _)| *w == v).map_or(v.to_string(), |(_, l)| l.to_string()),
                Kind::Step { .. } | Kind::Ladder(_) => v.parse().map_or(v.to_string(), |n| shown(r, n)),
            };
        }
        if is_digits(key) {
            return if v.contains('+') || ["Win", "Ctrl", "Alt", "Shift"].contains(&v) { log_combo_in_words(v, true) } else { "no key".into() };
        }
        let list = v.trim_start_matches('[').trim_end_matches(']');
        let keys: Vec<String> = list.split(", ").filter(|k| !k.is_empty()).map(|k| log_combo_in_words(k, false)).collect();
        if keys.is_empty() { "no key".into() } else { keys.join(" or ") }
    };
    let (a, b) = (words(was), words(now));
    match find_row(key).map(|r| r.kind) {
        Some(Kind::Step { unit, .. }) if !unit.is_empty() => format!("{name}: {} → {b}", a.trim_end_matches(unit).trim_end()),
        _ => format!("{name}: {a} → {b}"),
    }
}

impl Ctx<'_, '_> {
    fn default_and_reset(&self, key: &'static str, bad: bool) -> Vec<P> {
        let Some(r) = find_row(key) else { return vec![] };
        let (v, d) = (value(self.s, key), value(&DEFAULTS, key));
        if v == d && !bad {
            return vec![];
        }
        vec![t(format!(" Default: {}.", shown(r, d))), P::Link(" Reset".into(), Ctl::Reset(key))]
    }

    fn problem_note(&self, key: &str) -> Option<NoteSpec> {
        let problems = settings::store::problems();
        let p = problems.iter().find(|p| p.key == key)?;
        let mut lines = vec![P::Mono(p.message.clone())];
        if find_row(key).is_some() {
            lines.push(t(format!(" {}", fix_line(key, self.s))));
        }
        Some(NoteSpec { tone: Tone::Warn, icon: I_WARN, title: plain_title(p, self.s), lines, buttons: vec![], group: IN_COLUMN })
    }

    fn setting(&mut self, key: &'static str, y: f32) -> f32 {
        let Some(r) = find_row(key) else { return 0.0 };
        let v = value(self.s, key);
        let why = unused(self.s, key);
        let na = !why.is_empty();
        let note = self.problem_note(key);
        let mut cap: Vec<P> = vec![];
        let base = match key {
            "indicator.style" if v == 0 && self.s.indicator_screen_name => "The number and a bar per workspace, with its name and, with two or more screens, the screen's name.",
            "indicator.style" if v == 0 => "The number and a bar per workspace, with its name.",
            "indicator.style" => "A dot per workspace, the current one wide.",
            "copilot_as_right_ctrl" if v != 0 => "So Win Ctrl keys work with it. Taken from Windows, where it opens Copilot, or what you set.",
            "copilot_as_right_ctrl" => "Windows keeps it (Copilot, or what you set). Win Ctrl keys need the left Ctrl.",
            "wallpaper.interval" if self.s.fastest => "How long each slideshow picture shows, unless its workspace has its own time. A slideshow moves only while you can see it. Same on every screen.",
            _ => r.cap,
        };
        if !base.is_empty() {
            cap.push(t(base));
        }
        let reasons: Vec<&Why> = why.iter().filter(|w| **w != Why::IndicatorOff).collect();
        if !reasons.is_empty() {
            cap.push(P::Why(" Not in use: ".into()));
            for (i, w) in reasons.iter().enumerate() {
                if i > 0 {
                    cap.push(P::Why(", and ".into()));
                }
                match w {
                    Why::AnimationNone => cap.push(P::Why("Overview animation is None".into())),
                    Why::Skip => {
                        cap.push(P::Link("Skip animations".into(), Ctl::Link(Link::Skip)));
                        cap.push(P::Why(" is on".into()));
                    }
                    Why::Dots => cap.push(P::Why("the dots show no names".into())),
                    Why::IndicatorOff => {}
                }
            }
            cap.push(P::Why(".".into()));
        }
        cap.extend(self.default_and_reset(key, note.is_some()));
        let help: String = cap.iter().map(|p| match p { P::T(s) | P::Why(s) | P::Link(s, _) | P::Mono(s) | P::Warn(s) => s.as_str(), P::Icon(..) => "" }).collect::<String>().trim().to_string();
        let ro = self.cx.read_only;
        match r.kind {
            Kind::Toggle => {
                let size = (self.cx.switch_w(v != 0), 20.0);
                self.cx.say(Ctl::Toggle(key), UIA_ButtonControlTypeId, r.title, &help, ro || na, (Some(v != 0), None));
                self.row(y, r.title, &cap, size, |c, x, y| c.cx.switch(Ctl::Toggle(key), x, y, v != 0, na, None), note.as_ref())
            }
            Kind::Pair(on, off) => {
                let size = (self.cx.seg_w(&[on, off]), 28.0);
                self.cx.say(Ctl::Pick(key), UIA_ComboBoxControlTypeId, r.title, &help, ro, (None, Some(shown(r, v))));
                let sel = Some(if v != 0 { 0 } else { 1 });
                self.row(y, r.title, &cap, size, |c, x, y| c.cx.seg(x, y, &[on, off], sel, false, |i| Ctl::Choice(key, i), Ctl::Pick(key), None), note.as_ref())
            }
            Kind::Choice(words) => {
                let labels: Vec<&str> = words.iter().map(|(_, l)| *l).collect();
                let size = (self.cx.seg_w(&labels), 28.0);
                self.cx.say(Ctl::Pick(key), UIA_ComboBoxControlTypeId, r.title, &help, ro || na, (None, Some(shown(r, v))));
                self.row(y, r.title, &cap, size, |c, x, y| c.cx.seg(x, y, &labels, Some(v as usize), na, |i| Ctl::Choice(key, i), Ctl::Pick(key), None), note.as_ref())
            }
            Kind::Step { lo, hi, unit, .. } => {
                let text = shown(r, v);
                let size = (self.cx.stepper_w(&text), 32.0);
                let spoken = match unit {
                    "%" if v == 0 => "Off".to_string(),
                    "%" => format!("{v} percent"),
                    _ => format!("{v} {}", if unit == "ms" { "milliseconds" } else if unit == "min" { "minutes" } else if unit == "mm" { "millimetres" } else { "" }).trim().to_string(),
                };
                self.cx.say(Ctl::Stepper(key), UIA_SpinnerControlTypeId, r.title, &help, ro || na, (None, Some(spoken)));
                self.row(y, r.title, &cap, size, |c, x, y| c.cx.stepper(Ctl::steps(key), x, y, step_words(v, unit), (v > lo, v < hi), na, false, None), note.as_ref())
            }
            Kind::Ladder(ladder) => {
                let text = shown(r, v);
                let size = (self.cx.stepper_w(&text), 32.0);
                self.cx.say(Ctl::Stepper(key), UIA_SpinnerControlTypeId, r.title, &help, ro || na, (None, Some(text)));
                let (lo, hi) = (ladder[0], ladder[ladder.len() - 1]);
                self.row(y, r.title, &cap, size, |c, x, y| c.cx.stepper(Ctl::steps(key), x, y, step_words(v, MINUTES_IN_WORDS), (v > lo, v < hi), na, false, None), note.as_ref())
            }
        }
    }

    pub(super) fn heading(&mut self, sec: Option<Section>, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        self.out.section_tops.push((sec, y - self.column_top));
        let name = sec.map_or("Notes", Section::name);
        self.cx.c.text(COLUMN_X, y, 28.0, name, F::Title, b.tx);
        if sec == Some(Section::Restore) {
            self.cx.chip(COLUMN_X + self.cx.c.width(name, F::Title) + 12.0, y + 2.0, "\u{E777}", "Applies from des-k's next start");
        }
        let line = sec.map_or("Lines in settings.toml that des-k skips. Fix them in the file; each note goes once its line is fixed.", Section::line);
        let a_click_opens_the_picker = self.clicks_open_the_color_picker() && !self.w.pics.screens.is_empty();
        let more = match sec {
            Some(Section::Workspaces) if a_click_opens_the_picker => " Click a tile to change its color.",
            Some(Section::Overview) if a_click_opens_the_picker => " Click a workspace in the picture to change its color.",
            _ => "",
        };
        let line = format!("{line}{more}");
        let h = 30.0 + self.cx.c.para(COLUMN_X, y + 30.0, self.column_w, 20.0, &[(&line, F::Body, b.tx2)]);
        h + 12.0
    }

    fn problems_no_row_owns(&mut self, sec: Section, y: f32) -> f32 {
        let mut h = 0.0;
        let a_row_owns = |k: &str| find_row(k).is_some() || shortcut(k).is_some() || k == "workspaces" || its_row_shows_it(k);
        let problems = settings::store::problems();
        let list: Vec<&Problem> = problems.iter().filter(|p| section_of_problem_key(&p.key) == Some(sec) && !a_row_owns(&p.key)).collect();
        for p in list {
            let fix = match sec {
                Section::Shortcuts => "Set a key for it below to fix the file. ",
                _ => "",
            };
            let n = NoteSpec { tone: Tone::Warn, icon: I_WARN, title: plain_title(p, self.s), lines: vec![t(fix), P::Mono(p.message.clone())], buttons: vec![], group: IN_COLUMN };
            h += self.cx.note(COLUMN_X, y + h, self.column_w, &n) + 12.0;
        }
        h
    }

    pub(super) fn section(&mut self, sec: Section, y: f32) -> f32 {
        let mut h = self.heading(Some(sec), y);
        h += self.problems_no_row_owns(sec, y + h);
        h += match sec {
            Section::Workspaces => {
                let first = self.card(y + h, |c, y| c.workspaces(y)) + 12.0;
                let second = self.card(y + h + first, |c, y| c.names(y)) + 12.0;
                first + second + self.card(y + h + first + second, |c, y| c.wallpaper(y))
            }
            Section::Apps => {
                let first = self.card(y + h, |c, y| c.app_add(y)) + 12.0;
                first + self.card(y + h + first, |c, y| c.app_rules(y))
            }
            Section::Shortcuts => self.shortcuts(y + h),
            Section::Restore => self.card(y + h, |c, y| c.restore(y)),
            Section::Indicator => {
                let first = self.card(y + h, |c, y| c.indicator(y)) + 12.0;
                first + self.card(y + h + first, |c, y| c.where_it_shows(y))
            }
            Section::Attention => self.card(y + h, |c, y| c.attention(y)),
            Section::Colors => self.colors(y + h),
            Section::Overview => self.card(y + h, |c, y| {
                let mut h = c.overview_art(y);
                for (i, key) in ["overview.labels", "overview.animation", "overview.fade_ms", "overview.live"].into_iter().enumerate() {
                    if i > 0 {
                        c.sep(y + h);
                    }
                    h += c.setting(key, y + h);
                }
                h
            }),
            Section::Motion => self.card(y + h, |c, y| {
                let h = c.motion(y);
                c.sep(y + h);
                h + c.setting("fastest", y + h)
            }),
            Section::Touchpad => self.touchpad(y + h),
        };
        h
    }

    pub(super) fn banners(&mut self) -> f32 {
        let mut list: Vec<NoteSpec> = vec![];
        if let Some(why) = settings::store::parse_error() {
            list.push(NoteSpec {
                tone: Tone::Warn,
                icon: I_WARN,
                title: "settings.toml can't be read, so nothing here can change".into(),
                lines: vec![t("des-k uses the settings it read before (at start, its defaults); they're shown here. Fix the file and this page works again. "), P::Mono(why)],
                buttons: vec![(Ctl::Open, "Open settings.toml")],
                group: IN_BANNERS,
            });
        }
        if let Some((what, why)) = &self.w.failed_save {
            list.push(NoteSpec {
                tone: Tone::Warn,
                icon: I_WARN,
                title: format!("Couldn't save “{what}”"),
                lines: vec![t("Your change isn't saved or in use. Close settings.toml in any program that has it open, then change this again. Windows said: "), P::Mono(why.clone())],
                buttons: vec![(Ctl::Dismiss, "Dismiss")],
                group: IN_BANNERS,
            });
        }
        if let Some((time, lines)) = &self.w.hand_edit_banner {
            list.push(NoteSpec {
                tone: Tone::Info,
                icon: I_INFO,
                title: format!("settings.toml changed at {time} and is in use"),
                lines: vec![t(if lines.is_empty() { "Nothing des-k shows here changed.".to_string() } else { lines.join(". ") + "." })],
                buttons: vec![(Ctl::DismissEdit, "Dismiss")],
                group: IN_BANNERS,
            });
        }
        if list.is_empty() {
            return 0.0;
        }
        let b = self.cx.c.t.b;
        let total = 12.0 + self.measured(|c| list.iter().map(|n| c.cx.note(COLUMN_X, 0.0, c.column_w, n) + 8.0).sum::<f32>()) - 8.0 + 12.0;
        self.cx.c.fill_rr((SIDE_LIST_W, 0.0, self.w.client_w - SIDE_LIST_W, total), 0.0, op(b.bg));
        let mut y = 12.0;
        for n in &list {
            y += self.cx.note(COLUMN_X, y, self.column_w, n) + 8.0;
        }
        total
    }
}

pub(super) type NoteSpec = crate::controls::NoteSpec<Ctl, u8>;

#[cfg(test)]
mod tests;
