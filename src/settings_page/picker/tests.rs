use super::*;
use crate::settings_page::cards::colors::{color_title, path_of};
use crate::settings_page::tests::edit_in_words;

#[test]
fn esc_and_cancel_write_back_exactly_what_the_file_had_and_nothing_when_it_holds_that_already() {
    let k = |t: &str| settings::edit::raw_for_test(t, &path_of("colors.ws2"));
    let saved = k("[colors]\nws2 = \"#92BF4F\"\n");
    assert_eq!(edit_in_words(undo_edit("colors.ws2", None, saved.as_ref())), "remove colors.ws2", "no key then: it goes again, so des-k's own gold stays des-k's");
    let typed = k("[colors]\nws2 = \"#DDB43C\" # mine\n");
    assert_eq!(edit_in_words(undo_edit("colors.ws2", typed.as_ref(), saved.as_ref())), "at colors.ws2 = \"#DDB43C\" # mine", "gold typed by hand goes back as typed, since the file is yours");
    assert_eq!(edit_in_words(undo_edit("colors.ws2", typed.as_ref(), k("[colors]\nws2 = \"#DDB43C\"\n").as_ref())), "none", "a comment is no difference");
    assert_eq!(edit_in_words(undo_edit("colors.ws2", None, None)), "none");
    assert_eq!(edit_in_words(undo_edit("colors.ws2", None, k("colors = { ws2 = \"#92BF4F\" }\n").as_ref())), "remove colors.ws2", "an inline table reads the same as a section");
}

#[test]
fn only_a_value_the_picker_did_not_write_closes_it_and_windows_accent_always_does() {
    assert!(!changed_outside_the_picker(Some(0x92BF4F), 0xDDB43C, Some(0x92BF4F)), "its own write, in flight: the write reloads before it returns");
    assert!(!changed_outside_the_picker(Some(0x92BF4F), 0x92BF4F, None), "the reload after a save that worked");
    assert!(!changed_outside_the_picker(Some(0x92BF4F), 0x92BF4F, None), "a failed save left the file as it was");
    assert!(changed_outside_the_picker(Some(0x123456), 0x92BF4F, None), "an edit by hand");
    assert!(changed_outside_the_picker(None, 0xE0457B, None), "the accent switched to Windows");
}

#[test]
fn the_pages_notes_hold_still_while_the_picker_is_open_and_catch_up_on_any_close() {
    let why = Some("os error 32".to_string());
    let title = || color_title("colors.ws2");
    let old = || Some(("Workspace 2 color".to_string(), "os error 5".to_string()));
    assert_eq!(failed_save_note_after_close(why.as_ref(), false, How::Undo, title(), None), None, "a failure, then Esc: undone, no note");
    assert_eq!(failed_save_note_after_close(why.as_ref(), false, How::Keep { from_the_card: true }, title(), None), Some(("Workspace 2 color".into(), "os error 32".into())), "a failure, then Done: the note with Windows' words under the color's title");
    assert_eq!(failed_save_note_after_close(None, false, How::Keep { from_the_card: true }, title(), None), None, "a failure, then the file's color picked again, then Done");
    assert_eq!(failed_save_note_after_close(None, true, How::Keep { from_the_card: true }, title(), old()), None, "a note from before it opened goes after a save in it worked");
    assert_eq!(failed_save_note_after_close(why.as_ref(), false, How::Quiet, title(), None).map(|n| n.0), Some("Workspace 2 color".into()), "a failure, then an outside edit to its key: the note shows");
    assert_eq!(failed_save_note_after_close(None, false, How::Undo, title(), old()), old(), "nothing saved, nothing failed: the note stays as it was");
}

#[test]
fn the_opening_click_guards_only_its_own_spot_and_moment_so_a_quick_pick_right_after_still_works() {
    let now = Instant::now();
    let g = Some(OpeningClick { down_at_px: (500, 300), presses_count_again_at: now + Duration::from_millis(500) });
    let soon = now + Duration::from_millis(200);
    assert!(within_the_opening_double_click(g, (501, 300), soon, (4, 4)), "the second press of a double click");
    assert!(!within_the_opening_double_click(g, (503, 300), soon, (4, 4)), "3 px away: a press of its own");
    assert!(!within_the_opening_double_click(g, (501, 300), now + Duration::from_millis(600), (4, 4)), "after the double click time");
    assert!(!within_the_opening_double_click(None, (500, 300), soon, (4, 4)), "opened from the keyboard: no guard");
}

#[test]
fn the_keys_move_pick_keep_and_undo() {
    let h = |a: Option<Arrow>| match a {
        Some(Arrow::Hsv(hsv)) => hsv,
        other => panic!("{other:?}"),
    };
    assert_eq!(h(arrow(Stop::Ring, VK_LEFT, false, (0.0, 0.5, 0.5))).0, 359.0, "Left at hue 0 wraps");
    assert_eq!(h(arrow(Stop::Ring, VK_RIGHT, true, (355.0, 0.5, 0.5))).0, 5.0, "Shift turns 10");
    assert_eq!(h(arrow(Stop::Square, VK_UP, true, (10.0, 0.5, 0.95))).2, 1.0, "Shift+Up stops at full value");
    assert_eq!(h(arrow(Stop::Square, VK_LEFT, false, (10.0, 0.0, 0.5))).1, 0.0, "saturation stops at 0");
    assert_eq!(arrow(Stop::Swatches(2), VK_RIGHT, false, (0.0, 0.0, 0.0)), Some(Arrow::Swatch(3)), "the third of a row goes on to the next row");
    assert_eq!(arrow(Stop::Swatches(11), VK_RIGHT, false, (0.0, 0.0, 0.0)), None, "the last stays");
    assert_eq!(arrow(Stop::Swatches(10), VK_DOWN, false, (0.0, 0.0, 0.0)), None, "the bottom row stays");
    assert_eq!(arrow(Stop::Swatches(4), VK_UP, false, (0.0, 0.0, 0.0)), Some(Arrow::Swatch(1)));
    assert_eq!(arrow(Stop::Done, VK_LEFT, false, (0.0, 0.0, 0.0)), None);
    assert_eq!(key_does(VK_RETURN, Stop::Ring, false), KeyDoes::Close(How::Keep { from_the_card: true }), "Enter on the ring keeps");
    assert_eq!(key_does(VK_RETURN, Stop::Swatches(3), false), KeyDoes::Close(How::Keep { from_the_card: true }), "Enter never picks");
    assert_eq!(key_does(VK_RETURN, Stop::Cancel, false), KeyDoes::Close(How::Undo), "Enter on Cancel undoes");
    assert_eq!(key_does(VK_SPACE, Stop::Done, false), KeyDoes::Close(How::Keep { from_the_card: true }));
    assert_eq!(key_does(VK_SPACE, Stop::Swatches(3), false), KeyDoes::Pick(3));
    assert_eq!(key_does(VK_ESCAPE, Stop::Square, false), KeyDoes::Close(How::Undo));
    assert_eq!(key_does(VK_RETURN, Stop::Ring, true), KeyDoes::Nothing, "a held Enter acts once");
    assert_eq!(key_does(VK_ESCAPE, Stop::Ring, true), KeyDoes::Nothing);
    assert_eq!(tab(Stop::Cancel, false, 0x123456, 4), Stop::Swatches(4), "Tab wraps back to the last swatch focused");
    assert_eq!(tab(Stop::Cancel, false, ui::PRESETS[7], 4), Stop::Swatches(7), "or to the swatch equal to the color shown");
    assert_eq!(tab(Stop::Swatches(7), true, 0, 7), Stop::Cancel);
    assert_eq!(tab(Stop::Ring, false, 0, 0), Stop::Square);
}

#[test]
fn the_duplicate_line_names_the_lowest_workspace_in_use_with_the_same_or_a_very_close_color() {
    let mut ws = ui::WS;
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0x79A4F3, 1, &ws, 4), Some((0, true)), "workspace 1's own blue");
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0x7AA5F2, 1, &ws, 4), Some((0, false)), "a step off is very close");
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0x92BF4F, 1, &ws, 9), None, "lime is nobody's");
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0xDDB43C, 1, &ws, 4), None, "its own color is no duplicate");
    ws[2] = 0x92BF4F;
    ws[5] = 0x92BF4F;
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0x92BF4F, 1, &ws, 9), Some((2, true)), "the lowest");
    assert_eq!(lowest_other_workspace_with_this_or_a_close_color(0xF97676, 1, &ws, 8), None, "workspace 9 isn't in use");
}
