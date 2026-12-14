use super::*;
use crate::ws::tests::{rect, spot};

#[test]
fn rescue_keeps_the_line_of_a_window_it_could_not_show_so_quit_after_a_crash_never_loses_it() {
    let text = "L 1a2b 1700000000\nM DISPLAY1 2\n\
        W DISPLAY1 1 100 7\tapp\tclass\tshown\n\
        W DISPLAY1 2 200 8\tapp\tclass\tstuck\n\
        W DISPLAY1 1 300 9\tapp\tclass\tclosed\n\
        W DISPLAY1 1 0 0\tapp\tclass\tpending\n\
        V DISPLAY1\tapp\tclass\tvisible\n";
    let mut asked = Vec::new();
    let (out, shown, left) = rescued(text, |raw, pid| {
        asked.push((raw, pid));
        match raw {
            100 => Some(true),
            200 => Some(false),
            _ => None,
        }
    });
    assert_eq!((shown, left), (1, 1));
    assert_eq!(out, "L 1a2b 1700000000\nM DISPLAY1 0\nW DISPLAY1 2 200 8\tapp\tclass\tstuck\n");
    assert_eq!(asked, vec![(100, 7), (200, 8), (300, 9)], "a restore's hwnd 0 entry is no window to show");
}

#[test]
fn an_old_state_file_upgrades_to_screen_ids_so_upgrading_while_docked_keeps_the_layout() {
    let text = "M DISPLAY1 2\nM DISPLAY9 1\nW DISPLAY1 1 100 7\ta\tc\tt\nW DISPLAY9 0 200 8\ta\tc\tu\nV DISPLAY9\ta\tc\tv\nP DISPLAY1 300 9\ta\tc\tp\n";
    let upgrade_display1 = |dev: &str| (dev == "DISPLAY1").then(|| "DEL-1".to_string());
    let fp = |t: &str| Some(Fp { app: "a".into(), class: "c".into(), title: t.into() });
    assert_eq!(parse_state(text, upgrade_display1), vec![
        Line::M { id: "DEL-1".into(), active: 2, area: RECT::default(), name: String::new() },
        Line::W { id: "DEL-1".into(), ws: 1, raw: 100, pid: 7, spot: None, fp: fp("t") },
        Line::W { id: "DISPLAY9".into(), ws: 0, raw: 200, pid: 8, spot: None, fp: fp("u") },
        Line::P { id: "DEL-1".into(), raw: 300, pid: 9, spot: None, fp: fp("p") },
    ]);
}

#[test]
fn every_line_save_writes_reads_back_so_an_away_window_goes_home_after_a_crash() {
    let away = Away { home: "DEL-4123-ABC".into(), ws: 2, spot: spot(-1920, 'x'), pinned: true, pid: 44 };
    let text = format!(
        "M DEL-4123-ABC 1 0 0 2560 1400\tDELL U2720Q\nA {} 2 77 44 {} 1\ta\tc\tt\nV internal {}\ta\tc\tv\n",
        away.home,
        away.spot.text(),
        Spot { rect: RECT::default(), state: 'n' }.text()
    );
    let lines = parse_state(&text, |_| None);
    assert_eq!(lines[0], Line::M { id: "DEL-4123-ABC".into(), active: 1, area: rect(0, 0, 2560, 1400), name: "DELL U2720Q".into() });
    assert_eq!(lines[1], Line::A { raw: 77, away, fp: Some(Fp { app: "a".into(), class: "c".into(), title: "t".into() }) });
    assert!(matches!(&lines[2], Line::V { spot: None, .. }), "a zero size is a spot nobody knew");
}

#[test]
fn an_old_full_path_reads_back_as_its_file_name_so_an_older_layout_still_restores() {
    let spot_text = spot(0, 'n').text();
    let text = format!(
        "W DEL-1 2 0 0 {spot_text}\tc:\\users\\x\\appdata\\local\\programs\\microsoft vs code\\code.exe\tChrome_WidgetWin_1\tnotes.md\nA DEL-1 1 77 44 {spot_text} 0\tC:\\Windows\\notepad.exe\tNotepad\tt\n"
    );
    let lines = parse_state(&text, |_| None);
    let Line::W { fp: Some(saved), .. } = &lines[0] else { panic!("{:?}", lines[0]) };
    assert_eq!(saved.app, "code.exe");
    assert!(matches!(&lines[1], Line::A { fp: Some(fingerprint), .. } if fingerprint.app == "notepad.exe"));
    let entry = crate::restore::Entry { screen_id: "DEL-1".into(), ws: Some(2), pin: false, away: false, spot: None, fp: saved.clone() };
    let live = Fp { app: "code.exe".into(), class: "Chrome_WidgetWin_1".into(), title: "notes.md".into() };
    assert_eq!(crate::restore::pick(&[entry], &[0], &live, 1), crate::restore::Pick::Take(0));
}

#[test]
fn restore_off_keeps_no_title_but_a_whole_fingerprint_so_the_line_still_has_one() {
    let fingerprint = Fp { app: "code.exe".into(), class: "Chrome_WidgetWin_1".into(), title: "salary 2027.xlsx".into() };
    assert!(fp_text(&fingerprint, true).contains("salary"));
    let off = fp_text(&fingerprint, false);
    assert!(!off.contains("salary"));
    let line = format!("V DEL-1 {}{off}", spot(0, 'n').text());
    let read = parse_state(&line, |_| None);
    assert!(matches!(&read[..], [Line::V { fp: Some(Fp { app, class, title }), .. }] if app == "code.exe" && class == "Chrome_WidgetWin_1" && title.is_empty()));
}

#[test]
fn a_paused_save_reads_back_as_the_same_pause() {
    let (id, held, stuck): (&str, isize, isize) = ("DEL-4123-ABC", 0x7FFF_FFF0_0000, 0x7FFF_FFF1_0000);
    let pid = 4_000_000_000;
    let mut state = State { logon: Some((0x1a, 1_700_000_000)), paused: true, ..State::default() };
    let mut monitor = Monitor::with_workspaces(4);
    monitor.held[2].push((held, pid));
    monitor.hidden[1].push(stuck);
    state.monitors.insert(id.into(), monitor);
    state.spots.insert(held, (id.into(), spot(-756, 'n')));
    state.spots.insert(stuck, (id.into(), spot(0, 'n')));
    let fp = Fp { app: "code.exe".into(), class: "c".into(), title: String::new() };
    let saved = vec![crate::restore::Entry { screen_id: id.into(), ws: Some(3), pin: false, away: false, spot: Some(spot(500, 'n')), fp }];
    state.running_restore = Some(Restore {
        saved,
        pending: vec![0],
        resolved: HashSet::new(),
        unclear_logged: HashSet::new(),
        app_and_class: HashMap::new(),
        deadline: Instant::now(),
        hidden: 0,
        kept: 0,
    });

    let text = state_text(&mut state, true);

    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[..2], ["L 1a 1700000000", "Z"]);
    assert!(text.contains(&format!("\nW {id} 1 {stuck} ")), "the window that would not show keeps its W line:\n{text}");
    let (paused, back) = held_in(&parse_state(&text, |_| None));
    assert!(paused, "the next start comes up paused");
    let back: Vec<(&str, usize, isize, u32, Option<Spot>)> = back.iter().map(|x| (x.0.as_str(), x.1, x.2, x.3, x.4)).collect();
    assert_eq!(back, [(id, 2, held, pid, Some(spot(-756, 'n'))), (id, 3, 0, 0, Some(spot(500, 'n')))]);
}

#[test]
fn rescue_keeps_away_lines_since_their_screen_may_still_return() {
    let text = "M DEL-1 2 0 0 100 100\tDell\nA DEL-1 1 100 7 0 0 10 10 n 0\ta\tc\tt\n";
    let (out, shown, left) = rescued(text, |_, _| Some(true));
    assert_eq!((shown, left), (1, 0));
    assert_eq!(out, "M DEL-1 0 0 0 100 100\tDell\nA DEL-1 1 100 7 0 0 10 10 n 0\ta\tc\tt\n");
}

#[test]
fn a_start_clamps_lines_past_their_screens_count_to_its_last_workspace() {
    let away = |home: &str, ws: usize| Away { home: home.into(), ws, spot: spot(0, 'n'), pinned: false, pid: 1 };
    let mut lines = vec![
        Line::W { id: "internal".into(), ws: 4, raw: 1, pid: 1, spot: None, fp: None },
        Line::H { id: "internal".into(), ws: 3, raw: 2, pid: 1, spot: None, fp: None },
        Line::A { raw: 3, away: away("internal", 5), fp: None },
        Line::W { id: "DEL-1".into(), ws: 4, raw: 4, pid: 1, spot: None, fp: None },
        Line::A { raw: 5, away: away("DEL-1", 5), fp: None },
        Line::Z,
    ];
    clamp_lines(&mut lines, |id| if id == "internal" { 2 } else { 6 });
    let workspaces: Vec<usize> = lines.iter().filter_map(|l| match l {
        Line::W { ws, .. } | Line::H { ws, .. } => Some(*ws),
        Line::A { away, .. } => Some(away.ws),
        _ => None,
    }).collect();
    assert_eq!(workspaces, [1, 1, 1, 4, 5]);
}

#[test]
fn a_window_windows_showed_by_itself_is_listed_only_where_it_was_seen_so_it_never_shows_on_two_workspaces() {
    let mut state = State::default();
    state.monitors.insert("internal".into(), crate::ws::tests::with_hidden(0, &[&[], &[7, 8], &[]]));
    state.monitors.insert("other".into(), crate::ws::tests::with_hidden(0, &[&[], &[9]]));
    list_only_there(&mut state, &[("internal".into(), 0, 7), ("internal".into(), 0, 9), ("internal".into(), 0, 5)]);
    assert_eq!(state.monitors["internal"].hidden, vec![vec![7, 9, 5], vec![8], vec![]], "Alt+Tab showed 7 while des-k still listed it on workspace 2");
    assert_eq!(state.monitors["other"].hidden, vec![vec![], vec![]], "a window seen here leaves another screen's list too");
}
