use crate::desk::Desk;
use crate::helper::{self, Helper};
use crate::shortcuts::{NEXT, jump};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, input, look};

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn an_app_left_alone_stays_in_view_on_every_workspace() {
    let (desk, helper) = desk_with_two_windows("app_alone", &format!("[apps]\n\"{}\" = \"alone\"\n", helper::exe_name()));

    input::press(&NEXT);
    desk.wait_for_log(&format!("{}: workspace 2/4", desk.screen_id()), ACTS_WITHIN);
    look::stays("windows of an app left alone are never hidden", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_new_window_of_an_app_with_a_rule_opens_on_the_rules_workspace() {
    let desk = Desk::start("app_rule", &format!("[apps]\n\"{}\" = {{ workspace = 3 }}\n", helper::exe_name()));
    input::put_mouse_on_primary_screen();

    let helper = Helper::open(&["des-k functional app_rule A"]);
    look::eventually("the new window hidden onto workspace 3", ACTS_WITHIN, || helper.all_hidden());
    desk.wait_for_log(&format!("apps: {} ->", helper::exe_name()), ACTS_WITHIN);

    input::press(&jump(3));
    look::eventually("workspace 3 shows the window", ACTS_WITHIN, || helper.all_shown());
}
