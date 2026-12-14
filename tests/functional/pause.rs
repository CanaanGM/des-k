use crate::shortcuts::{NEXT, PAUSE, PAUSE_SETTING, jump};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, input, look};

const FOLLOW_OFF: &str = "follow_activation = false\n";

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn pausing_shows_every_hidden_window_and_resuming_hides_them_again() {
    let (desk, helper) = desk_with_two_windows("pause_and_resume", &(FOLLOW_OFF.to_string() + PAUSE_SETTING));
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    input::press(&PAUSE);
    look::eventually("paused, every hidden window shows", ACTS_WITHIN, || helper.all_shown());
    desk.wait_for_log("paused:", ACTS_WITHIN);
    look::eventually("state.txt says des-k is paused", ACTS_WITHIN, || desk.file("state.txt").lines().any(|line| line == "Z"));

    input::press(&PAUSE);
    look::eventually("resumed, the windows hide again on workspace 1", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log("resumed:", ACTS_WITHIN);
    look::eventually("state.txt no longer says paused", ACTS_WITHIN, || !desk.file("state.txt").lines().any(|line| line == "Z"));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_des_k_paused_when_it_stopped_starts_paused_and_hides_nothing() {
    let (mut desk, helper) = desk_with_two_windows("paused_restart", &(FOLLOW_OFF.to_string() + PAUSE_SETTING));
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    input::press(&PAUSE);
    look::eventually("paused, every hidden window shows", ACTS_WITHIN, || helper.all_shown());
    desk.quit();

    desk.start_again();
    assert!(desk.file("state.txt").lines().any(|line| line == "Z"), "state.txt lost the pause across the restart");
    look::stays("started paused, des-k hides none of the windows it held", NOTHING_HAPPENS_FOR, || helper.all_shown());

    input::press(&PAUSE);
    look::eventually("resumed after the restart, the held windows hide again", ACTS_WITHIN, || helper.all_hidden());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn resuming_keeps_the_window_you_were_using_and_takes_its_screen_to_that_workspace() {
    let (desk, helper) = desk_with_two_windows("resume_follows", PAUSE_SETTING);
    let screen_id = desk.screen_id();
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    input::press(&PAUSE);
    look::eventually("paused, every hidden window shows", ACTS_WITHIN, || helper.all_shown());
    input::bring_to_front(helper.windows[0]);

    input::press(&PAUSE);
    desk.wait_for_log("resumed:", ACTS_WITHIN);
    look::stays("the window you used and its workspace stay in view", NOTHING_HAPPENS_FOR, || helper.all_shown());

    input::press(&NEXT);
    look::eventually("next from workspace 1 hides them", ACTS_WITHIN, || helper.all_hidden());
    let switch_to_two = format!("{screen_id}: workspace 2/4");
    look::eventually("a second switch to workspace 2 in the log: resume took the screen to workspace 1, so next went to 2 again", ACTS_WITHIN, || desk.log().matches(&switch_to_two).count() == 2);
}
