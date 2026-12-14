use super::*;
use crate::settings::ALT;
use crate::settings_page::cards::hand_edit_line;

#[test]
fn a_value_off_the_grid_steps_onto_the_grid_not_one_step_from_the_odd_value() {
    assert_eq!(stepped(555, 0, 5000, 50, false), 550);
    assert_eq!(stepped(555, 0, 5000, 50, true), 600);
    assert_eq!(stepped(550, 0, 5000, 50, true), 600);
    assert_eq!(stepped(550, 0, 5000, 50, false), 500);
}

#[test]
fn a_stepper_stays_in_range_so_it_never_writes_a_value_the_parser_would_reset() {
    assert_eq!(stepped(0, 0, 5000, 50, false), 0);
    assert_eq!(stepped(5000, 0, 5000, 50, true), 5000);
    assert_eq!(stepped(5, 5, 50, 1, false), 5);
    assert_eq!(stepped(1000, 0, 1000, 50, true), 1000, "the overview's fade time");
}

#[test]
fn every_row_round_trips_through_the_file_so_a_typo_in_a_key_or_word_never_saves_what_des_k_ignores() {
    for row in ROWS {
        let d = value(&DEFAULTS, row.key);
        let v = match row.kind {
            Kind::Toggle | Kind::Pair(..) => 1 - d,
            Kind::Step { lo, hi, .. } => if d == hi { lo } else { hi },
            Kind::Choice(words) => (d + 1) % words.len() as i64,
            Kind::Ladder(ladder) => if d == ladder[0] { ladder[1] } else { ladder[0] },
        };
        let text = settings::edit::edit_for_test(row.key, file_value(row, v));
        let (s, warn) = settings::parse::parse_for_test(&text);
        assert!(warn.is_empty(), "{}: {warn:?}", row.key);
        assert_eq!(value(&s, row.key), v, "{}", row.key);
    }
}

#[test]
fn greyed_rows_name_every_reason_and_keep_their_value() {
    let mut s = Settings::default();
    assert_eq!(unused(&s, "overview.fade_ms"), vec![Why::AnimationNone]);
    assert!(unused(&s, "indicator.fade_ms").is_empty());
    s.fastest = true;
    assert_eq!(unused(&s, "overview.fade_ms"), vec![Why::AnimationNone, Why::Skip]);
    assert_eq!(unused(&s, "indicator.fade_ms"), vec![Why::Skip]);
    s.fastest = false;
    s.overview_animation = settings::Animation::Fade;
    assert!(unused(&s, "overview.fade_ms").is_empty());
    s.indicator_enabled = false;
    assert_eq!(unused(&s, "indicator.style"), vec![Why::IndicatorOff]);
    assert_eq!(unused(&s, "indicator.screen_name"), vec![Why::IndicatorOff], "show screen name greys with the indicator");
    s.indicator_enabled = true;
    assert!(unused(&s, "indicator.screen_name").is_empty());
    s.indicator_style = settings::Style::Dots;
    assert_eq!(unused(&s, "indicator.screen_name"), vec![Why::Dots], "the dots style shows no names");
    assert_eq!(value(&s, "indicator.screen_name"), 1, "greyed, it keeps its value");
}

#[test]
fn dim_reads_off_at_zero_or_a_percent_on_its_row_and_in_a_hand_edit_line() {
    let r = find_row("wallpaper.dim").unwrap();
    assert_eq!((shown(r, 0), shown(r, 40)), ("Off".to_string(), "40%".to_string()));
    assert_eq!(hand_edit_line("wallpaper.dim", "0", "40"), "Dim pictures: Off → 40%");
    assert_eq!(hand_edit_line("wallpaper.dim", "30", "40"), "Dim pictures: 30 → 40%");
    assert_eq!(hand_edit_line("wallpaper.fit", "fill", "center"), "Fit: Fill → Center");
    assert_eq!((stepped(42, 0, 80, 5, true), stepped(42, 0, 80, 5, false)), (45, 40));
    let mut s = Settings::default();
    assert!(unused(&s, "wallpaper.transition").is_empty());
    s.fastest = true;
    assert_eq!(unused(&s, "wallpaper.transition"), vec![Why::Skip]);
}

#[test]
fn each_kind_of_log_line_gets_a_plain_title_so_a_problem_never_shows_only_des_ks_log_words() {
    let s = Settings::default();
    let p = |m: &str| {
        let key = m.split_once(": ").map_or("", |(k, _)| k);
        Problem { key: if key.contains(' ') { String::new() } else { key.to_string() }, message: m.to_string() }
    };
    assert_eq!(plain_title(&p("unknown key workspace, ignored"), &s), "“workspace” isn't a setting, so des-k skips it");
    assert_eq!(plain_title(&p("indicator.hold_ms: expected a whole number, got a string, using default 550"), &s), "des-k can't use this value, so it uses 550 ms");
    assert_eq!(plain_title(&p("overview.fade_ms: 1500 is not between 0 and 1000, using default 250"), &s), "des-k can't use this value, so it uses 250 ms");
    assert_eq!(plain_title(&p("fastest: expected true or false, got a string, using default false"), &s), "des-k can't use this value, so Skip animations is off");
    assert_eq!(plain_title(&p("shortcuts: Win+F is in both finder and overview, overview turned off"), &s), "Win F was set for both Find a window and Open overview, so Open overview has no key now");
    assert_eq!(plain_title(&p("gesture rule 3: fingers = 5, not 3 or 4, skipped"), &s), "Gesture rule 3 can't be used, so des-k skips it");
    assert!(!plain_title(&p("something new des-k says"), &s).is_empty());
}

#[test]
fn every_problem_has_a_section_or_goes_to_notes_so_none_is_lost() {
    assert_eq!(section_of_problem_key("indicator.hold_ms"), Some(Section::Indicator));
    assert_eq!(section_of_problem_key("shortcuts"), Some(Section::Shortcuts));
    assert_eq!(section_of_problem_key("copilot_as_right_ctrl"), Some(Section::Shortcuts));
    assert_eq!(section_of_problem_key("fastest"), Some(Section::Motion));
    assert_eq!(section_of_problem_key("gesture"), Some(Section::Touchpad));
    assert_eq!(section_of_problem_key(""), None, "unknown keys and gesture rule N go to Notes");
}

#[test]
fn windows_key_is_drawn_first_but_maps_back_to_its_index_in_the_file() {
    let mut s = Settings::default();
    let win_f = Combo { mods: WIN, vk: 0x46 };
    let mine = Combo { mods: WIN | ALT, vk: 0x46 };
    s.finder = vec![mine, win_f];
    let sh = shortcut("shortcuts.finder").unwrap();
    assert_eq!(file_indexes_in_drawn_order(&s, sh), vec![1, 0]);
    assert!(holds_its_windows_key(&s, sh));
    s.finder = vec![mine];
    assert!(!holds_its_windows_key(&s, sh));
    assert_eq!(file_indexes_in_drawn_order(&s, sh), vec![0]);
}

#[test]
fn a_windows_key_another_action_holds_names_that_action() {
    let s = Settings { overview: vec![], finder: vec![Combo { mods: WIN, vk: 0x46 }, Combo { mods: WIN, vk: 0x09 }], ..Default::default() };
    let sh = shortcut("shortcuts.overview").unwrap();
    assert_eq!(holder_of_its_windows_key(&s, sh), Some("Find a window"));
}
