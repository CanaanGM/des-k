use super::*;
use crate::ws::tests::{with_hidden, hwnd};

#[test]
fn a_window_that_fails_to_show_stays_tracked_so_a_later_switch_quit_or_panic_shows_it() {
    let (shown, stuck) = show_all(vec![1, 2, 3, 4], |raw| match raw {
        2 => Some(false),
        3 => None,
        _ => Some(true),
    });
    assert_eq!(shown, vec![1, 4]);
    assert_eq!(stuck, vec![2]);
}

#[test]
fn a_step_wraps_both_ways_so_either_key_reaches_every_workspace() {
    assert_eq!(step_target(3, 1, 4), 0);
    assert_eq!(step_target(0, -1, 4), 3);
    assert_eq!(step_target(1, 1, 4), 2);
    assert_eq!(step_target(2, -1, 4), 1);
}

#[test]
fn the_screen_an_action_hits_follows_the_source_and_the_setting_so_it_is_predictable() {
    use settings::ActOn::{Focus, Mouse};
    let never = || -> Option<&str> { panic!("the mouse mode and swipes read only the mouse") };
    let rule = |from, act_on, focus: Option<&'static str>, last: Option<&'static str>| pick(from, act_on, || focus, || last, || "mouse");
    assert_eq!(pick(Source::Keys, Mouse, never, never, || "mouse"), "mouse");
    assert_eq!(pick(Source::Pointer, Focus, never, never, || "mouse"), "mouse");
    assert_eq!(pick(Source::Pointer, Mouse, never, never, || "mouse"), "mouse");
    assert_eq!(rule(Source::Keys, Focus, Some("B"), Some("C")), "B", "focus beats the last screen");
    assert_eq!(rule(Source::Keys, Focus, None, Some("C")), "C", "nothing focused: the last screen");
    assert_eq!(rule(Source::Keys, Focus, None, None), "mouse", "no last screen present: the mouse");
}

#[test]
fn a_step_with_one_workspace_stays_put_and_hides_nothing() {
    assert_eq!(step_target(0, 1, 1), 0);
    assert_eq!(step_target(0, -1, 1), 0);
}

fn shown_on(active: usize, last: Option<usize>) -> Monitor {
    let mut monitor = Monitor::with_workspaces(4);
    monitor.active = active;
    monitor.last_switch = last.map(|ws| (Instant::now(), ws));
    monitor
}

#[test]
fn a_jump_past_the_count_is_missing_whatever_jump_back_says() {
    let monitor = shown_on(1, Some(0));
    assert_eq!(jump_target(&monitor, 4, 4, true), Jump::Missing);
    assert_eq!(jump_target(&monitor, 8, 4, false), Jump::Missing);
}

#[test]
fn a_jump_to_the_shown_workspace_goes_back_only_with_jump_back_on_and_a_last_workspace() {
    let monitor = shown_on(2, Some(0));
    assert_eq!(jump_target(&monitor, 2, 4, true), Jump::Back(0));
    assert_eq!(jump_target(&monitor, 2, 4, false), Jump::Stay);
    assert_eq!(jump_target(&shown_on(2, None), 2, 4, true), Jump::Stay);
}

#[test]
fn a_jump_elsewhere_goes_there_even_with_a_back_target_waiting() {
    let monitor = shown_on(2, Some(0));
    assert_eq!(jump_target(&monitor, 3, 4, true), Jump::Go(3));
    assert_eq!(jump_target(&monitor, 0, 4, false), Jump::Go(0));
}

const WIN: isize = 100;

const OWNER: isize = 200;

fn hidden_window() -> State {
    let mut state = State::default();
    state.monitors.insert("DEL-1".into(), with_hidden(0, &[&[], &[], &[WIN], &[]]));
    state
}

fn verdict(state: &State, cloak: u32, found: bool, now: Instant) -> Follow {
    follow_verdict(state, [WIN, OWNER], "DEL-1", 2, cloak, found, now)
}

fn rule_hide_from(from: &str) -> RuleHidden {
    RuleHidden { at: Instant::now(), recloaks: 0, from: from.into() }
}

#[test]
fn a_window_des_k_hid_is_followed_so_you_never_type_into_one_you_cannot_see() {
    assert_eq!(verdict(&hidden_window(), 2, true, Instant::now()), Follow::Go);
}

#[test]
fn a_window_a_rule_hid_is_not_followed_so_the_rule_is_not_undone() {
    let mut state = hidden_window();
    state.hidden_by_rule.insert(OWNER, rule_hide_from("DEL-2"));
    let now = Instant::now();
    assert_eq!(verdict(&state, 3, true, now), Follow::RuleHid { from: "DEL-2".into() });
    assert_eq!(verdict(&state, 2, true, now), Follow::RuleHid { from: "DEL-2".into() });
    assert_eq!(verdict(&state, 0, true, now), Follow::NotOurs);
}

#[test]
fn a_window_des_k_did_not_cloak_is_not_followed_since_only_the_shell_cloak_is_des_ks() {
    let state = hidden_window();
    for cloak in [0, 1, 4] {
        assert_eq!(verdict(&state, cloak, true, Instant::now()), Follow::NotOurs, "cloak {cloak}");
    }
}

#[test]
fn a_window_restore_hid_is_ignored_for_two_seconds_since_that_focus_is_not_you() {
    let mut state = hidden_window();
    let start = Instant::now();
    state.hidden_by_restore_at.insert(OWNER, start);
    assert_eq!(verdict(&state, 2, true, start + Duration::from_millis(1999)), Follow::JustRestored);
    assert_eq!(verdict(&state, 2, true, start + IGNORE_FOCUS_OF_RESTORED_WINDOW_FOR), Follow::Go);
}

#[test]
fn a_window_just_sent_is_ignored_for_a_second_so_it_does_not_pull_you_after_it() {
    let mut state = hidden_window();
    let start = Instant::now();
    state.last_stay_send = Some((WIN, start));
    assert_eq!(verdict(&state, 2, true, start + Duration::from_millis(999)), Follow::JustSent);
    assert_eq!(verdict(&state, 2, true, start + Duration::from_secs(1)), Follow::Go);
    state.last_stay_send = Some((300, start));
    assert_eq!(verdict(&state, 2, true, start), Follow::Go);
}

#[test]
fn a_window_on_a_missing_screen_is_not_followed_since_there_is_nothing_to_switch() {
    assert_eq!(verdict(&hidden_window(), 2, false, Instant::now()), Follow::NoScreen);
}

#[test]
fn the_workspace_just_left_is_not_followed_back_for_a_second_so_your_switch_is_not_undone() {
    let mut state = hidden_window();
    let start = Instant::now();
    state.monitors.get_mut("DEL-1").unwrap().last_switch = Some((start, 2));
    assert_eq!(verdict(&state, 2, true, start + Duration::from_millis(999)), Follow::JustLeft);
    assert_eq!(verdict(&state, 2, true, start + Duration::from_secs(1)), Follow::Go);
    state.monitors.get_mut("DEL-1").unwrap().last_switch = Some((start, 1));
    assert_eq!(verdict(&state, 2, true, start), Follow::Go);
}

#[test]
fn a_screen_cools_down_for_a_second_after_a_follow_so_two_windows_cannot_loop_it() {
    let mut state = hidden_window();
    let start = Instant::now();
    state.monitors.get_mut("DEL-1").unwrap().last_follow = Some(start);
    assert_eq!(verdict(&state, 2, true, start + Duration::from_millis(999)), Follow::Cooling);
    assert_eq!(verdict(&state, 2, true, start + Duration::from_secs(1)), Follow::Go);
}

#[test]
fn the_first_reason_that_holds_wins_so_the_log_names_it_and_a_rule_window_still_loses_focus() {
    let mut state = hidden_window();
    let start = Instant::now();
    state.hidden_by_restore_at.insert(WIN, start);
    state.last_stay_send = Some((WIN, start));
    state.monitors.get_mut("DEL-1").unwrap().last_follow = Some(start);
    assert_eq!(verdict(&state, 2, false, start), Follow::JustRestored);
    state.hidden_by_rule.insert(WIN, rule_hide_from("DEL-1"));
    assert_eq!(verdict(&state, 2, false, start), Follow::RuleHid { from: "DEL-1".into() });
}

#[test]
fn a_switch_hides_all_but_the_kept_and_pinned_windows_top_first() {
    let pinned = HashSet::from([3]);
    let hides = to_hide(false, || vec![hwnd(1), hwnd(2), hwnd(3), hwnd(4)], Some(hwnd(2)), &pinned);
    assert_eq!(hides, vec![hwnd(1), hwnd(4)]);
}

#[test]
fn a_switch_on_an_unknown_layout_hides_nothing_and_reads_no_window_since_hiding_would_fail_halfway() {
    let hides = to_hide(true, || panic!("windows read on an unknown layout"), None, &HashSet::new());
    assert!(hides.is_empty());
}

#[test]
fn the_desktop_is_no_window_the_shell_or_explorer_so_leaving_an_empty_workspace_keeps_no_focus() {
    let shell = hwnd(10);
    assert!(is_desktop(HWND::default(), shell, ""));
    assert!(is_desktop(shell, shell, "Progman"));
    assert!(is_desktop(hwnd(11), shell, "Progman"));
    assert!(is_desktop(hwnd(12), shell, "WorkerW"));
    assert!(!is_desktop(hwnd(13), shell, "Chrome_WidgetWin_1"));
}

#[test]
fn a_followed_window_keeps_or_gets_focus() {
    assert_eq!(focus_after(Some(hwnd(1)), hwnd(1), true, false, Some(hwnd(2))), FocusAfter::Leave);
    assert_eq!(focus_after(Some(hwnd(1)), hwnd(5), false, false, Some(hwnd(2))), FocusAfter::Bring(hwnd(1)));
}

#[test]
fn focus_leaves_a_hidden_window_or_the_desktop_so_keys_never_go_where_you_cannot_see() {
    assert_eq!(focus_after(None, hwnd(9), true, false, Some(hwnd(2))), FocusAfter::Next(hwnd(2)));
    assert_eq!(focus_after(None, hwnd(9), false, true, Some(hwnd(2))), FocusAfter::Next(hwnd(2)));
    assert_eq!(focus_after(None, hwnd(9), true, false, None), FocusAfter::Desktop);
}

#[test]
fn focus_on_another_screen_stays_put_since_it_is_yours() {
    assert_eq!(focus_after(None, hwnd(9), false, false, Some(hwnd(2))), FocusAfter::Leave);
}

#[test]
fn a_half_failed_hide_is_undone_and_unlisted_since_nothing_would_track_it_hidden() {
    let cloak = std::cell::Cell::new(2);
    assert!(shown_after_failed_hide_with(|| cloak.get(), || cloak.set(0)));
}

#[test]
fn a_window_still_cloaked_after_a_failed_hide_stays_listed_so_quit_or_panic_can_show_it() {
    let undone = std::cell::Cell::new(false);
    assert!(!shown_after_failed_hide_with(|| 2, || undone.set(true)));
    assert!(undone.get());
}

#[test]
fn a_hide_that_never_cloaked_needs_no_undo() {
    assert!(shown_after_failed_hide_with(|| 0, || panic!("nothing to undo")));
}

#[test]
fn steps_and_jumps_use_each_screens_own_count() {
    let current = settings::Settings { count_by_screen: [("internal".to_string(), 2)].into(), shared_count: 6, ..Default::default() };
    let (laptop_count, big_screen_count) = (current.count_for("internal"), current.count_for("DEL-1"));
    assert_eq!((step_target(1, 1, laptop_count), step_target(1, 1, big_screen_count)), (0, 2));
    assert_eq!((step_target(0, -1, laptop_count), step_target(0, -1, big_screen_count)), (1, 5));
    let monitor = crate::ws::tests::with_hidden(0, &[&[], &[]]);
    assert_eq!(jump_target(&monitor, 4, laptop_count, true), Jump::Missing);
    let monitor = crate::ws::tests::with_hidden(0, &[&[], &[], &[], &[], &[], &[]]);
    assert_eq!(jump_target(&monitor, 4, big_screen_count, true), Jump::Go(4));
}

#[test]
fn a_hidden_app_windows_refused_focus_is_still_followed_but_one_a_newer_focus_replaced_is_not() {
    let (thorium, brave, slack) = (460778, 395868, 591854);
    assert!(still_current(thorium, thorium, brave), "a link or tray click asked Windows for focus, Windows kept it on Brave and sent nothing newer");
    assert!(still_current(thorium, slack, thorium), "the window has focus, as before");
    assert!(!still_current(thorium, slack, slack), "you clicked Slack after: a stale event never pulls you away");
}
