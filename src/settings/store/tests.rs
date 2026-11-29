use super::*;
use crate::settings::parse::{Problem, parse};

#[test]
fn a_save_frees_the_copy_it_replaced_once_no_reader_holds_it_so_saves_never_leak() {
    let cell = ArcSwap::from_pointee(Loaded { settings: Settings::default(), problems: Vec::new(), version: 0 });
    let held = Current(cell.load());
    let mut replaced = Vec::new();
    for i in 0..1000 {
        replaced.push(Arc::downgrade(&cell.load_full()));
        let (mut s, _) = parse("");
        s.twice_ms = 100 + i % 2;
        store_in(&cell, s, vec![Problem::new(format!("problem {i}"))]);
    }
    assert_eq!(cell.load().version, 1000);
    assert!(replaced[1..].iter().all(|w| w.upgrade().is_none()), "a replaced copy was never freed");
    assert!(replaced[0].upgrade().is_some(), "a copy was freed while a reader held it");
    assert_eq!((held.version(), held.twice_ms), (0, Settings::default().twice_ms));
    drop(held);
    assert!(replaced[0].upgrade().is_none(), "the held copy outlived its reader");
}

#[test]
fn get_before_load_gives_the_defaults() {
    assert_eq!(*get(), Settings::default());
    assert!(problems().is_empty());
    assert_eq!(get().version(), 0);
}

#[test]
fn every_setting_is_logged_by_name_once_so_the_change_log_can_compare_them_one_by_one() {
    let names: Vec<&str> = Settings::default().fields().into_iter().map(|(k, _)| k).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!((names.len(), unique.len()), (73, 73));
}

#[test]
fn app_rules_log_by_key_workspace_and_screen_id_never_a_path() {
    let (s, _) = parse("[apps]\n\"slack.exe\" = { workspace = 1, screen = \"GSM-1\" }\n\"spotify.exe\" = { workspace = 4 }\n");
    let line = s.fields().into_iter().find(|(k, _)| *k == "apps").map(|(_, v)| v);
    assert_eq!(line.as_deref(), Some("[slack.exe: 1 on GSM-1, spotify.exe: 4]"));
}

#[test]
fn wallpaper_change_lines_hold_keys_only_yet_a_new_picture_for_a_set_key_still_counts() {
    let (old, _) = parse("[wallpaper]\nws1 = \"forest.jpg\"\n");
    let (new, _) = parse("[wallpaper]\nws1 = \"desk.png\"\nws3 = \"tall.jpg\"\n");
    assert_eq!(diff(&old, &new, Source::File), [Change { key: "wallpaper", was: "[ws1]".into(), now: "[ws1, ws3]".into() }]);
    let (swapped, _) = parse("[wallpaper]\nws1 = \"desk.png\"\n");
    assert_eq!(diff(&old, &swapped, Source::File), [Change { key: "wallpaper", was: "[ws1]".into(), now: "[ws1]".into() }]);
    let (screen, _) = parse("[wallpaper]\nws1 = \"forest.jpg\"\n[wallpaper.screens.internal]\nws2 = \"desk.png\"\nws3 = \"\"\n");
    assert_eq!(diff(&old, &screen, Source::File), [Change { key: "wallpaper", was: "[ws1]".into(), now: "[ws1; screens: internal (ws2, ws3)]".into() }]);
    let (moved, _) = parse("[wallpaper]\nws1 = \"forest.jpg\"\n[wallpaper.screens.internal]\nws2 = \"tall.jpg\"\nws3 = \"\"\n");
    assert_eq!(diff(&screen, &moved, Source::File).len(), 1, "a new picture on one screen is a change");
}

#[test]
fn picture_look_says_nothing_about_you_so_it_logs_its_values() {
    let (old, _) = parse("[wallpaper]\nws1 = \"forest.jpg\"\n");
    let (new, _) = parse("[wallpaper]\nws1 = \"forest.jpg\"\nfit = \"fit\"\ntransition = \"fade\"\ndim = 40\n");
    let lines: Vec<(&str, String, String)> = diff(&old, &new, Source::File).into_iter().map(|c| (c.key, c.was, c.now)).collect();
    assert_eq!(lines, [("wallpaper.fit", "fill".into(), "fit".into()), ("wallpaper.transition", "instant".into(), "fade".into()), ("wallpaper.dim", "0".into(), "40".into())]);
}

#[test]
fn slideshow_settings_log_their_values() {
    let (old, _) = parse("[wallpaper]\n[wallpaper.intervals]\nws1 = 10\n");
    let (new, _) = parse("[wallpaper]\ninterval = 10\nshuffle = true\n[wallpaper.intervals]\nws3 = 5\n");
    let lines: Vec<(&str, String, String)> = diff(&old, &new, Source::File).into_iter().map(|c| (c.key, c.was, c.now)).collect();
    assert_eq!(lines, [
        ("wallpaper.interval", "30".into(), "10".into()),
        ("wallpaper.shuffle", "false".into(), "true".into()),
        ("wallpaper.intervals.ws1", "10".into(), "default".into()),
        ("wallpaper.intervals.ws3", "default".into(), "5".into()),
    ]);
}

#[test]
fn names_change_lines_hold_keys_only_yet_a_new_name_for_a_set_key_still_counts() {
    let (old, _) = parse("[names]\nws1 = \"Mail\"\n");
    let (new, _) = parse("[names]\nws1 = \"Post\"\nws2 = \"Code\"\n[names.screens.internal]\nscreen = \"Kitchen\"\nws2 = \"\"\n");
    let changes = diff(&old, &new, Source::File);
    assert_eq!(changes, [Change { key: "names", was: "[ws1]".into(), now: "[ws1, ws2; screens: internal (screen, ws2)]".into() }]);
    let (renamed, _) = parse("[names]\nws1 = \"Post\"\n");
    let changes = diff(&old, &renamed, Source::File);
    assert_eq!(changes.len(), 1);
    assert!(!format!("{changes:?}{new}").contains("Post") && !format!("{new}").contains("Kitchen"));
}
