use super::*;
use crate::settings_page::choosers::chooser_lines;
use crate::settings_page::tests::{fake_apps, fake_win, loaded};

#[test]
fn app_rules_write_one_thing_each_and_read_back_as_the_rule_the_page_showed() {
    let file = "[apps]\n# mine\n";
    let added = settings::edit::apply_for_test(file, &app_edit("slack.exe", AppChange::Add(2, Some("DEL-1".into()))));
    assert_eq!(added, "[apps]\n\"slack.exe\" = { workspace = 3, screen = \"DEL-1\" }\n# mine\n", "it goes right under [apps] and the comment stays after it");
    let rule = |text: &str| settings::parse::parse_for_test(text).0.apps;
    let moved = settings::edit::apply_for_test(&added, &app_edit("slack.exe", AppChange::Ws(0)));
    assert_eq!(rule(&moved), vec![("slack.exe".to_string(), settings::Rule { workspace: 0, screen: Some("DEL-1".into()) })]);
    let other = settings::edit::apply_for_test(&moved, &app_edit("slack.exe", AppChange::Screen(Some("internal".into()))));
    assert!(other.contains("screen = \"internal\""), "{other}");
    let any = settings::edit::apply_for_test(&other, &app_edit("slack.exe", AppChange::Screen(None)));
    assert_eq!(rule(&any), vec![("slack.exe".to_string(), settings::Rule { workspace: 0, screen: None })]);
    let gone = settings::edit::apply_for_test(&any, &app_edit("slack.exe", AppChange::Remove));
    assert_eq!(gone, file, "the last rule leaves [apps] for the next");
    let bare = settings::edit::apply_for_test(file, &app_edit("spotify.exe", AppChange::Add(0, None)));
    assert!(bare.contains("\"spotify.exe\" = { workspace = 1 }\n"), "added with no screen when its window's screen isn't plugged in: {bare}");
}

#[test]
fn app_rows_say_why_a_rule_waits_or_is_skipped_and_add_lists_only_apps_with_no_rule() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
    let s = loaded("[apps]\n\"slack.exe\" = { workspace = 6 }\n\"olk.exe\" = { workspace = 1, screen = \"LG-2\" }\n\"code.exe\" = { workspace = 1, screen = \"GSM-9\" }\n\"msedge.exe\" = { workspace = 2, screen = \"internal\" }\n");
    let notes: Vec<Option<(String, bool)>> = s.apps.iter().map(|(_, r)| app_note_and_is_warning(&w.pics.view, s, r)).collect();
    assert_eq!(notes, vec![
        Some(("Waits on Built-in display, DELL U2720Q: fewer workspaces".to_string(), false)),
        Some(("Screen not plugged in, windows wait on the main display".to_string(), false)),
        Some(("des-k hasn't seen this screen yet".to_string(), true)),
        None,
    ]);
    fake_apps(&mut w, false);
    let add: Vec<String> = chooser_lines(&w, s, Ctl::AppAdd).0.into_iter().map(|c| c.name).collect();
    assert_eq!(add, ["Calculator", "Terminal"]);
    let (lines, cur) = chooser_lines(&w, s, Ctl::AppWs(0));
    assert_eq!((lines.len(), cur), (5, None), "its 4 workspaces then Leave alone, and a workspace past the count is never offered or chosen");
    let screens: Vec<(String, String)> = chooser_lines(&w, s, Ctl::AppScreen(2)).0.into_iter().map(|c| (c.name, c.side)).collect();
    let want = [("Any screen", "Where it opens"), ("Built-in display", ""), ("DELL U2720Q", ""), ("LG 27UL850", "Not plugged in"), ("GSM-9", "Not seen yet")];
    assert_eq!(screens, want.map(|(a, b)| (a.to_string(), b.to_string())));
}

#[test]
fn app_rules_wait_by_their_screens_own_count_and_a_rule_with_no_screen_names_only_the_plugged_in_screens_it_waits_on() {
    let w = fake_win(ui::LIGHT, 1.0);
    let s = loaded("workspaces = 6\n[workspaces_per_screen]\n\"internal\" = 2\n[apps]\n\"a.exe\" = { workspace = 3, screen = \"internal\" }\n\"b.exe\" = { workspace = 3 }\n\"c.exe\" = { workspace = 2 }\n\"d.exe\" = { workspace = 3, screen = \"DEL-A0F5-1234\" }\n");
    let notes: Vec<Option<(String, bool)>> = s.apps.iter().map(|(_, r)| app_note_and_is_warning(&w.pics.view, s, r)).collect();
    assert_eq!(notes, vec![
        Some(("Waits: Built-in display has 2 workspaces".to_string(), false)),
        Some(("Waits on Built-in display: fewer workspaces".to_string(), false)),
        None,
        None,
    ]);
    assert_eq!((chooser_lines(&w, s, Ctl::AppWs(0)).0.len(), chooser_lines(&w, s, Ctl::AppWs(1)).0.len()), (3, 7), "its screen's own count, or the highest with none, then Leave alone");
}

#[test]
fn an_app_left_alone_is_a_row_after_the_rules_that_writes_and_reads_back_as_shown_keeping_your_comment() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    fake_apps(&mut w, false);
    let s = loaded("workspaces = 4\n[apps]\n\"slack.exe\" = { workspace = 2, screen = \"DEL-1\" }\n\"Code.exe\" = \"alone\"\n");
    let rows: Vec<(String, bool)> = app_rows(s).into_iter().map(|(k, r)| (k.clone(), r.is_none())).collect();
    assert_eq!(rows, [("slack.exe".to_string(), false), ("code.exe".to_string(), true)]);
    let (lines, cur) = chooser_lines(&w, s, Ctl::AppWs(1));
    assert_eq!((lines.last().map(|c| c.name.as_str()), lines.len(), cur), (Some(LEAVE_ALONE), 5, Some(4)));
    assert!(chooser_lines(&w, s, Ctl::AppScreen(1)).0.is_empty(), "a row left alone has no screen menu");
    let add: Vec<String> = chooser_lines(&w, s, Ctl::AppAdd).0.into_iter().map(|c| c.name).collect();
    assert!(!add.contains(&"Visual Studio Code".to_string()), "{add:?}");

    let file = "[apps]\n# mine\n\"slack.exe\" = { workspace = 2, screen = \"DEL-1\" }\n";
    let parsed = |text: &str| settings::parse::parse_for_test(text).0;
    let quiet = settings::edit::apply_for_test(file, &app_edit("slack.exe", AppChange::LeaveAlone));
    assert!(quiet.contains("# mine\n\"slack.exe\" = \"alone\"\n"), "{quiet}");
    assert!(parsed(&quiet).apps.is_empty() && parsed(&quiet).alone.contains("slack.exe"));
    let back = settings::edit::apply_for_test(&quiet, &app_edit("slack.exe", AppChange::Add(0, None)));
    assert_eq!(parsed(&back).apps, vec![("slack.exe".to_string(), settings::Rule { workspace: 0, screen: None })], "a workspace on a row left alone writes a rule for any screen");
    assert!(parsed(&back).alone.is_empty());
    let gone = settings::edit::apply_for_test(&quiet, &app_edit("slack.exe", AppChange::Remove));
    assert_eq!(gone, "[apps]\n", "a comment right above a key is that key's, so it goes with it");
}
