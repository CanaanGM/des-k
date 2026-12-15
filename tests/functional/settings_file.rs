use std::time::Duration;

use crate::shortcuts::{NEXT, jump, send_to_stay};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, input, look};

const SETTINGS_APPLY_WITHIN: Duration = Duration::from_secs(4);

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_hand_edit_to_the_workspace_count_applies_without_a_restart() {
    let (desk, helper) = desk_with_two_windows("hand_edit_count", "");

    desk.write_settings("workspaces = 2\n");
    desk.wait_for_log("settings: workspaces 4 -> 2 (file)", SETTINGS_APPLY_WITHIN);

    input::press(&jump(3));
    desk.wait_for_log("jump: no workspace 3 (2 workspaces)", ACTS_WITHIN);
    look::stays("helper windows still shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_hand_edit_to_a_plain_setting_is_logged_with_its_old_and_new_value() {
    let (desk, _helper) = desk_with_two_windows("hand_edit_value", "");

    desk.write_settings("[indicator]\nhold_ms = 900\n");
    desk.wait_for_log("settings: indicator.hold_ms 550 -> 900 (file)", SETTINGS_APPLY_WITHIN);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_broken_settings_file_keeps_the_settings_in_effect() {
    let (desk, helper) = desk_with_two_windows("broken_settings", "workspaces = 3\n");

    desk.write_settings("workspaces = [\n");
    desk.wait_for_log("keeping the settings in effect", SETTINGS_APPLY_WITHIN);

    input::press(&jump(3));
    look::eventually("Win+3 still switches: the 3 workspaces stay in effect", ACTS_WITHIN, || helper.all_hidden());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_screen_with_its_own_count_wraps_at_that_count() {
    let (desk, helper) = desk_with_two_windows("count_per_screen", "");
    let screen_id = desk.screen_id();

    desk.write_settings(&format!("[workspaces_per_screen]\n\"{screen_id}\" = 2\n"));
    look::eventually("des-k to log the per screen count change", SETTINGS_APPLY_WITHIN, || desk.log().lines().any(|line| line.contains("settings: workspaces_per_screen") && line.contains(&screen_id) && line.ends_with("(file)")));

    input::press(&NEXT);
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    input::press(&NEXT);
    look::eventually("next on the last of 2 workspaces wraps to the first", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn lowering_the_count_moves_windows_of_a_dropped_workspace_to_the_last_one_kept() {
    let (desk, helper) = desk_with_two_windows("count_lowered", "");
    let (moved, stayed) = (helper.windows[0], helper.windows[1]);
    input::press(&send_to_stay(4));
    look::eventually("the first helper window hidden on workspace 4", ACTS_WITHIN, || look::hidden(moved));

    desk.write_settings("workspaces = 2\n");
    desk.wait_for_log(&format!("settings: workspaces on {} 4 -> 2", desk.screen_id()), SETTINGS_APPLY_WITHIN);
    input::press(&jump(2));
    look::eventually("workspace 2 shows the window that was on workspace 4", ACTS_WITHIN, || look::shown(moved) && look::hidden(stayed));
}
