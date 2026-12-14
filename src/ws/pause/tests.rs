use super::*;

fn held(id: &str, ws: usize, raw: isize) -> Held {
    Held { id: id.into(), ws, raw, open: true, pinned: false, now: Some(id.into()) }
}

fn shown(pairs: &[(&str, usize)]) -> HashMap<String, usize> {
    pairs.iter().map(|&(id, ws)| (id.to_string(), ws)).collect()
}

#[test]
fn resume_hides_only_what_still_belongs_on_another_workspace_so_closed_dragged_and_pinned_windows_stay() {
    let active = shown(&[("A", 0), ("B", 2)]);
    let mut list = vec![held("A", 1, 10), held("A", 0, 11), held("B", 0, 20), held("B", 2, 21)];
    list.push(Held { open: false, ..held("A", 1, 12) });
    list.push(Held { now: Some("B".into()), ..held("A", 1, 13) });
    list.push(Held { now: None, ..held("A", 1, 14) });
    list.push(Held { pinned: true, ..held("A", 1, 15) });
    let targets = resume_targets(&active, &list, None, true);
    assert_eq!(targets, active, "nothing switched while paused");
    let hides: Vec<isize> = resume_hides(&list, &targets).iter().map(|h| h.raw).collect();
    assert_eq!(hides, [10, 20]);
}

#[test]
fn the_window_you_use_keeps_its_screen_on_its_workspace_so_it_never_vanishes_from_under_your_hands() {
    let active = shown(&[("A", 0), ("B", 0)]);
    let list = vec![held("A", 2, 10), held("B", 1, 20), Held { now: Some("B".into()), ..held("A", 3, 30) }];
    let targets = resume_targets(&active, &list, Some(10), true);
    assert_eq!(targets, shown(&[("A", 2), ("B", 0)]));
    let hides: Vec<isize> = resume_hides(&list, &targets).iter().map(|h| h.raw).collect();
    assert_eq!(hides, [20], "the window in front stays in view");
    assert_eq!(resume_targets(&active, &list, Some(10), false), active, "follow off: it hides like the rest");
    assert_eq!(resume_targets(&active, &list, Some(30), true), active, "moved to B, which never held it");
    assert_eq!(resume_targets(&active, &list, Some(99), true), active, "a new window: nobody's workspace");
}

#[test]
fn a_focused_window_left_alone_stops_the_follow_since_it_is_the_window_you_use_and_never_held() {
    let active = shown(&[("A", 0)]);
    let list = vec![held("A", 2, 10)];
    let follow = |left_alone| resume_targets(&active, &list, resume_top(left_alone, Some(10)), true);
    assert_eq!(follow(true), active, "the listed window you use keeps the screen where it is");
    assert_eq!(follow(false), shown(&[("A", 2)]), "any other focus: AC-7 follows as before");
    assert_eq!(resume_top(true, None), None);
}

#[test]
fn a_followed_resume_hides_what_was_in_view_onto_the_old_workspace_as_a_follow_would() {
    let window_of = |raw: isize| HWND(raw as *mut _);
    let (pinned, held): (HashSet<isize>, HashSet<isize>) = ([50].into(), [60, 70].into());
    let out = follow_hides("A", 1, false, || vec![window_of(10), window_of(40), window_of(50), window_of(60), window_of(80)], window_of(10), &pinned, &held);
    let not_held = |raw| Hide { id: "A".into(), ws: 1, raw, held: false };
    assert_eq!(out, [not_held(40), not_held(80)], "top first, onto workspace 1, counted apart from held ones");
    let read = || -> Vec<HWND> { panic!("windows read on an unknown layout") };
    assert!(follow_hides("A", 1, true, read, window_of(10), &pinned, &held).is_empty());
}

#[test]
fn a_held_window_of_a_removed_workspace_moves_to_the_last_one_so_resume_still_hides_it() {
    let mut monitor = Monitor::with_workspaces(4);
    monitor.held[3].push((30, 3));
    monitor.held[1].push((10, 1));
    assert!(monitor.set_workspace_count(2).is_empty());
    assert_eq!(monitor.held, vec![vec![], vec![(10, 1), (30, 3)]]);
    monitor.set_workspace_count(5);
    assert_eq!(monitor.held.len(), 5, "held keeps one list per workspace, like hidden");
}

#[test]
fn a_held_line_reads_back_with_pid_and_fingerprint_so_a_start_adopts_it() {
    let spot = crate::ws::tests::spot(-1920, 'x');
    let line = held_line("DEL-4123-ABC", 2, 77, 44, &spot.text(), &fp_text(&Fp { app: "a.exe".into(), class: "c".into(), title: "t".into() }, true));
    let lines = parse_state(&format!("L 1a 1700000000\nZ\n{line}"), |_| None);
    assert_eq!(lines[1], Line::Z);
    let fp = Some(Fp { app: "a.exe".into(), class: "c".into(), title: "t".into() });
    assert_eq!(lines[2], Line::H { id: "DEL-4123-ABC".into(), ws: 2, raw: 77, pid: 44, spot: Some(spot), fp });
}

#[test]
fn a_held_window_gets_no_view_line_so_a_restore_never_matches_it_twice() {
    let state = State::default();
    let (listed, held): (HashSet<isize>, HashSet<isize>) = ([1].into(), [2].into());
    assert!(!needs_view_line(&state, 1, &listed, &held), "hidden: its W line");
    assert!(!needs_view_line(&state, 2, &listed, &held), "held: its H line");
    assert!(needs_view_line(&state, 3, &listed, &held), "an ordinary window in view");
}

#[test]
fn only_a_paused_file_holds_its_windows_so_a_z_line_deleted_by_hand_never_hides_a_window_you_see() {
    let held_line_text = "H DEL-4123-ABC 2 77 44 0 0 10 10 n\ta\tc\tt\n";
    let read = |text: &str| held_in(&parse_state(text, |_| None));
    let (paused, held) = read(&format!("L 1a 1700000000\nZ\n{held_line_text}H DEL-4123-ABC 1 78 45 0 0 10 10 n\n"));
    assert!(paused);
    let got: Vec<(&str, usize, isize, u32)> = held.iter().map(|x| (x.0.as_str(), x.1, x.2, x.3)).collect();
    assert_eq!(got, [("DEL-4123-ABC", 2, 77, 44)], "a line with no fingerprint can't be matched to its window");
    assert_eq!(read(&format!("L 1a 1700000000\n{held_line_text}")), (false, vec![]), "Z deleted by hand: running, nothing held");
    assert_eq!(read(&format!("L 1a 1700000000\n{held_line_text}Z\n")).1.len(), 1, "wherever the Z sits");
}

#[test]
fn rescue_while_paused_shows_cloaked_held_windows_and_keeps_the_pause_for_the_next_start() {
    let text = "L 1a 1700000000\nZ\nM DEL 2 0 0 100 100\tDell\n\
        H DEL 1 100 7 0 0 10 10 n\ta\tc\tt\n\
        H DEL 0 200 8 0 0 10 10 n\ta\tc\tt\n\
        W DEL 1 300 9 0 0 10 10 n\ta\tc\tt\n";
    let (out, shown, left) = rescued(text, |raw, _| match raw {
        100 => Some(true),
        200 => None,
        _ => Some(true),
    });
    assert_eq!((shown, left), (2, 0));
    assert_eq!(out, "L 1a 1700000000\nZ\nM DEL 2 0 0 100 100\tDell\nH DEL 1 100 7 0 0 10 10 n\ta\tc\tt\nH DEL 0 200 8 0 0 10 10 n\ta\tc\tt\n");
}

#[test]
fn rescue_without_a_pause_resets_the_shown_workspace_as_before_pause_existed() {
    let (out, ..) = rescued("M DEL 2 0 0 100 100\tDell\n", |_, _| None);
    assert_eq!(out, "M DEL 0 0 0 100 100\tDell\n");
}

#[test]
fn the_start_reminder_waits_for_input_after_the_start_so_you_are_looking_when_it_shows() {
    assert!(!reminder_due(5000, 4000, true, false), "input before the start");
    assert!(!reminder_due(5000, 5000, true, false), "the start's own tick");
    assert!(reminder_due(5000, 5001, true, false));
    assert!(reminder_due(u32::MAX - 10, 20, true, false), "input after the tick count wrapped");
    assert!(!reminder_due(20, u32::MAX - 10, true, false), "input from before a wrap is old");
    assert!(!reminder_due(5000, 6000, false, false), "resumed first");
    assert!(!reminder_due(5000, 6000, true, true), "full screen on the screen under the mouse");
}
