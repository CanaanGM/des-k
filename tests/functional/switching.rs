use std::time::Duration;

use crate::shortcuts::{BACK, NEXT, PREVIOUS, jump};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, input, look};

const INDICATOR_CLASS: &str = "des-k-indicator";

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_next_workspace_hides_the_windows_on_that_screen_and_the_one_before_shows_them_again() {
    let (desk, helper) = desk_with_two_windows("switch_next_and_back", "");

    input::press(&NEXT);
    look::eventually("both helper windows hidden after Win+Ctrl+Right", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log(&format!("{}: workspace 2/4", desk.screen_id()), ACTS_WITHIN);

    input::press(&PREVIOUS);
    look::eventually("both helper windows shown after Win+Ctrl+Left", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn previous_on_the_first_workspace_wraps_to_the_last_so_either_key_reaches_every_workspace() {
    let (desk, helper) = desk_with_two_windows("switch_wraps", "workspaces = 3\n");

    input::press(&PREVIOUS);
    look::eventually("helper windows hidden on the last workspace", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log(&format!("{}: workspace 3/3", desk.screen_id()), ACTS_WITHIN);

    input::press(&NEXT);
    look::eventually("helper windows shown after wrapping forward to the first", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn win_and_a_number_jumps_there_and_the_same_number_again_goes_back() {
    let (desk, helper) = desk_with_two_windows("jump_and_back", "");

    input::press(&jump(3));
    look::eventually("helper windows hidden after Win+3", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log(&format!("{}: workspace 3/4", desk.screen_id()), ACTS_WITHIN);

    input::press(&jump(3));
    look::eventually("helper windows shown after Win+3 on workspace 3 went back", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn with_jump_back_off_the_number_of_the_shown_workspace_stays_there() {
    let (_desk, helper) = desk_with_two_windows("jump_back_off", "jump_back = false\n");

    input::press(&jump(2));
    look::eventually("helper windows hidden after Win+2", ACTS_WITHIN, || helper.all_hidden());

    input::press(&jump(2));
    look::stays("helper windows still hidden after Win+2 again", NOTHING_HAPPENS_FOR, || helper.all_hidden());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_jump_past_the_workspace_count_changes_nothing_and_says_so() {
    let (desk, helper) = desk_with_two_windows("jump_past_count", "");

    input::press(&jump(5));
    desk.wait_for_log("jump: no workspace 5 (4 workspaces)", ACTS_WITHIN);
    look::stays("helper windows still shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn win_backspace_goes_back_to_the_workspace_you_came_from() {
    let (desk, helper) = desk_with_two_windows("back_key", "");
    input::press(&jump(4));
    look::eventually("helper windows hidden on workspace 4", ACTS_WITHIN, || helper.all_hidden());
    input::press(&jump(1));
    look::eventually("helper windows shown on workspace 1", ACTS_WITHIN, || helper.all_shown());

    input::press(&BACK);
    look::eventually("helper windows hidden after Win+Backspace", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log(&format!("back: {} -> workspace 4/4", desk.screen_id()), ACTS_WITHIN);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_indicator_shows_after_a_switch_and_hides_once_its_hold_is_over() {
    let (_desk, _helper) = desk_with_two_windows("indicator_hold", "[indicator]\nhold_ms = 800\nfade_ms = 0\n");
    assert!(look::shown_window_of_class(INDICATOR_CLASS).is_none(), "the indicator shows before any switch");

    input::press(&NEXT);
    look::eventually("the indicator to show", ACTS_WITHIN, || look::shown_window_of_class(INDICATOR_CLASS).is_some());
    look::eventually("the indicator to hide after its 800 ms hold", Duration::from_secs(3), || look::shown_window_of_class(INDICATOR_CLASS).is_none());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn with_the_indicator_off_a_switch_shows_nothing() {
    let (_desk, helper) = desk_with_two_windows("indicator_off", "[indicator]\nenabled = false\n");

    input::press(&NEXT);
    look::eventually("helper windows hidden", ACTS_WITHIN, || helper.all_hidden());
    look::stays("the indicator stays hidden", NOTHING_HAPPENS_FOR, || look::shown_window_of_class(INDICATOR_CLASS).is_none());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_indicator_sits_in_the_corner_its_spot_names() {
    let (_desk, _helper) = desk_with_two_windows("indicator_spot", "[indicator]\nspot = \"bottom-right\"\nhold_ms = 3000\n");
    let area = look::primary_work_area();

    input::press(&NEXT);
    look::eventually("the indicator to show", ACTS_WITHIN, || look::shown_window_of_class(INDICATOR_CLASS).is_some());
    let indicator = look::rect_of(look::shown_window_of_class(INDICATOR_CLASS).unwrap());

    let (middle_x, middle_y) = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
    assert!(indicator.left > middle_x && indicator.top > middle_y, "bottom-right puts the card past the middle both ways: card {indicator:?}, work area {area:?}");
    assert!(indicator.right <= area.right && indicator.bottom <= area.bottom, "the card stays inside the work area: card {indicator:?}, work area {area:?}");
}
