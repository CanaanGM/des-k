use super::*;
use crate::ws::tests::{spot, with_hidden};
use std::cell::RefCell;

fn into_gap(from: (&str, usize), to: (&str, usize)) -> Rearrange {
    Rearrange::into_gap(from, to).unwrap()
}

fn order_after(rearrange: &Rearrange, id: &str, screens: &[(&'static str, usize)]) -> Vec<String> {
    let mut landed: Vec<(usize, String)> = screens
        .iter()
        .flat_map(|&(screen, count)| (0..count).map(move |workspace| (screen, workspace)))
        .map(|(screen, workspace)| (rearrange.new_place(screen, workspace), format!("{screen}{}", workspace + 1)))
        .filter(|((new_id, _), _)| new_id == id)
        .map(|((_, new), was)| (new, was))
        .collect();
    landed.sort();
    assert!(landed.iter().enumerate().all(|(i, (new, _))| i == *new), "no number is skipped or used twice: {landed:?}");
    landed.into_iter().map(|(_, was)| was).collect()
}

const FOUR_AND_THREE: [(&str, usize); 2] = [("L", 4), ("R", 3)];

#[test]
fn a_workspace_dropped_on_another_screen_leaves_its_own_and_lands_in_the_gap_so_4_and_3_become_3_and_4() {
    let moved = into_gap(("L", 1), ("R", 2));
    assert_eq!(order_after(&moved, "L", &FOUR_AND_THREE), ["L1", "L3", "L4"]);
    assert_eq!(order_after(&moved, "R", &FOUR_AND_THREE), ["R1", "R2", "L2", "R3"]);
    let to_the_front = into_gap(("R", 2), ("L", 0));
    assert_eq!(order_after(&to_the_front, "L", &FOUR_AND_THREE), ["R3", "L1", "L2", "L3", "L4"]);
    let to_the_end = into_gap(("L", 0), ("R", 3));
    assert_eq!(order_after(&to_the_end, "R", &FOUR_AND_THREE), ["R1", "R2", "R3", "L1"]);
}

#[test]
fn a_workspace_dropped_on_its_own_screen_lands_in_the_gap_you_saw_whichever_way_it_went() {
    assert_eq!(order_after(&into_gap(("L", 0), ("L", 3)), "L", &[("L", 4)]), ["L2", "L3", "L1", "L4"]);
    assert_eq!(order_after(&into_gap(("L", 3), ("L", 1)), "L", &[("L", 4)]), ["L1", "L4", "L2", "L3"]);
    assert_eq!(order_after(&into_gap(("L", 1), ("L", 4)), "L", &[("L", 4)]), ["L1", "L3", "L4", "L2"]);
}

#[test]
fn a_drop_in_a_gap_beside_itself_changes_nothing() {
    assert_eq!(Rearrange::into_gap(("L", 1), ("L", 1)), None);
    assert_eq!(Rearrange::into_gap(("L", 1), ("L", 2)), None);
    assert!(Rearrange::into_gap(("L", 1), ("R", 1)).is_some());
}

#[test]
fn undoing_brings_every_workspace_back_to_its_number() {
    for to in ["L", "R"] {
        for (workspace, gap) in (0..4).flat_map(|workspace| (0..=3).map(move |gap| (workspace, gap))) {
            let Some(rearrange) = Rearrange::into_gap(("L", workspace), (to, gap)) else { continue };
            for (id, count) in FOUR_AND_THREE {
                for before in 0..count {
                    let (new_id, new) = rearrange.new_place(id, before);
                    assert_eq!(rearrange.undone().new_place(&new_id, new), (id.to_string(), before), "{rearrange:?}");
                }
            }
        }
    }
}

#[test]
fn a_screen_never_goes_under_2_or_over_9_and_reordering_is_always_allowed() {
    let across = into_gap(("L", 0), ("R", 0));
    let counts = |l: usize, r: usize| move |id: &str| if id == "L" { l } else { r };
    assert_eq!(across.refused(counts(2, 4)), Some(Refused::LeavesTooFew));
    assert_eq!(across.refused(counts(4, 9)), Some(Refused::TargetIsFull));
    assert_eq!(across.refused(counts(3, 8)), None);
    assert_eq!(into_gap(("L", 0), ("L", 2)).refused(counts(2, 9)), None);
}

fn two_screens() -> State {
    let mut state = State::default();
    state.monitors.insert("L".into(), with_hidden(1, &[&[10], &[], &[30, 31], &[40]]));
    state.monitors.insert("R".into(), with_hidden(2, &[&[50], &[60], &[]]));
    state
}

fn hidden(state: &State, id: &str) -> Vec<WindowsTopFirst> {
    state.monitors[id].hidden.clone()
}

#[test]
fn hidden_windows_go_with_their_workspace_and_both_screens_keep_showing_what_they_showed() {
    let mut state = two_screens();
    renumber(&mut state, &into_gap(("L", 2), ("R", 0)));
    assert_eq!(hidden(&state, "L"), vec![vec![10], vec![], vec![40]]);
    assert_eq!(hidden(&state, "R"), vec![vec![30, 31], vec![50], vec![60], vec![]]);
    assert_eq!((state.monitors["L"].active, state.monitors["R"].active), (1, 3));
    assert_eq!((state.monitors["L"].held.len(), state.monitors["R"].held.len()), (3, 4));
}

#[test]
fn a_moved_workspace_keeps_the_order_of_its_taskbar_buttons_under_its_new_number_and_screen() {
    let mut state = two_screens();
    state.taskbar_order = vec![50, 31, 30, 10];
    renumber(&mut state, &into_gap(("L", 2), ("R", 0)));
    for raw in [31, 30] {
        claim(&mut state, raw, "you moved its workspace");
    }
    assert_eq!(state.monitors["R"].hidden[0], [30, 31], "stacked top first");
    assert_eq!(in_taskbar_order(&state.taskbar_order, &state.monitors["R"].hidden[0]), [31, 30]);
}

#[test]
fn dragging_the_shown_workspace_away_shows_the_one_that_takes_its_place_or_the_new_last() {
    let mut state = two_screens();
    renumber(&mut state, &into_gap(("L", 1), ("R", 3)));
    assert_eq!((state.monitors["L"].active, state.monitors["R"].active), (1, 2));
    let mut state = two_screens();
    renumber(&mut state, &into_gap(("R", 2), ("L", 0)));
    assert_eq!((state.monitors["R"].active, state.monitors["L"].active), (1, 2));
}

#[test]
fn reordering_keeps_the_shown_workspace_shown_under_its_new_number() {
    let mut state = two_screens();
    renumber(&mut state, &into_gap(("L", 1), ("L", 4)));
    assert_eq!(state.monitors["L"].active, 3);
    assert_eq!(hidden(&state, "L"), vec![vec![10], vec![30, 31], vec![40], vec![]]);
}

#[test]
fn going_back_reaches_the_same_workspace_after_its_number_changed_and_never_one_that_left() {
    let left_a_moment_ago = |workspace: usize| {
        let mut state = two_screens();
        state.monitors.get_mut("L").unwrap().last_switch = Some((Instant::now(), workspace));
        renumber(&mut state, &into_gap(("L", 2), ("R", 0)));
        state.monitors["L"].back_target(3)
    };
    assert_eq!(left_a_moment_ago(3), Some(2));
    assert_eq!(left_a_moment_ago(2), None);
}

#[test]
fn windows_waiting_for_their_screen_or_a_restore_find_their_workspace_under_its_new_number() {
    let mut state = two_screens();
    let away = |ws: usize| Away { home: "L".into(), ws, spot: spot(0, 'n'), pinned: false, pid: 1 };
    state.away.extend([(70, away(2)), (71, away(3))]);
    let entry = |ws: usize| Entry { screen_id: "L".into(), ws: Some(ws), pin: false, away: false, spot: None, fp: Fp { app: "a.exe".into(), class: "c".into(), title: "t".into() } };
    let saved = vec![entry(2), entry(3), entry(7)];
    state.running_restore = Some(Restore { saved, pending: vec![0, 1, 2], resolved: HashSet::new(), unclear_logged: HashSet::new(), app_and_class: HashMap::new(), deadline: Instant::now(), hidden: 0, kept: 0 });
    renumber(&mut state, &into_gap(("L", 2), ("R", 1)));
    let place = |away: &Away| (away.home.clone(), away.ws);
    assert_eq!((place(&state.away[&70]), place(&state.away[&71])), (("R".into(), 1), ("L".into(), 2)));
    let restored: Vec<(String, Option<usize>)> = state.running_restore.unwrap().saved.into_iter().map(|entry| (entry.screen_id, entry.ws)).collect();
    assert_eq!(restored, [("R".into(), Some(1)), ("L".into(), Some(2)), ("L".into(), Some(7))], "a workspace the screen no longer had stays unmatched");
}

#[test]
fn a_change_that_could_not_be_saved_leaves_every_list_as_it_was() {
    let mut state = two_screens();
    let (rearrange, in_view) = (into_gap(("L", 1), ("R", 0)), [HWND(20 as *mut _)]);
    state.monitors.get_mut("L").unwrap().last_switch = Some((Instant::now(), 1));
    let before = shown_and_left(&mut state, &rearrange);
    renumber(&mut state, &rearrange);
    list_only_there(&mut state, &[("R".into(), 0, 20)]);
    put_back(&mut state, &rearrange, before, &in_view);
    let untouched = two_screens();
    assert_eq!((hidden(&state, "L"), hidden(&state, "R")), (hidden(&untouched, "L"), hidden(&untouched, "R")));
    assert_eq!((state.monitors["L"].active, state.monitors["R"].active), (1, 2));
    assert_eq!(state.monitors["L"].last_switch.map(|(_, left)| left), Some(1));
}

fn landing(hidden: bool, hides: bool, carries: bool, shows: bool) -> (Landed, String) {
    let steps = RefCell::new(Vec::new());
    let step = |name: &'static str, works: bool| {
        steps.borrow_mut().push(name);
        works
    };
    let landed = cross(hidden, || step("hide", hides), || step("carry", carries), || step("show", shows));
    (landed, steps.into_inner().join(" "))
}

#[test]
fn a_window_in_view_hides_before_it_moves_so_it_never_flashes_on_the_other_screen() {
    assert_eq!(landing(false, true, true, true), (Landed::Moved, "hide carry".into()));
    assert_eq!(landing(true, true, true, true), (Landed::Moved, "carry".into()));
}

#[test]
fn a_window_that_cannot_move_comes_into_view_on_its_own_screen_so_none_is_lost_halfway() {
    assert_eq!(landing(false, false, true, true), (Landed::StayedInView, "hide".into()));
    assert_eq!(landing(false, true, false, true), (Landed::StayedInView, "hide carry show".into()));
    assert_eq!(landing(true, true, false, true), (Landed::StayedInView, "carry show".into()));
    assert_eq!(landing(true, true, false, false), (Landed::StayedHidden, "carry show".into()), "listed on the shown workspace, so a switch or a quit tries again");
}
