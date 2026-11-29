use super::*;
use crate::settings_page::rows::Card;

const NAME_BOX_W: f32 = 300.0;

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct NameChoice {
    pub(crate) id: Option<String>,
    pub(crate) name: String,
    pub(crate) windows_name: String,
    pub(crate) side: String,
}

pub(crate) fn name_choices(view: &crate::ws::views::View) -> Vec<NameChoice> {
    let mut out = vec![NameChoice { id: None, name: "All screens".into(), windows_name: String::new(), side: String::new() }];
    for p in &view.present {
        out.push(NameChoice { id: Some(p.id.clone()), name: p.name.clone(), windows_name: p.windows_name.clone(), side: String::new() });
    }
    for w in view.waiting.iter().filter(|w| !view.present.iter().any(|p| p.id == w.id)) {
        out.push(NameChoice { id: Some(w.id.clone()), name: w.name.clone(), windows_name: w.windows_name.clone(), side: "Not plugged in".into() });
    }
    tell_same_names_apart_by_windows_own(&mut out);
    out
}

fn tell_same_names_apart_by_windows_own(out: &mut [NameChoice]) {
    let names: Vec<String> = out.iter().map(|c| c.name.clone()).collect();
    for c in out.iter_mut().skip(1) {
        if names.iter().skip(1).filter(|n| **n == c.name).count() > 1 {
            c.side = c.windows_name.clone();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum NameRow {
    Screen,
    Ws(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum NameState {
    AllScreensRow,
    FollowsAllScreens,
    OwnNameEvenIfEqualToAllScreens,
    EmptyOnThisScreenSoOnlyTheNumberShows,
    ScreenRename,
}

pub(crate) fn state_and_saved_text(s: &Settings, screen: Option<&str>, row: NameRow) -> (NameState, String) {
    let own = screen.and_then(|id| s.names_screens.get(id));
    match (screen, row) {
        (_, NameRow::Screen) => (NameState::ScreenRename, own.and_then(|n| n.screen.clone()).unwrap_or_default()),
        (None, NameRow::Ws(i)) => (NameState::AllScreensRow, s.names[i].clone()),
        (Some(_), NameRow::Ws(i)) => match own.and_then(|n| n.ws[i].as_deref()) {
            None => (NameState::FollowsAllScreens, String::new()),
            Some("") => (NameState::EmptyOnThisScreenSoOnlyTheNumberShows, String::new()),
            Some(t) => (NameState::OwnNameEvenIfEqualToAllScreens, t.to_string()),
        },
    }
}

pub(crate) fn name_path(screen: Option<&str>, row: NameRow) -> Option<Vec<String>> {
    let key = match row {
        NameRow::Screen => "screen".to_string(),
        NameRow::Ws(i) => format!("ws{}", i + 1),
    };
    match screen {
        Some(id) => Some(vec!["names".into(), "screens".into(), id.into(), key]),
        None if row == NameRow::Screen => None,
        None => Some(vec!["names".into(), key]),
    }
}

pub(crate) fn name_edit(s: &Settings, screen: Option<&str>, row: NameRow, text: &str, pressed_enter: bool) -> Option<Edit> {
    let text = settings::parse::clean_name(text);
    let path = name_path(screen, row)?;
    let (state, saved) = state_and_saved_text(s, screen, row);
    match (state, row) {
        (NameState::FollowsAllScreens, NameRow::Ws(i)) if text.is_empty() => (pressed_enter && !s.names[i].is_empty()).then(|| Edit::At(path, "".into())),
        (NameState::EmptyOnThisScreenSoOnlyTheNumberShows, _) if text.is_empty() => None,
        _ if text.is_empty() => (!saved.is_empty()).then_some(Edit::Remove(path)),
        _ => (text != saved).then(|| Edit::At(path, text.into())),
    }
}

pub(in crate::settings_page) fn name_title(row: NameRow) -> String {
    match row {
        NameRow::Screen => "Screen name".into(),
        NameRow::Ws(i) => format!("Workspace {} name", i + 1),
    }
}

impl Ctx<'_, '_> {
    pub(super) fn names(&mut self, y: f32) -> f32 {
        let b = self.cx.c.t.b;
        let (list, i) = names_chosen(self.w);
        let two = list.len() > 2;
        self.out.card_tops.push((Card::Names, y - self.column_top));
        self.header(y, "Names", None, "");
        if two {
            let who = if i == 0 { "all screens".to_string() } else { list[i].name.clone() };
            let rw = self.cx.c.width("For ", F::Small) + self.cx.c.width(&who, F::SmallBold);
            self.cx.c.para(COLUMN_X + self.column_w - 16.0 - rw, y + 11.0, rw + 1.0, 16.0, &[("For ", F::Small, b.tx2), (&who, F::SmallBold, b.tx)]);
        }
        let mut h = 38.0;
        if two {
            h += self.names_chooser_row(y + h, &list, i);
        }
        let mut rows = if (two && i > 0) || list.len() == 2 { vec![NameRow::Screen] } else { vec![] };
        let n = if two { list[i].id.as_deref().map_or(self.s.most(), |id| self.s.count_for(id)) } else { self.s.most() };
        rows.extend((0..n).map(NameRow::Ws));
        for (k, row) in rows.into_iter().enumerate() {
            if k > 0 || two {
                self.sep(y + h);
            }
            h += self.name_row(y + h, row);
        }
        h
    }

    fn names_chooser_row(&mut self, y: f32, list: &[NameChoice], i: usize) -> f32 {
        let cap = match &list[i].id {
            None => "Names every screen shows, unless it has its own. Up to 32 characters each; most emoji count as two.".to_string(),
            Some(id) => {
                let own = self.s.names_screens.get(id);
                match (0..self.s.count_for(id)).filter(|&k| own.is_some_and(|o| o.ws[k].is_some())).count() {
                    0 => "Empty rows follow all screens.".to_string(),
                    1 => "1 workspace differs on this screen. Empty rows follow all screens.".to_string(),
                    n => format!("{n} workspaces differ on this screen. Empty rows follow all screens."),
                }
            }
        };
        let name = list[i].name.clone();
        self.cx.say(Ctl::NameScreens, UIA_ComboBoxControlTypeId, "Screen", &cap, false, (None, Some(name.clone())));
        self.row(y, "Screen", &[t(cap)], (240.0, 32.0), |c, x, y| c.screen_picker(Ctl::NameScreens, x, y, 240.0, &name), None)
    }

    fn name_row(&mut self, y: f32, row: NameRow) -> f32 {
        let look = name_look(self.w, self.s, row);
        let ctl = Ctl::Name(row);
        let focused = self.w.focus == Some(ctl) && !self.cx.read_only;
        let text = if focused { self.w.typed_name.clone().unwrap_or_else(|| look.shown_without_focus.clone()) } else { look.shown_without_focus.clone() };
        let same_as_all_link_unless_read_only = |k: usize, ro: bool| (!ro).then(|| P::Link(" Same as all screens".into(), Ctl::NameSame(k)));
        let cap: Vec<P> = match (look.state, row) {
            _ if look.unsaved => {
                let back = if look.saved.is_empty() { "Esc empties it again.".to_string() } else { format!("Esc puts back {}.", look.saved) };
                vec![P::Why("Not saved.".into()), t(format!(" Enter in the box tries again; {back}"))]
            }
            (NameState::ScreenRename, _) => vec![t("Shown everywhere des-k names this screen. Empty: Windows' name.")],
            (NameState::AllScreensRow, NameRow::Ws(k)) => self.screens_whose_own_name_differs(k),
            (NameState::FollowsAllScreens, _) if look.all_screens_name.is_empty() => vec![t("Follows all screens, which has no name for it.")],
            (NameState::FollowsAllScreens, _) => vec![t("Follows all screens.")],
            (NameState::OwnNameEvenIfEqualToAllScreens, NameRow::Ws(k)) => [Some(t("Its own name on this screen.")), same_as_all_link_unless_read_only(k, self.cx.read_only)].into_iter().flatten().collect(),
            (NameState::EmptyOnThisScreenSoOnlyTheNumberShows, NameRow::Ws(k)) => [Some(t("Only the number shows here.")), same_as_all_link_unless_read_only(k, self.cx.read_only)].into_iter().flatten().collect(),
            _ => vec![],
        };
        let note = focused.then(|| {
            let line = match (look.state, row) {
                (NameState::FollowsAllScreens, _) if !look.all_screens_name.is_empty() && text.is_empty() => "Type a name for this screen, or press Enter with the box empty: no name on this screen.".to_string(),
                (NameState::OwnNameEvenIfEqualToAllScreens, _) if text.is_empty() => {
                    let all = if look.all_screens_name.is_empty() { String::new() } else { format!(" ({})", look.all_screens_name) };
                    format!("Enter saves it empty: this row follows all screens again{all}. Esc puts back {}.", look.saved)
                }
                (NameState::AllScreensRow, NameRow::Ws(k)) if !look.saved.is_empty() && text.is_empty() => {
                    format!("Enter saves it empty: no name for workspace {} on screens that follow all screens. Esc puts back {}.", k + 1, look.saved)
                }
                _ => format!("Enter saves it; Esc puts back the saved name. Leaving the box saves it too. {} of {}.", text.encode_utf16().count(), settings::NAME_MAX),
            };
            NoteSpec { tone: Tone::Info, icon: I_INFO, title: String::new(), lines: vec![t(line)], buttons: vec![], group: IN_COLUMN }
        });
        let help: String = cap.iter().map(|p| match p { P::T(s) | P::Why(s) | P::Link(s, _) | P::Mono(s) | P::Warn(s) => s.as_str(), P::Icon(..) => "" }).collect();
        self.cx.say(ctl, UIA_EditControlTypeId, &name_title(row), help.trim(), self.cx.read_only, (None, Some(text.clone())));
        let (title, chip) = match row {
            NameRow::Screen => ("Screen name".to_string(), 0.0),
            NameRow::Ws(k) => (format!("Workspace {}", k + 1), self.ws_chip_w(k) + 10.0),
        };
        self.row(y, &title, &cap, (chip + NAME_BOX_W, 32.0), |c, x, y| {
            if let NameRow::Ws(k) = row {
                c.ws_chip(x, y + 7.0, k);
            }
            c.name_box(ctl, x + chip, y, &text, &look.hint_when_empty, focused);
        }, note.as_ref())
    }

    fn screens_whose_own_name_differs(&self, k: usize) -> Vec<P> {
        let line: Vec<String> = self
            .s
            .names_screens
            .iter()
            .filter_map(|(id, o)| match o.ws[k].as_deref()? {
                "" => Some(format!("{}: no name there.", self.screen_called(id))),
                own => Some(format!("{} has its own: {own}.", self.screen_called(id))),
            })
            .collect();
        if line.is_empty() { vec![] } else { vec![t(line.join(" "))] }
    }

    fn name_box(&mut self, ctl: Ctl, x: f32, y: f32, text: &str, hint: &str, focused: bool) {
        let b = self.cx.c.t.b;
        let bx = (x, y, NAME_BOX_W, 32.0);
        if !self.cx.read_only {
            self.cx.hit(ctl, bx, IN_COLUMN);
        }
        self.cx.field(bx, b.card, None);
        if focused {
            self.cx.c.fill_rr((x + 1.0, y + 29.0, NAME_BOX_W - 2.0, 2.0), 0.0, op(b.acc));
        }
        let room = NAME_BOX_W - 24.0;
        let shown = self.cx.c.fit(text, F::Body, room);
        if !text.is_empty() {
            self.cx.c.text(x + 12.0, y, 32.0, &shown, F::Body, if self.cx.read_only { b.tx3 } else { b.tx });
        } else if !self.cx.read_only {
            self.cx.c.text(x + 12.0, y, 32.0, &self.cx.c.fit(hint, F::Body, room), F::Body, b.hint);
        }
        if focused {
            let tw = if text.is_empty() { 0.0 } else { self.cx.c.width(&shown, F::Body) + 1.0 };
            self.cx.c.fill_rr((x + 12.0 + tw, y + 7.0, 1.0, 18.0), 0.0, op(b.tx));
        }
    }
}

pub(in crate::settings_page) fn names_chosen(w: &Win) -> (Vec<NameChoice>, usize) {
    let list = name_choices(&w.pics.view);
    let i = w.names_screen.as_ref().and_then(|id| list.iter().position(|c| c.id.as_ref() == Some(id))).unwrap_or(0);
    (list, i)
}

pub(in crate::settings_page) struct NameLook {
    pub(in crate::settings_page) writes_for_screen_or_all: Option<String>,
    state: NameState,
    saved: String,
    pub(in crate::settings_page) shown_without_focus: String,
    unsaved: bool,
    pub(in crate::settings_page) hint_when_empty: String,
    all_screens_name: String,
}

pub(in crate::settings_page) fn name_look(w: &Win, s: &Settings, row: NameRow) -> NameLook {
    let (list, i) = names_chosen(w);
    let chooser_shows = list.len() > 2;
    let screen = match row {
        _ if chooser_shows => list[i].id.clone(),
        NameRow::Screen => list.get(1).and_then(|c| c.id.clone()),
        NameRow::Ws(_) => None,
    };
    let (state, saved) = state_and_saved_text(s, screen.as_deref(), row);
    let kept = w.unsaved_names.iter().find(|u| u.0 == screen && u.1 == row).map(|u| u.2.clone());
    let all_screens_name = match row {
        NameRow::Ws(k) => s.names[k].clone(),
        NameRow::Screen => String::new(),
    };
    let hint = match state {
        NameState::AllScreensRow => "Add a name".to_string(),
        NameState::FollowsAllScreens | NameState::OwnNameEvenIfEqualToAllScreens if all_screens_name.is_empty() => "No name · all screens".to_string(),
        NameState::FollowsAllScreens | NameState::OwnNameEvenIfEqualToAllScreens => format!("{all_screens_name} · all screens"),
        NameState::EmptyOnThisScreenSoOnlyTheNumberShows => "No name on this screen".to_string(),
        NameState::ScreenRename => list.iter().find(|c| c.id == screen).map(|c| c.windows_name.clone()).unwrap_or_default(),
    };
    NameLook { writes_for_screen_or_all: screen, state, unsaved: kept.is_some(), shown_without_focus: kept.unwrap_or_else(|| saved.clone()), saved, hint_when_empty: hint, all_screens_name }
}

pub(in crate::settings_page) fn same_name(k: usize) {
    let Some(screen) = get(|w| name_look(w, &settings::get(), NameRow::Ws(k)).writes_for_screen_or_all).flatten() else { return };
    let _ = set(|w| w.unsaved_names.retain(|u| !(u.0.as_deref() == Some(screen.as_str()) && u.1 == NameRow::Ws(k))));
    if let Some(path) = name_path(Some(&screen), NameRow::Ws(k)) {
        commit(Edit::Remove(path), &name_title(NameRow::Ws(k)));
    }
}

#[cfg(test)]
mod tests;
