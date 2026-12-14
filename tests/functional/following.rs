use crate::shortcuts::jump;
use crate::helper::Helper;
use crate::{ACTS_WITHIN, COOLDOWNS_PASSED, FOCUS_HOLDS_FOR, NOTHING_HAPPENS_FOR, desk_with_two_windows, helper, input, look};

const INDICATOR_CLASS: &str = "des-k-indicator";

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_hidden_window_that_comes_to_the_front_brings_its_workspace_back() {
    let (desk, helper) = desk_with_two_windows("follow_activation", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    std::thread::sleep(COOLDOWNS_PASSED);

    input::ask_for_the_front(helper.windows[1]);
    look::eventually("workspace 1 back, both helper windows shown", ACTS_WITHIN, || helper.all_shown());
    desk.wait_for_log(&format!("follow: {} -> workspace 1/4 for {}", desk.screen_id(), helper::exe_name()), ACTS_WITHIN);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn with_follow_off_a_hidden_window_coming_to_the_front_stays_hidden() {
    let (_desk, helper) = desk_with_two_windows("follow_off", "follow_activation = false\n");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    std::thread::sleep(COOLDOWNS_PASSED);

    input::ask_for_the_front(helper.windows[1]);
    look::stays("helper windows still hidden", NOTHING_HAPPENS_FOR, || helper.all_hidden());
}

const NOTIFICATIONS_ACCEPTED: &str = "5";

fn hide_both_and_focus_a_window_on_workspace_two(helper: &Helper, test_name: &str) -> Helper {
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    look::eventually("the switch's indicator to show", ACTS_WITHIN, || look::shown_window_of_class(INDICATOR_CLASS).is_some());
    look::eventually("the switch's indicator gone", ACTS_WITHIN + ACTS_WITHIN, || look::shown_window_of_class(INDICATOR_CLASS).is_none());
    let on_workspace_two = Helper::open(&[&format!("des-k functional {test_name} on workspace 2")]);
    input::bring_to_front_and_keep_it_there(on_workspace_two.windows[0], FOCUS_HOLDS_FOR);
    assert_eq!(
        look::notification_state(),
        NOTIFICATIONS_ACCEPTED,
        "Windows says the screen is busy (a full screen app or a presentation), so des-k rightly holds attention cards back: this test needs a quiet screen"
    );
    on_workspace_two
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_hidden_window_that_flashes_shows_the_indicator_and_names_its_workspace() {
    let (desk, helper) = desk_with_two_windows("attention", "[indicator]\nhold_ms = 1500\n");
    let _on_workspace_two = hide_both_and_focus_a_window_on_workspace_two(&helper, "attention");

    input::flash(helper.windows[1]);
    desk.wait_for_log(&format!("attention: {} wants you on {}, workspace 1", helper::exe_name(), desk.screen_id()), ACTS_WITHIN);
    let shown = (0..ACTS_WITHIN.as_millis() / look::POLL_EVERY.as_millis()).any(|_| {
        std::thread::sleep(look::POLL_EVERY);
        look::shown_window_of_class(INDICATOR_CLASS).is_some()
    });
    assert!(
        shown,
        "the indicator did not show for the flashing window. Windows' notification state {} (2 busy, 3 full screen, 4 presentation, 7 app), focus on a {:?} window",
        look::notification_state(),
        look::class_of(look::foreground())
    );
    assert!(helper.all_hidden(), "a flash only tells you: the window stays on its workspace");
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn with_attention_off_a_flashing_hidden_window_says_nothing() {
    let (desk, helper) = desk_with_two_windows("attention_off", "[attention]\nenabled = false\n[indicator]\nhold_ms = 1500\n");
    let _on_workspace_two = hide_both_and_focus_a_window_on_workspace_two(&helper, "attention_off");

    input::flash(helper.windows[1]);
    look::stays("no attention line in the log", NOTHING_HAPPENS_FOR, || !desk.log().contains("attention:"));
}
