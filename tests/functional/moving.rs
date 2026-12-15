use crate::shortcuts::{NEXT, PIN, SEND_NEXT, SEND_NEXT_STAY, jump, send_to, send_to_stay};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, helper, input, look};

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn send_next_takes_the_focused_window_along_and_leaves_the_others_behind() {
    let (desk, helper) = desk_with_two_windows("send_next_follow", "");
    let (sent, left) = (helper.windows[0], helper.windows[1]);

    input::press(&SEND_NEXT);
    look::eventually("the sent window shown and the other hidden", ACTS_WITHIN, || look::shown(sent) && look::hidden(left));
    desk.wait_for_log(&format!("send: {} {} workspace 1/4 -> 2/4, follow", helper::exe_name(), desk.screen_id()), ACTS_WITHIN);

    input::press(&jump(1));
    look::eventually("back on workspace 1, only the window left behind shows", ACTS_WITHIN, || look::hidden(sent) && look::shown(left));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn send_next_stay_hides_the_focused_window_and_keeps_you_where_you_are() {
    let (desk, helper) = desk_with_two_windows("send_next_stay", "");
    let (sent, left) = (helper.windows[0], helper.windows[1]);

    input::press(&SEND_NEXT_STAY);
    look::eventually("the sent window hidden and the other still shown", ACTS_WITHIN, || look::hidden(sent) && look::shown(left));
    desk.wait_for_log(&format!("send: {} {} workspace 1/4 -> 2/4, stay", helper::exe_name(), desk.screen_id()), ACTS_WITHIN);

    input::press(&NEXT);
    look::eventually("on workspace 2 the sent window shows", ACTS_WITHIN, || look::shown(sent) && look::hidden(left));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn win_shift_and_a_number_sends_the_window_there_and_follows_it() {
    let (_desk, helper) = desk_with_two_windows("send_to_follow", "");
    let (sent, left) = (helper.windows[0], helper.windows[1]);

    input::press(&send_to(3));
    look::eventually("the sent window shown on workspace 3, the other hidden", ACTS_WITHIN, || look::shown(sent) && look::hidden(left));

    input::press(&jump(1));
    look::eventually("on workspace 1 only the other window shows", ACTS_WITHIN, || look::hidden(sent) && look::shown(left));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn win_ctrl_and_a_number_sends_the_window_there_and_stays() {
    let (_desk, helper) = desk_with_two_windows("send_to_stay", "");
    let (sent, left) = (helper.windows[0], helper.windows[1]);

    input::press(&send_to_stay(3));
    look::eventually("the sent window hidden, the other still shown", ACTS_WITHIN, || look::hidden(sent) && look::shown(left));

    input::press(&jump(3));
    look::eventually("on workspace 3 the sent window shows", ACTS_WITHIN, || look::shown(sent) && look::hidden(left));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_send_past_the_workspace_count_moves_nothing() {
    let (desk, helper) = desk_with_two_windows("send_past_count", "");

    input::press(&send_to_stay(7));
    desk.wait_for_log("send: no workspace 7 (4 workspaces)", ACTS_WITHIN);
    look::stays("both helper windows still shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_pinned_window_stays_in_view_on_every_workspace_and_the_layout_saves_it() {
    let (desk, helper) = desk_with_two_windows("pin", "");
    let (pinned, other) = (helper.windows[0], helper.windows[1]);

    input::press(&PIN);
    desk.wait_for_log(&format!("pin: {} on {} pinned to every workspace", helper::exe_name(), desk.screen_id()), ACTS_WITHIN);
    input::press(&NEXT);
    look::eventually("the other window hidden on workspace 2", ACTS_WITHIN, || look::hidden(other));
    look::stays("the pinned window still shown", NOTHING_HAPPENS_FOR, || look::shown(pinned));
    look::eventually("state.txt lists the pinned window", ACTS_WITHIN, || desk.file("state.txt").lines().any(|line| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        fields.first() == Some(&"P") && fields.get(2) == Some(&(pinned.0 as isize).to_string().as_str())
    }));

    input::bring_to_front(pinned);
    input::press(&PIN);
    input::press(&jump(3));
    look::eventually("unpinned, the window hides with workspace 2", ACTS_WITHIN, || look::hidden(pinned));
}
