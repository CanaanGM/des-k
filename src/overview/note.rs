use super::*;
use crate::ws::rearrange::Refused;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Note {
    CantMove,
    CantMoveWorkspace(Refused),
    SomeStayed,
    CantCloseAdmin,
    CantClose,
    DidntClose,
}

pub(super) struct NoteWords {
    pub(super) icon: &'static str,
    pub(super) line: &'static str,
    pub(super) under: &'static str,
    pub(super) warns: bool,
}

fn note_words(icon: &'static str, line: &'static str, under: &'static str, warns: bool) -> NoteWords {
    NoteWords { icon, line, under, warns }
}

impl Note {
    pub(super) fn words(self) -> NoteWords {
        match self {
            Note::CantMove => note_words("\u{E7BA}", "Can't move this window", "It stays where it was.", true),
            Note::CantMoveWorkspace(why) => {
                let under = match why {
                    Refused::LeavesTooFew => "Its screen needs at least 2.",
                    Refused::TargetIsFull => "This screen already has 9, the most.",
                    Refused::NotSaved => "The change couldn't be saved.",
                    Refused::CantMove => "It stays where it was.",
                };
                note_words("\u{E7BA}", "Can't move this workspace", under, true)
            }
            Note::SomeStayed => note_words("\u{E7BA}", "Some windows can't move", "They stay on their screen.", true),
            Note::CantCloseAdmin => note_words("\u{E7BA}", "Can't close an admin window", "It stays open.", true),
            Note::CantClose => note_words("\u{E7BA}", "Can't close this window", "It stays open.", true),
            Note::DidntClose => note_words("\u{E946}", "A window didn't close", "It may be asking you something. Enter goes to it.", false),
        }
    }
}

pub(super) fn close_note(error: &windows::core::Error) -> Note {
    if error.code() == ERROR_ACCESS_DENIED.to_hresult() { Note::CantCloseAdmin } else { Note::CantClose }
}
