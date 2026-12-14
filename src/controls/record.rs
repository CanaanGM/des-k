use crate::settings::{self, ALT, CTRL, SHIFT, WIN};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_NUMPAD1, VK_NUMPAD9, VK_RIGHT};

pub(crate) fn start(window: Option<HWND>) {
    if let Some(h) = window {
        crate::keys::record(h, true);
    }
}

pub(crate) fn stop(window: Option<HWND>) {
    if let Some(h) = window {
        crate::keys::record(h, false);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Digit,
    Arrow,
    Combo,
}

pub(crate) type Refusal = (&'static str, &'static str);

pub(crate) struct Words {
    pub(crate) not_digit: Refusal,
    pub(crate) shift_alone_with_digit: Refusal,
    pub(crate) digit_without_modifier: Refusal,
    pub(crate) not_arrow: Refusal,
    pub(crate) arrow_mods: Refusal,
    pub(crate) not_savable: Refusal,
    pub(crate) no_mods: Refusal,
}

pub(crate) const WORDS: Words = Words {
    not_digit: ("Press a digit 1 to 9", "Hold the keys, then press any digit. Still recording; Esc alone cancels."),
    shift_alone_with_digit: ("Shift alone can't be used", "Hold Win, Ctrl or Alt with the digit. Still recording."),
    digit_without_modifier: ("A digit needs Win, Ctrl or Alt", "Hold Win, Ctrl or Alt with the digit. Still recording."),
    not_arrow: ("Press ← or →", "Hold the keys, then press either arrow. Still recording; Esc alone cancels."),
    arrow_mods: ("A key needs Win, Ctrl, Alt or Shift", "Hold one of them with the arrow. Still recording; Esc alone cancels."),
    not_savable: ("This key can't be saved", "Use a letter, a digit, F1 to F24, an arrow, or Home, End, Page Up, Page Down, Insert, Delete, Space, Enter, Tab, or Esc with a modifier. Still recording."),
    no_mods: ("A key needs Win, Ctrl, Alt or Shift", "Hold one of them with the key. Still recording; Esc alone cancels."),
};

pub(crate) fn check(vk: u16, mods: u8, kind: Kind, words: &Words) -> Result<(), Refusal> {
    match kind {
        Kind::Digit => {
            let digit = (b'1' as u16..=b'9' as u16).contains(&vk) || (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&vk);
            if !digit {
                return Err(words.not_digit);
            }
            if mods & (WIN | CTRL | ALT) == 0 {
                return Err(if mods == SHIFT { words.shift_alone_with_digit } else { words.digit_without_modifier });
            }
        }
        Kind::Arrow => {
            if vk != VK_LEFT.0 && vk != VK_RIGHT.0 {
                return Err(words.not_arrow);
            }
            if mods == 0 {
                return Err(words.arrow_mods);
            }
        }
        Kind::Combo => {
            if !settings::savable(vk) {
                return Err(words.not_savable);
            }
            if mods == 0 {
                return Err(words.no_mods);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
