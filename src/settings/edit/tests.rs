use super::*;
use crate::settings::parse::{action, parse};

#[test]
fn screen_tables_come_and_go_whole_leaving_no_empty_header() {
    let at = |k: &str| vec!["indicator".to_string(), "screens".into(), "DEL-A1B2-12345".into(), k.into()];
    let one = edit_text(DEFAULT_FILE, &Edit::At(at("spot"), "top-right".into())).unwrap();
    assert!(one.contains("[indicator.screens.\"DEL-A1B2-12345\"]
spot = \"top-right\""), "{one}");
    assert!(!one.contains("[indicator.screens]"));
    let (s, w) = parse(&one);
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(s.indicator_screens["DEL-A1B2-12345"].spot, Some(Spot::TopRight));
    let two = edit_text(&one, &Edit::At(at("gap"), 40.into())).unwrap();
    let back = edit_text(&two, &Edit::Remove(at("gap"))).unwrap();
    assert_eq!(back, one);
    let gone = edit_text(&one, &Edit::Remove(at("spot"))).unwrap();
    assert_eq!(gone, DEFAULT_FILE);
    let whole = edit_text(&two, &Edit::Remove(at("spot")[..3].to_vec())).unwrap();
    assert_eq!(whole, DEFAULT_FILE);
    let colors = edit_text(DEFAULT_FILE, &Edit::At(vec!["colors".into(), "ws2".into()], "#123456".into())).unwrap();
    assert_eq!(parse(&colors).0.ws_colors[1], Some(0x123456));
}

#[test]
fn rule_keys_change_inside_their_inline_table_keeping_the_rest_of_the_line() {
    let file = "[apps]
# mine
\"Slack.exe\" = { workspace = 1, screen = \"GSM-1\" } # chat
";
    let at = |k: &str| vec!["apps".to_string(), "Slack.exe".into(), k.into()];
    let moved = edit_text(file, &Edit::At(at("workspace"), 3.into())).unwrap();
    assert_eq!(moved, "[apps]
# mine
\"Slack.exe\" = { workspace = 3, screen = \"GSM-1\" } # chat
");
    let any = edit_text(&moved, &Edit::Remove(at("screen"))).unwrap();
    assert_eq!(parse(&any).0.apps, vec![("slack.exe".to_string(), Rule { workspace: 2, screen: None })]);
    assert!(any.contains("# mine") && any.contains("# chat"), "{any}");
    let none = edit_text(&any, &Edit::Remove(at("screen")[..2].to_vec())).unwrap();
    assert_eq!(none, "[apps]
");
    assert!(parse(&none).0.apps.is_empty());
}

#[test]
fn first_run_seen_lands_above_the_first_table_or_toml_reads_it_as_a_shortcut() {
    let old = "# des-k settings.\n\nworkspaces = 4\nfastest = false\n\n# Your keys.\n[shortcuts]\nfinder = [\"Win+F\"]\n";
    let new = edit_text(old, &Edit::Value("first_run_seen", true.into())).unwrap();
    let (key, header, comment) = (new.find("first_run_seen = true").unwrap(), new.find("[shortcuts]").unwrap(), new.find("# Your keys.").unwrap());
    assert!(key < comment && comment < header, "{new}");
    assert_eq!(new.lines().find(|l| l.starts_with("first_run_seen")), Some("first_run_seen = true"));
    assert_eq!(parse(&new).0.first_run_seen, Some(true));
    assert_eq!(parse(&new).0.finder, Settings::default().finder);
}

#[test]
fn whats_new_seen_lands_above_the_first_table_or_toml_reads_it_as_a_shortcut() {
    let old = "workspaces = 4\nfirst_run_seen = true\n\n# Your keys.\n[shortcuts]\nfinder = [\"Win+F\"]\n";
    let new = edit_text(old, &Edit::Value("whats_new_seen", "0.9.0".into())).unwrap();
    assert!(new.find("whats_new_seen = \"0.9.0\"").unwrap() < new.find("# Your keys.").unwrap(), "{new}");
    let (s, warn) = parse(&new);
    assert_eq!((s.whats_new_seen, warn.len()), (Some(crate::update::Version(0, 9, 0)), 0));
}

#[test]
fn a_page_edit_changes_only_that_value_keeping_every_comment() {
    let edit = |name, value| edit_text(DEFAULT_FILE, &Edit::Value(name, value)).unwrap();
    let off = edit("indicator.enabled", toml_edit::Value::from(false));
    assert_eq!(off, DEFAULT_FILE.replacen("[indicator]\nenabled = true", "[indicator]\nenabled = false", 1));
    assert!(!parse(&off).0.indicator_enabled);
    let hold = edit("indicator.hold_ms", toml_edit::Value::from(600));
    assert_eq!(hold, DEFAULT_FILE.replacen("hold_ms = 550               # 0 to 5000", "hold_ms = 600               # 0 to 5000", 1));
    let top = edit("workspaces", toml_edit::Value::from(6));
    assert_eq!(top, DEFAULT_FILE.replacen("workspaces = 4              # 2 to 9", "workspaces = 6              # 2 to 9", 1));
    let added = edit_text("[indicator]\nenabled = true # mine\n", &Edit::Value("indicator.hold_ms", toml_edit::Value::from(100))).unwrap();
    assert_eq!(added, "[indicator]\nenabled = true # mine\nhold_ms = 100\n");
}

#[test]
fn a_combo_edit_changes_only_that_list_keeping_its_column() {
    let c = |mods, vk: u8| Combo { mods, vk: vk as u16 };
    let text = edit_text(DEFAULT_FILE, &Edit::Combos("shortcuts.finder", vec![c(WIN, b'F'), c(WIN | ALT, b'G')])).unwrap();
    assert_eq!(text, DEFAULT_FILE.replacen("finder = [\"Win+F\"]", "finder = [\"Win+F\", \"Win+Alt+G\"]", 1));
    assert_eq!(parse(&text).0.finder, [c(WIN, b'F'), c(WIN | ALT, b'G')]);
    let off = edit_text(DEFAULT_FILE, &Edit::Digits("shortcuts.jump", None)).unwrap();
    assert_eq!(off, DEFAULT_FILE.replacen("jump         = \"Win\"", "jump         = \"\"", 1));
    let on = edit_text(&off, &Edit::Digits("shortcuts.jump", Some(WIN | ALT))).unwrap();
    assert_eq!(parse(&on).0.jump, Some(WIN | ALT));
}

#[test]
fn a_pair_writes_both_entries_in_one_write_so_the_file_never_holds_the_clash() {
    let next = Combo { mods: WIN, vk: b'F' as u16 };
    let pair = Edit::Pair(Box::new(Edit::Combos("shortcuts.next", vec![next])), Box::new(Edit::Combos("shortcuts.finder", vec![])));
    let (s, warn) = parse(&edit_text(DEFAULT_FILE, &pair).unwrap());
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!((s.next, s.finder), (vec![next], vec![]));
}

#[test]
fn the_gesture_rewrite_over_the_default_map_changes_nothing() {
    let d = Settings::default();
    let map = full_map(|f, m, t| d.rule(f, m, t));
    assert_eq!(map, d.gestures);
    assert_eq!(edit_text(DEFAULT_FILE, &Edit::Gestures(map)).unwrap(), DEFAULT_FILE);
}

#[test]
fn the_gesture_rewrite_parses_back_with_none_for_a_row_without_a_rule() {
    let (hand, _) = parse("[[gesture]]\nfingers = 3\ntap = true\ndo = \"search\"\n");
    let combo = Action::Combo(Combo { mods: CTRL | SHIFT, vk: b'T' as u16 });
    let map = full_map(|f, m, t| match (f, m, t) {
        (4, Motion::Left, 2) => Some(combo),
        _ => hand.rule(f, m, t),
    });
    let text = edit_text("# mine\nworkspaces = 3\n", &Edit::Gestures(map.clone())).unwrap();
    assert!(text.starts_with("# mine\nworkspaces = 3\n"), "{text}");
    let (s, warn) = parse(&text);
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!(s.gestures, map);
    assert_eq!(s.rule(3, Motion::Tap, 1), Some(action("search").unwrap()));
    assert_eq!(s.rule(4, Motion::Left, 1), Some(Action::Nothing));
    assert_eq!(s.rule(4, Motion::Left, 2), Some(combo));
    assert_eq!(s.gestures.len(), 11);
}
