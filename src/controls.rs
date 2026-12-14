pub(crate) mod record;
pub(crate) mod widgets;

use crate::ui::canvas::{Bx, Canvas};
use crate::uia::Node;
use windows::Win32::UI::Accessibility::UIA_CONTROLTYPE_ID;

pub(crate) trait Id: Copy + PartialEq {
    fn writes_settings(self) -> bool;
}

#[derive(Clone, Copy)]
pub(crate) struct Hit<C, E> {
    pub(crate) ctl: C,
    pub(crate) at: Bx,
    pub(crate) group: E,
}

pub(crate) struct Ctx<'a, 'f, C, E> {
    pub(crate) c: &'a mut Canvas<'f>,
    pub(crate) hits: Vec<Hit<C, E>>,
    pub(crate) narrator_reads: Vec<(C, Node)>,
    pub(crate) read_only: bool,
    pub(crate) focus: Option<C>,
    pub(crate) hover: Option<C>,
    pub(crate) last_input_was_a_key: bool,
    pub(crate) group: E,
    pub(crate) style: Style,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Style {
    Settings,
    FirstRun,
}

pub(crate) struct MeasuringFrom {
    was_drawing: bool,
    hits: usize,
    narrator_reads: usize,
}

impl<C: Id, E: Copy> Ctx<'_, '_, C, E> {
    pub(crate) fn hit(&mut self, ctl: C, at: Bx, group: E) {
        self.hits.push(Hit { ctl, at, group });
    }

    pub(crate) fn say(&mut self, ctl: C, role: UIA_CONTROLTYPE_ID, name: &str, help: &str, greyed: bool, state: (Option<bool>, Option<String>)) {
        if self.narrator_reads.iter().any(|(c, _)| *c == ctl) {
            return;
        }
        let node = Node { role, name: name.to_string(), help: help.to_string(), greyed, focusable: true, toggled: state.0, value: state.1, ..Node::default() };
        self.narrator_reads.push((ctl, node));
    }

    pub(crate) fn focused(&self, ctl: C) -> bool {
        self.last_input_was_a_key && self.focus == Some(ctl)
    }

    pub(crate) fn hovered(&self, ctl: C) -> bool {
        self.hover == Some(ctl)
    }

    pub(crate) fn start_measuring(&mut self) -> MeasuringFrom {
        let was_drawing = std::mem::replace(&mut self.c.draw, false);
        MeasuringFrom { was_drawing, hits: self.hits.len(), narrator_reads: self.narrator_reads.len() }
    }

    pub(crate) fn stop_measuring(&mut self, from: MeasuringFrom) {
        self.hits.truncate(from.hits);
        self.narrator_reads.truncate(from.narrator_reads);
        self.c.draw = from.was_drawing;
    }

    pub(crate) fn measured(&mut self, f: impl FnOnce(&mut Self) -> f32) -> f32 {
        let from = self.start_measuring();
        let h = f(self);
        self.stop_measuring(from);
        h
    }
}

pub(crate) enum P<C> {
    T(String),
    Why(String),
    Link(String, C),
    Mono(String),
    Warn(String),
    Icon(&'static str, u32),
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Tone {
    Info,
    Warn,
    Good,
    Rec,
}

pub(crate) struct NoteSpec<C, E> {
    pub(crate) tone: Tone,
    pub(crate) icon: &'static str,
    pub(crate) title: String,
    pub(crate) lines: Vec<P<C>>,
    pub(crate) buttons: Vec<(C, &'static str)>,
    pub(crate) group: E,
}

pub(crate) trait Screen<'a, 'f: 'a>: Sized {
    type C: Id;
    type E: Copy;

    fn cx(&mut self) -> &mut Ctx<'a, 'f, Self::C, Self::E>;

    fn column(&self) -> (f32, f32);

    fn measured(&mut self, f: impl FnOnce(&mut Self) -> f32) -> f32;
}
