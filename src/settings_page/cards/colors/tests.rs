use super::*;
use crate::settings_page::tests::edit_in_words;

#[test]
fn a_default_color_takes_its_key_out_so_the_file_holds_only_colors_that_differ_and_the_workspace_follows_des_ks_palette_again() {
    assert_eq!(edit_in_words(Some(color_edit("colors.ws2", 0xDDB43C))), "remove colors.ws2");
    assert_eq!(edit_in_words(Some(color_edit("colors.ws2", 0xDDB43D))), "at colors.ws2 = \"#DDB43D\"");
    assert_eq!(edit_in_words(Some(color_edit(ACCENT, 0xE0457B))), "at colors.accent = \"#E0457B\"");
}

#[test]
fn paste_takes_exactly_six_hex_digits_after_trimming_spaces_and_a_leading_hash_so_a_stray_paste_never_saves_half_a_color() {
    assert_eq!(pasted(" #2e8b57 "), Some("2E8B57".into()));
    assert_eq!(pasted("2E8B57"), Some("2E8B57".into()));
    assert_eq!(pasted("#2E8B5"), None);
    assert_eq!(pasted("#2E8B577"), None);
    assert_eq!(pasted("seagreen"), None);
    assert_eq!(hex_color("2E8B57"), Some(0x2E8B57));
    assert_eq!(hex_color("2E8B5"), None);
}
