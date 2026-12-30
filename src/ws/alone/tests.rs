use super::*;
use crate::ws::tests::{spot, with_hidden};

fn alone(keys: &[&str]) -> HashSet<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn teams_in_every_list_beside_one_hidden_slack() -> State {
    let mut state = State::default();
    let mut monitor = with_hidden(0, &[&[1, 100, 2], &[3]]);
    monitor.held[1].push((4, 40));
    monitor.minimized_by_show_desktop.push(5);
    state.monitors.insert("DEL-1".into(), monitor);
    state.hidden_by_restore_at.insert(6, Instant::now());
    state.last_stay_send = Some((7, Instant::now()));
    state.away.insert(8, Away { home: "DEL-2".into(), ws: 1, spot: spot(0, 'n'), pinned: false, pid: 80 });
    state.spots.insert(9, ("DEL-1".into(), spot(0, 'n')));
    state.pinned.insert(10);
    state.cached_app_names.insert((11, 110), "teams.exe".into());
    state.taskbar_order.push(16);
    state.flashed_while_hidden.insert(12);
    state.shown_once_while_rules_exist.insert((13, 130));
    state.moved_by_rule.insert(14, rules::RuleMoved { target: "DEL-1".into(), spot: spot(0, 'n'), until: Instant::now(), puts: 0 });
    state.hidden_by_rule.insert(15, rules::RuleHidden { at: Instant::now(), recloaks: 0, from: "DEL-1".into() });
    state
}

fn slack_or_teams(raw: isize) -> Option<String> {
    Some(if raw == 100 { "slack.exe" } else { "teams.exe" }.to_string())
}

#[test]
fn the_sweep_finds_a_listed_app_in_every_list_hidden_ones_top_first_so_nothing_behind_flashes() {
    let state = teams_in_every_list_beside_one_hidden_slack();
    let found: Vec<isize> = tracked_windows_of_apps_left_alone(&state, slack_or_teams, &alone(&["teams.exe"])).into_iter().map(|(raw, _)| raw).collect();
    assert_eq!(&found[..3], &[1, 2, 3], "hidden first, top first: {found:?}");
    let mut all = found.clone();
    all.sort();
    assert_eq!(all, (1..=16).collect::<Vec<_>>());
    assert!(tracked_windows_of_apps_left_alone(&state, slack_or_teams, &alone(&["zoom.exe"])).is_empty());
}

#[test]
fn a_dropped_window_is_in_no_list_and_every_other_stays_so_nothing_else_moves_or_shows() {
    let mut state = teams_in_every_list_beside_one_hidden_slack();
    let gone: HashSet<isize> = (1..=16).collect();
    forget(&mut state, &gone);
    assert!(tracked(&state).iter().all(|raw| !gone.contains(raw)), "{:?}", tracked(&state));
    assert_eq!(state.monitors["DEL-1"].hidden, vec![vec![100], vec![]]);
}

#[test]
fn a_frame_window_with_no_app_id_yet_stays_managed_until_its_key_is_known() {
    let state = teams_in_every_list_beside_one_hidden_slack();
    let found = tracked_windows_of_apps_left_alone(&state, |raw| (raw != 1).then(|| "teams.exe".to_string()), &alone(&["teams.exe"]));
    assert!(found.iter().all(|(raw, _)| *raw != 1), "{found:?}");
}

#[test]
fn a_running_restore_drops_entries_of_apps_left_alone_so_it_never_hides_their_reopened_windows() {
    let entry = |app: &str| crate::restore::Entry { screen_id: "DEL-1".into(), ws: Some(1), pin: false, away: false, spot: None, fp: crate::restore::Fp { app: app.into(), class: "C".into(), title: String::new() } };
    let restore = Restore {
        saved: vec![entry("teams.exe"), entry("slack.exe"), entry("microsoft.teams_8wekyb3d8bbwe!app"), entry("teams.exe")],
        pending: vec![0, 1, 2, 3],
        resolved: HashSet::new(),
        unclear_logged: HashSet::new(),
        app_and_class: HashMap::new(),
        deadline: Instant::now(),
        hidden: 0,
        kept: 0,
    };
    let mut state = State { running_restore: Some(restore), ..State::default() };
    assert_eq!(drop_entries(&mut state, &alone(&["teams.exe", "microsoft.teams_8wekyb3d8bbwe!app"])), 3);
    assert_eq!(state.running_restore.as_ref().map(|r| r.pending.clone()), Some(vec![1]));
}
