use super::*;

#[test]
fn shown_windows_get_their_buttons_in_the_kept_order_and_new_ones_come_last_in_stacking_order() {
    assert_eq!(in_taskbar_order(&[5, 1, 9, 3], &[3, 7, 1, 6, 5]), [5, 1, 3, 7, 6]);
    assert_eq!(in_taskbar_order(&[], &[3, 1, 2]), [3, 1, 2]);
}

#[test]
fn the_taskbar_is_read_only_when_an_order_exists_and_there_was_time_to_change_it_so_quick_switches_cost_nothing() {
    let now = Instant::now();
    let long_ago = now.checked_sub(TASKBAR_AS_DES_K_LEFT_IT_FOR).unwrap();
    let just_now = now.checked_sub(TASKBAR_AS_DES_K_LEFT_IT_FOR / 2).unwrap();
    assert!(worth_reading(2, None, now));
    assert!(worth_reading(2, Some(long_ago), now));
    assert!(!worth_reading(2, Some(just_now), now));
    assert!(!worth_reading(1, None, now));
    assert!(!worth_reading(0, None, now));
}

#[test]
fn a_new_reading_replaces_the_order_of_its_windows_and_drops_closed_ones() {
    let mut kept = vec![4, 2, 3];
    keep_order(&mut kept, Order { on_the_taskbar: vec![3, 2], not_found: vec![8] });
    assert_eq!(kept, [3, 2, 8], "4 is no open window");
}

#[test]
fn a_reading_leaves_the_order_of_open_windows_on_other_workspaces_alone() {
    let open = top_level().first().expect("Windows always has a window open").0 as isize;
    let mut kept = vec![open, 2, 3];
    keep_order(&mut kept, Order { on_the_taskbar: vec![3, 2], not_found: vec![] });
    assert_eq!(kept, [open, 3, 2]);
}

#[test]
fn a_window_you_sent_elsewhere_comes_last_there() {
    let mut state = State { taskbar_order: vec![1, 2, 3], ..State::default() };
    comes_last_on_the_taskbar(&mut state, 1);
    assert_eq!(in_taskbar_order(&state.taskbar_order, &[1, 2, 3]), [2, 3, 1]);
}
