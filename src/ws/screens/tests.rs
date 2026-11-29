use super::*;
use crate::ws::tests::{rect, with_hidden, spot};

#[test]
fn lowering_moves_removed_windows_to_the_new_last_workspace_so_no_window_is_lost() {
    let mut monitor = with_hidden(0, &[&[], &[1], &[2, 3], &[4]]);
    assert_eq!(monitor.set_workspace_count(2), Vec::<isize>::new());
    assert_eq!(monitor.active, 0);
    assert_eq!(monitor.hidden, vec![vec![], vec![1, 2, 3, 4]]);
}

#[test]
fn lowering_below_the_shown_workspace_shows_what_lands_there_rather_than_hide_it_where_you_look() {
    let mut monitor = with_hidden(3, &[&[9], &[1], &[2], &[]]);
    monitor.last_switch = Some((Instant::now(), 2));
    assert_eq!(monitor.set_workspace_count(2), vec![1, 2]);
    assert_eq!(monitor.active, 1);
    assert_eq!(monitor.hidden, vec![vec![9], vec![]]);
    assert!(monitor.last_switch.is_none(), "a back jump to a removed workspace would index past the end");
}

#[test]
fn a_resize_onto_the_last_workspace_leaves_no_back_rather_than_a_jump_to_where_you_are() {
    let mut monitor = with_hidden(3, &[&[], &[], &[], &[]]);
    monitor.last_switch = Some((Instant::now(), 1));
    monitor.set_workspace_count(2);
    assert_eq!(monitor.active, 1);
    assert_eq!(monitor.back_target(2), None);
}

#[test]
fn raising_adds_empty_workspaces_only() {
    let mut monitor = with_hidden(1, &[&[5], &[]]);
    assert_eq!(monitor.set_workspace_count(4), Vec::<isize>::new());
    assert_eq!(monitor.active, 1);
    assert_eq!(monitor.hidden, vec![vec![5], vec![], vec![], vec![]]);
}

#[test]
fn a_screen_must_stay_gone_before_its_windows_are_shown_so_a_short_drop_out_keeps_the_layout() {
    let mut gone = HashMap::new();
    let dp = ["DISPLAY2".to_string()];
    for _ in 0..50 {
        assert!(count_gone(&mut gone, &dp, false, GONE_CHECKS).is_empty());
    }
    for _ in 1..GONE_CHECKS {
        assert!(count_gone(&mut gone, &dp, true, GONE_CHECKS).is_empty());
    }
    assert_eq!(count_gone(&mut gone, &dp, true, GONE_CHECKS), vec![("DISPLAY2".to_string(), GONE_CHECKS)]);
}

#[test]
fn a_screen_that_comes_back_starts_counting_again_so_two_drop_outs_never_add_up() {
    let mut gone = HashMap::new();
    let dp = ["DISPLAY2".to_string()];
    for _ in 1..GONE_CHECKS {
        count_gone(&mut gone, &dp, true, GONE_CHECKS);
    }
    assert!(count_gone(&mut gone, &[], true, GONE_CHECKS).is_empty());
    assert!(gone.is_empty());
    for _ in 1..GONE_CHECKS {
        assert!(count_gone(&mut gone, &dp, true, GONE_CHECKS).is_empty());
    }
}

#[test]
fn after_a_wake_a_screen_must_stay_gone_longer_so_a_slow_screen_never_folds_and_comes_back() {
    let mut gone = HashMap::new();
    let dp = ["DEL-4123-1".to_string()];
    for _ in 0..GONE_CHECKS {
        assert!(count_gone(&mut gone, &dp, true, WAKE_GONE_CHECKS).is_empty());
    }
    for _ in GONE_CHECKS + 1..WAKE_GONE_CHECKS {
        assert!(count_gone(&mut gone, &dp, true, WAKE_GONE_CHECKS).is_empty());
    }
    assert_eq!(count_gone(&mut gone, &dp, true, WAKE_GONE_CHECKS).len(), 1);
}

#[test]
fn a_window_whose_screen_is_missing_keeps_its_spot_since_windows_moves_it_before_des_k_hears() {
    let now: HashSet<String> = ["internal".to_string()].into();
    let old = Some(("DEL-1".to_string(), spot(3000, 'x')));
    assert_eq!(next_spot(old.clone(), "internal".into(), &now, false, || spot(0, 'n')), ("DEL-1".to_string(), spot(3000, 'x')));
    assert_eq!(next_spot(old, "internal".into(), &now, true, || spot(0, 'n')), ("internal".to_string(), spot(0, 'n')));
}

#[test]
fn a_held_window_on_no_screen_keeps_its_spot_while_its_screen_is_missing_so_it_never_comes_home_minimized() {
    let raw: isize = 0x7FFF_FFF0_0000;
    let mut state = State::default();
    let mut lg = Monitor::with_workspaces(4);
    lg.held[1].push((raw, 7));
    state.monitors.insert("LG".into(), lg);
    state.spots.insert(raw, ("LG".into(), spot(-756, 'n')));
    let now: HashSet<String> = ["internal".to_string()].into();

    refresh_spots(&mut state, &now);

    assert_eq!(state.spots.get(&raw), Some(&("LG".to_string(), spot(-756, 'n'))), "the fold needs the spot it had on LG, normal, not minimized");
}

#[test]
fn only_a_move_between_screens_that_stayed_is_a_claim_so_unplugging_never_looks_like_your_move() {
    let all: HashSet<String> = ["L".to_string(), "A".to_string(), "B".to_string()].into();
    let no_a: HashSet<String> = ["L".to_string(), "B".to_string()].into();
    assert!(is_claim("L", "B", "A", &no_a, &no_a), "dragged from the laptop to B while A is away");
    assert!(!is_claim("A", "L", "A", &all, &no_a), "Windows moved it off A as A left");
    assert!(!is_claim("L", "A", "A", &all, &all), "Windows put it back on its home");
    assert!(!is_claim("L", "L", "A", &no_a, &no_a), "moved on the screen it is on");
    assert!(!is_claim("B", "L", "A", &all, &no_a.iter().filter(|i| *i != "B").cloned().collect()), "B left too");
}

#[test]
fn the_layout_settles_only_after_it_held_three_checks_since_a_dock_drops_screens_one_by_one() {
    let mut calm = count_calm(SETTLE_CHECKS, false, false);
    assert!(calm < SETTLE_CHECKS, "spots read now would be half a move");
    calm = count_calm(calm, true, true);
    calm = count_calm(calm, false, false);
    assert_eq!(calm, 0, "a second change starts the count again");
    for _ in 0..10 {
        calm = count_calm(calm, true, false);
    }
    assert!(calm < SETTLE_CHECKS, "display change messages alone never settle it");
    for _ in 1..SETTLE_CHECKS {
        calm = count_calm(calm, true, true);
    }
    assert!(calm < SETTLE_CHECKS);
    assert!(count_calm(calm, true, true) >= SETTLE_CHECKS);
}

#[test]
fn a_return_waits_then_tries_ten_times_so_a_frozen_window_is_not_moved_forever() {
    assert_eq!(try_return(1), None, "a screen that flickers on wake is not back yet");
    assert_eq!(try_return(BACK_CHECKS), Some(false));
    assert_eq!(try_return(BACK_CHECKS + RETURN_TRIES - 1), Some(true));
    assert_eq!(try_return(BACK_CHECKS + RETURN_TRIES), None);
    assert_eq!((0..100).filter_map(try_return).count(), RETURN_TRIES as usize);
}

#[test]
fn a_return_maps_the_spot_when_the_area_changed() {
    let old = rect(0, 0, 1000, 1000);
    let new = rect(0, 0, 2000, 1000);
    assert_eq!(remap(old, new, rect(500, 0, 1000, 500)), rect(1000, 0, 2000, 500));
    assert_eq!(remap(RECT::default(), new, rect(-500, 0, 100, 100)), rect(0, 0, 600, 100));
}

#[test]
fn twins_are_numbered_left_to_right_so_two_of_one_model_stay_apart() {
    let at = |id: &str, left| Screen { device: String::new(), id: id.into(), name: String::new(), area: rect(left, 0, left + 10, 10), full: rect(left, 0, left + 10, 10), primary: false };
    let mut list = vec![at("internal", -100), at("DEL-4123", 0), at("DEL-4123", 100)];
    number_twins(&mut list);
    assert_eq!(list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["internal", "DEL-4123#1", "DEL-4123#2"]);
}

#[test]
fn a_renamed_twin_leaves_the_other_unnumbered() {
    let at = |id: &str, left| Screen { device: String::new(), id: id.into(), name: "DELL U2720Q".into(), area: rect(left, 0, left + 10, 10), full: rect(left, 0, left + 10, 10), primary: false };
    let state = State { present: vec![at("DEL-4123#1", 0), at("DEL-4123#2", 100)], ..State::default() };
    let labels = |file: &str| {
        let set = settings::parse::parse_for_test(file).0;
        (label_by(&set, &state, "DEL-4123#1"), label_by(&set, &state, "DEL-4123#2"))
    };
    assert_eq!(labels(""), ("DELL U2720Q #1".into(), "DELL U2720Q #2".into()));
    assert_eq!(labels("[names.screens.\"DEL-4123#1\"]
screen = \"Left\"
"), ("Left".into(), "DELL U2720Q".into()));
    assert_eq!(labels("[names.screens.\"DEL-4123#1\"]
screen = \"\"
"), ("DELL U2720Q #1".into(), "DELL U2720Q #2".into()));
    let both = "[names.screens.\"DEL-4123#1\"]
screen = \"Desk\"
[names.screens.\"DEL-4123#2\"]
screen = \"Desk\"
";
    assert_eq!(labels(both), ("Desk".into(), "Desk".into()));
}

#[test]
fn a_screen_id_is_one_safe_token_so_it_never_breaks_a_state_txt_line() {
    assert_eq!(clean_id(r"DISPLAY\DEL4123\5&2a&0 UID\t"), "DISPLAY_DEL4123_5_2a_0_UID_t");
}

#[test]
fn a_fold_caps_the_workspace_at_the_last_one_so_no_window_lands_on_a_missing_workspace() {
    assert_eq!(fold_to(4, 3, 0), FoldTo::Hide(2));
    assert_eq!(fold_to(4, 3, 2), FoldTo::Show(2));
}

#[test]
fn a_fold_shows_only_the_workspace_the_main_display_shows() {
    assert_eq!(fold_to(1, 4, 1), FoldTo::Show(1));
    assert_eq!(fold_to(3, 4, 1), FoldTo::Hide(3));
}

#[test]
fn a_fold_uses_the_spot_stored_for_the_screen_that_left_since_windows_may_have_moved_it_off() {
    let stored = ("DEL-1".to_string(), spot(10, 'n'));
    assert_eq!(fold_spot(Some(&stored), "DEL-1", || panic!("read although stored")), spot(10, 'n'));
    assert_eq!(fold_spot(Some(&stored), "DEL-2", || spot(20, 'z')), spot(20, 'z'));
    assert_eq!(fold_spot(None, "DEL-1", || spot(30, 'n')), spot(30, 'n'));
}

#[test]
fn a_fold_while_paused_gives_each_held_window_an_away_record_with_its_workspace() {
    let held = vec![vec![], vec![(10, 1)], vec![(20, 2), (30, 3), (40, 99)]];
    let open = |raw: isize, pid: u32| raw != 30 && pid != 99;
    let out = held_aways("LG", held, open, |raw| spot(raw as i32, 'n'));
    let rec = |ws: usize, raw: isize, pid: u32| (raw, Away { home: "LG".into(), ws, spot: spot(raw as i32, 'n'), pinned: false, pid });
    assert_eq!(out, [rec(1, 10, 1), rec(2, 20, 2)]);
}

fn away(ws: usize, pinned: bool) -> Away {
    Away { home: "DEL-1".into(), ws, spot: spot(100, 'n'), pinned, pid: 7 }
}

#[test]
fn a_return_brings_into_view_only_pinned_windows_and_the_shown_workspace() {
    assert_eq!(goes_in_view(&away(2, true), 4, 0, false), (2, true));
    assert_eq!(goes_in_view(&away(2, false), 4, 2, false), (2, true));
    assert_eq!(goes_in_view(&away(2, false), 4, 0, false), (2, false));
}

#[test]
fn a_return_caps_the_workspace_at_the_last_one_since_the_count_may_have_dropped_meanwhile() {
    assert_eq!(goes_in_view(&away(5, false), 3, 0, false), (2, false));
    assert_eq!(goes_in_view(&away(5, false), 3, 2, false), (2, true));
}

#[test]
fn a_return_on_an_unknown_layout_brings_everything_into_view_since_nothing_can_be_hidden_there() {
    assert_eq!(goes_in_view(&away(3, false), 4, 0, true), (3, true));
}

#[test]
fn a_return_keeps_the_exact_spot_unless_the_area_changed() {
    let area = rect(0, 0, 1000, 1000);
    assert_eq!(home_spot(&away(0, false), area, area), spot(100, 'n'));
    let bigger = rect(0, 0, 2000, 2000);
    assert_eq!(home_spot(&away(0, false), area, bigger), Spot { rect: rect(200, 0, 400, 200), state: 'n' });
}

#[test]
fn each_way_home_follows_from_where_it_is_and_where_it_goes_so_no_window_flashes_or_is_lost() {
    let unread = || panic!("read where it is although it moves anyway");
    assert_eq!(way_home(true, false, || true), Way::InPlace);
    assert_eq!(way_home(true, false, || false), Way::Move);
    assert_eq!(way_home(true, true, unread), Way::MoveShow);
    assert_eq!(way_home(false, true, unread), Way::MoveRelist);
    assert_eq!(way_home(false, false, unread), Way::HideMove);
}

fn state_with(monitors: Vec<(&str, Monitor)>) -> State {
    State { monitors: monitors.into_iter().map(|(id, monitor)| (id.to_string(), monitor)).collect(), ..State::default() }
}

#[test]
fn a_per_screen_resize_leaves_other_screens_alone() {
    let mut big = with_hidden(0, &[&[], &[1], &[2], &[3], &[4], &[5]]);
    big.held[5].push((50, 9));
    let laptop = with_hidden(1, &[&[7], &[]]);
    let mut state = state_with(vec![("DEL-1", big), ("internal", laptop)]);
    state.away.insert(60, Away { home: "DEL-1".into(), ws: 5, spot: spot(0, 'n'), pinned: false, pid: 1 });
    state.away.insert(61, Away { home: "GSM-2".into(), ws: 5, spot: spot(0, 'n'), pinned: false, pid: 1 });
    let done = resize_lists(&mut state, |id| if id == "DEL-1" { 4 } else { 2 });
    assert_eq!(done.iter().map(|r| (r.id.as_str(), r.old, r.new)).collect::<Vec<_>>(), [("DEL-1", 6, 4)], "the laptop already has 2");
    let big = &state.monitors["DEL-1"];
    assert_eq!(big.hidden, vec![vec![], vec![1], vec![2], vec![3, 4, 5]]);
    assert_eq!(big.held[3], vec![(50, 9)], "held windows move like hidden ones");
    assert_eq!(state.monitors["internal"].hidden, vec![vec![7], vec![]]);
    assert_eq!((state.away[&60].ws, state.away[&61].ws), (3, 5), "only records whose home shrank");
}

#[test]
fn a_fold_onto_fewer_workspaces_keeps_the_home_workspace() {
    assert_eq!(fold_ws(4, 2), 1);
    assert_eq!(fold_ws(1, 2), 1);
    assert_eq!(fold_to(4, 2, 0), FoldTo::Hide(1));
    assert_eq!(fold_to(4, 2, 1), FoldTo::Show(1), "in view when the laptop shows its last");
    assert_eq!(home_ws(4, 6), 4);
    assert_eq!(home_ws(4, 3), 2);
    assert_eq!(goes_in_view(&away(4, false), 6, 0, false), (4, false));
}

#[test]
fn a_held_window_on_a_folding_screen_keeps_its_workspace() {
    let held = vec![vec![], vec![], vec![], vec![], vec![(10, 1)]];
    let out = held_aways("DEL-1", held, |_, _| true, |raw| spot(raw as i32, 'n'));
    assert_eq!(out.iter().map(|(raw, a)| (*raw, a.ws)).collect::<Vec<_>>(), [(10, 4)]);
    let mut monitor = with_hidden(0, &[&[], &[], &[], &[], &[]]);
    monitor.held[4].push((10, 1));
    let mut state = state_with(vec![("DEL-1", monitor)]);
    state.paused = true;
    resize_lists(&mut state, |_| 2);
    assert_eq!(state.monitors["DEL-1"].held, vec![vec![], vec![(10, 1)]]);
}
