use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_F13, VK_NUMPAD5, VK_OEM_PLUS, VK_UP};

const A: u16 = b'A' as u16;
const D5: u16 = b'5' as u16;

#[test]
fn a_digit_needs_win_ctrl_or_alt_since_a_bare_or_shifted_digit_would_take_over_plain_typing() {
    assert_eq!(check(D5, WIN, Kind::Digit, &WORDS), Ok(()));
    assert_eq!(check(D5, CTRL | SHIFT, Kind::Digit, &WORDS), Ok(()));
    assert_eq!(check(D5, 0, Kind::Digit, &WORDS), Err(WORDS.digit_without_modifier));
    assert_eq!(check(D5, SHIFT, Kind::Digit, &WORDS), Err(WORDS.shift_alone_with_digit));
}

#[test]
fn any_digit_1_to_9_stands_for_the_whole_set_the_numpads_too_and_nothing_else_does() {
    assert_eq!(check(VK_NUMPAD5.0, ALT, Kind::Digit, &WORDS), Ok(()));
    assert_eq!(check(b'0' as u16, ALT, Kind::Digit, &WORDS), Err(WORDS.not_digit));
    assert_eq!(check(A, ALT, Kind::Digit, &WORDS), Err(WORDS.not_digit));
}

#[test]
fn a_pair_takes_left_or_right_with_a_modifier_since_it_is_saved_as_modifiers_over_those_arrows() {
    assert_eq!(check(VK_LEFT.0, WIN | CTRL, Kind::Arrow, &WORDS), Ok(()));
    assert_eq!(check(VK_RIGHT.0, SHIFT, Kind::Arrow, &WORDS), Ok(()));
    assert_eq!(check(VK_UP.0, WIN, Kind::Arrow, &WORDS), Err(WORDS.not_arrow));
    assert_eq!(check(VK_LEFT.0, 0, Kind::Arrow, &WORDS), Err(WORDS.arrow_mods));
}

#[test]
fn a_combo_is_a_key_settings_toml_can_name_with_a_modifier_so_it_never_swallows_plain_typing() {
    assert_eq!(check(A, WIN, Kind::Combo, &WORDS), Ok(()));
    assert_eq!(check(VK_F13.0, SHIFT, Kind::Combo, &WORDS), Ok(()));
    assert_eq!(check(VK_OEM_PLUS.0, CTRL, Kind::Combo, &WORDS), Err(WORDS.not_savable));
    assert_eq!(check(A, 0, Kind::Combo, &WORDS), Err(WORDS.no_mods));
}

#[test]
fn a_refusal_comes_in_the_screens_own_words_since_the_rule_is_shared_and_the_wording_is_not() {
    let mine = Words { no_mods: ("mine", "my line"), ..WORDS };
    assert_eq!(check(A, 0, Kind::Combo, &mine), Err(("mine", "my line")));
    assert_eq!(check(D5, 0, Kind::Digit, &mine), Err(WORDS.digit_without_modifier));
}
