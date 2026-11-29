use super::*;
use crate::settings_page::choosers::chooser_lines;
use crate::settings_page::rows::{SLIDESHOW_MINUTES_LADDER, ladder_step, minutes};
use crate::settings_page::tests::{edit_in_words, fake_win, loaded, picture_or_none};

#[test]
fn a_wallpaper_choice_writes_only_what_differs_from_what_the_row_follows_so_no_key_changes_nothing() {
    let s = loaded("[wallpaper]\nws1 = \"forest.jpg\"\n[wallpaper.screens.internal]\nws2 = \"city.jpg\"\nws3 = \"\"\n");
    let e = |screen: Option<&str>, k: usize, pick: &str| edit_in_words(wall_edit(s, screen, k, &picture_or_none(pick)));
    assert_eq!(e(None, 0, "forest.jpg"), "none");
    assert_eq!(e(None, 0, "desk.png"), "at wallpaper.ws1 = \"desk.png\"");
    assert_eq!(e(None, 0, ""), "remove wallpaper.ws1");
    assert_eq!(e(None, 3, ""), "none", "nothing there to take out");
    assert_eq!(e(Some("internal"), 0, "forest.jpg"), "none", "it follows that already");
    assert_eq!(e(Some("internal"), 0, ""), "at wallpaper.screens.internal.ws1 = \"\"");
    assert_eq!(e(Some("internal"), 0, "desk.png"), "at wallpaper.screens.internal.ws1 = \"desk.png\"");
    assert_eq!(e(Some("internal"), 1, "city.jpg"), "none");
    assert_eq!(e(Some("internal"), 1, ""), "remove wallpaper.screens.internal.ws2", "All screens has none for it");
    assert_eq!(e(Some("internal"), 2, ""), "remove wallpaper.screens.internal.ws3");
    assert_eq!(e(Some("internal"), 3, ""), "none");
    let own = "[wallpaper.screens.internal]\nws2 = \"city.jpg\"\n";
    let gone = settings::edit::apply_for_test(own, &wall_edit(loaded(own), Some("internal"), 1, &Pick::None).unwrap());
    assert!(!gone.contains("screens"), "{gone}");
    let (read, warn) = settings::parse::parse_for_test(&settings::edit::apply_for_test("", &wall_edit(loaded(""), Some("DEL#1.A"), 2, &picture_or_none("a b.png")).unwrap()));
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!(read.wall_name("DEL#1.A", 2), Some("a b.png"));
}

#[test]
fn a_wallpaper_row_reads_its_state_from_the_file_keys_alone_and_its_menu_checks_what_the_screen_shows() {
    let s = loaded("[wallpaper]\nws1 = \"forest.jpg\"\nws2 = \"gone.jpg\"\n[wallpaper.screens.internal]\nws2 = \"city.jpg\"\nws3 = \"\"\n");
    assert_eq!(wall_state_and_value(s, None, 0), (WallState::AllScreensRow, picture_or_none("forest.jpg")));
    assert_eq!(wall_state_and_value(s, Some("internal"), 0), (WallState::FollowsAllScreens, picture_or_none("forest.jpg")));
    assert_eq!(wall_state_and_value(s, Some("internal"), 1), (WallState::OwnEvenIfEqualToAllScreens, picture_or_none("city.jpg")));
    assert_eq!(wall_state_and_value(s, Some("internal"), 2), (WallState::WindowsWallpaperOnThisScreen, Pick::None));
    assert_eq!(wall_state_and_value(s, Some("internal"), 3), (WallState::FollowsAllScreens, Pick::None));
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.wall_files = vec!["city.jpg".into(), "desk.png".into(), "forest.jpg".into()];
    let (lines, cur) = chooser_lines(&w, s, Ctl::WallPick(0));
    let names: Vec<String> = lines.into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Windows wallpaper", "city.jpg", "desk.png", "forest.jpg", "Open folder"]);
    assert_eq!(cur, Some(3));
    assert_eq!(chooser_lines(&w, s, Ctl::WallPick(1)).1, None, "gone.jpg isn't in the folder");
    assert_eq!(chooser_lines(&w, s, Ctl::WallPick(3)).1, Some(0));
    w.wall_screen = Some("internal".into());
    assert_eq!(chooser_lines(&w, s, Ctl::WallPick(1)).1, Some(1), "the screen's own city.jpg");
}

#[test]
fn a_tick_writes_the_rows_pictures_as_one_plain_name_a_list_sorted_by_name_or_windows_wallpaper() {
    let text = "[wallpaper]\nws1 = \"forest.jpg\"\nws2 = [\"city.jpg\", \"desk.png\"]\nws4 = \"beach\"\n[wallpaper.screens.internal]\nws3 = \"dunes.jpg\"\n";
    let s = loaded(text);
    let e = |screen: Option<&str>, k: usize, f: &str| edit_in_words(wall_tick(s, screen, k, f));
    assert_eq!(e(None, 0, "desk.png"), "at wallpaper.ws1 = [\"desk.png\", \"forest.jpg\"]");
    assert_eq!(e(None, 0, "forest.jpg"), "remove wallpaper.ws1", "its last picture: Windows wallpaper");
    assert_eq!(e(None, 1, "city.jpg"), "at wallpaper.ws2 = \"desk.png\"", "one left is a plain name");
    assert_eq!(e(None, 1, "Alps.jpg"), "at wallpaper.ws2 = [\"Alps.jpg\", \"city.jpg\", \"desk.png\"]", "sorted with case ignored");
    assert_eq!(e(None, 3, "a.jpg"), "at wallpaper.ws4 = \"a.jpg\"", "a tick replaces a folder");
    assert_eq!(e(Some("internal"), 1, "dunes.jpg"), "at wallpaper.screens.internal.ws2 = [\"city.jpg\", \"desk.png\", \"dunes.jpg\"]");
    assert_eq!(e(Some("internal"), 2, "dunes.jpg"), "remove wallpaper.screens.internal.ws3", "none, as all screens has");
    let own = loaded("[wallpaper]\nws2 = [\"city.jpg\", \"desk.png\"]\n[wallpaper.screens.internal]\nws2 = [\"city.jpg\", \"desk.png\", \"x.jpg\"]\n");
    assert_eq!(edit_in_words(wall_tick(own, Some("internal"), 1, "x.jpg")), "remove wallpaper.screens.internal.ws2", "the same set as all screens");
    let (read, warn) = settings::parse::parse_for_test(&settings::edit::apply_for_test(text, &wall_tick(s, None, 0, "desk.png").unwrap()));
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!(read.wallpaper[0], Pick::Set(vec!["desk.png".into(), "forest.jpg".into()]), "what it writes reads back as the set it meant");
}

#[test]
fn a_lone_screen_with_its_own_pictures_keeps_the_chooser_or_they_could_be_neither_changed_nor_cleared() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.pics.view.present.truncate(1);
    w.pics.view.waiting.clear();
    w.wall_screen = Some("internal".into());
    let plain = loaded("[wallpaper]\nws2 = \"a.jpg\"\n");
    assert!(!wall_two(&w, plain));
    assert_eq!(wall_screen(&w, plain), None, "no chooser: the rows write All screens");
    let own = loaded("[wallpaper]\nws2 = \"a.jpg\"\n[wallpaper.screens.internal]\nws2 = \"b.jpg\"\n");
    assert!(wall_two(&w, own));
    assert_eq!(wall_screen(&w, own).as_deref(), Some("internal"));
    w.wall_screen = None;
    assert_eq!(wall_screen(&w, own), None, "All screens until you pick the screen");
}

#[test]
fn use_this_there_too_clears_only_plugged_in_screens_for_that_row_alone() {
    let text = "[wallpaper]\nws2 = \"a.jpg\"\n[wallpaper.screens.internal]\nws1 = \"x.jpg\"\nws2 = \"b.jpg\"\n[wallpaper.screens.\"DEL-1\"]\nws2 = \"c.jpg\"\n[wallpaper.screens.\"LG-2\"]\nws2 = \"d.jpg\"\n";
    let present = ["internal".to_string(), "DEL-1".to_string()];
    let edit = wall_use_edit(loaded(text), &present, 1).expect("two screens to clear");
    let (read, warn) = settings::parse::parse_for_test(&settings::edit::apply_for_test(text, &edit));
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!(read.wallpaper_screens.get("internal").map(|o| (o[0].clone(), o[1].clone())), Some((Some(picture_or_none("x.jpg")), None)), "row 1 kept");
    assert!(!read.wallpaper_screens.contains_key("DEL-1"), "its last key gone, with its table");
    assert_eq!(read.wallpaper_screens.get("LG-2").map(|o| o[1].clone()), Some(Some(picture_or_none("d.jpg"))), "not plugged in");
    assert!(wall_use_edit(loaded(text), &present, 2).is_none(), "nothing to clear");
}

#[test]
fn windows_wallpaper_on_all_screens_resets_the_row_on_every_screen_plugged_in_or_not() {
    let text = "[wallpaper]\nws2 = \"a.jpg\"\n[wallpaper.screens.internal]\nws1 = \"x.jpg\"\nws2 = \"b.jpg\"\nws3 = \"\"\n[wallpaper.screens.\"LG-2\"]\nws2 = \"d.jpg\"\nws3 = \"e.jpg\"\n";
    let reset = |k: usize| {
        let edit = wall_edit(loaded(text), None, k, &Pick::None).expect("something to take out");
        let (read, warn) = settings::parse::parse_for_test(&settings::edit::apply_for_test(text, &edit));
        assert!(warn.is_empty(), "{warn:?}");
        read
    };
    let two = reset(1);
    assert_eq!(two.wallpaper[1], Pick::None);
    assert_eq!(two.wallpaper_screens.get("internal").map(|o| (o[0].clone(), o[1].clone())), Some((Some(picture_or_none("x.jpg")), None)), "row 1 kept");
    assert_eq!(two.wallpaper_screens.get("LG-2").map(|o| o[1].clone()), Some(None), "not plugged in, still reset");
    let three = reset(2);
    assert_eq!(three.wallpaper_screens.get("internal").map(|o| o[2].clone()), Some(None), "All screens had none: still reset");
    assert_eq!(three.wallpaper_screens.get("LG-2").map(|o| o[2].clone()), Some(None));
    assert_eq!(edit_in_words(wall_edit(loaded(text), None, 3, &Pick::None)), "none", "nothing anywhere");
    assert_eq!(edit_in_words(wall_edit(loaded(text), None, 1, &picture_or_none("c.jpg"))), "at wallpaper.ws2 = \"c.jpg\"", "a picture keeps screens' own");
}

#[test]
fn a_slideshow_previews_only_what_its_screen_runs_and_a_set_with_none_running_previews_its_first_picture() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.pics.wall_now.insert(("internal".into(), 0), "x.jpg".into());
    let own = loaded("[wallpaper]\nws1 = [\"a.jpg\", \"b.jpg\"]\nws2 = \"beach\"\n[wallpaper.screens.internal]\nws1 = [\"x.jpg\", \"y.jpg\"]\nws2 = \"trips\"\n");
    assert_eq!(picture_row_shows(&w, own, None, 0).as_deref(), Some("a.jpg"), "not the screen's own slideshow");
    assert_eq!(picture_row_shows(&w, own, None, 1), None, "a folder keeps its tile");
    assert_eq!(picture_row_shows(&w, own, Some("internal"), 0).as_deref(), Some("x.jpg"), "the screen's own runs");
    w.pics.wall_now.insert(("internal".into(), 0), "b.jpg".into());
    let follows = loaded("[wallpaper]\nws1 = [\"a.jpg\", \"b.jpg\"]\n");
    assert_eq!(picture_row_shows(&w, follows, None, 0).as_deref(), Some("b.jpg"), "the one showing now");
}

#[test]
fn a_wallpaper_menu_lists_folders_after_pictures_and_scrolls_as_one_list_counting_the_slideshows_heading() {
    let s = loaded("[wallpaper]\nws1 = \"beach\"\nws2 = [\"city.jpg\", \"desk.png\"]\n");
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.wall_files = vec!["city.jpg".into(), "desk.png".into()];
    w.wall_dirs = vec![("beach".into(), 12), ("trips".into(), 0)];
    let (lines, cur) = chooser_lines(&w, s, Ctl::WallPick(0));
    let names: Vec<String> = lines.into_iter().map(|c| c.name).collect();
    assert_eq!(names, ["Windows wallpaper", "city.jpg", "desk.png", "beach", "trips", "Open folder"]);
    assert_eq!(cur, Some(3), "the beach folder");
    assert_eq!(chooser_lines(&w, s, Ctl::WallPick(1)).1, None, "a set");
    assert_eq!(menu_list_places_with_the_slideshows_heading(2, 2), 5);
    assert_eq!(menu_list_places_with_the_slideshows_heading(2, 0), 2, "no heading without folders");
    assert_eq!((menu_line_as_list_place(2, 2, 2), menu_line_as_list_place(3, 2, 2), menu_line_as_list_place(5, 2, 2)), (2, 4, 6));
    assert_eq!(first_place_keeping_line_in_view(0, menu_line_as_list_place(4, 2, 2), menu_list_places_with_the_slideshows_heading(2, 2), 3), 2, "trips is the last line in view");
    assert_eq!(first_place_keeping_line_in_view(2, menu_line_as_list_place(5, 2, 2), menu_list_places_with_the_slideshows_heading(2, 2), 3), 2, "Open folder never moves the list");
}

#[test]
fn time_per_picture_steps_on_its_ladder_and_a_hand_typed_value_off_it_steps_onto_it() {
    assert_eq!((ladder_step(SLIDESHOW_MINUTES_LADDER, 30, true), ladder_step(SLIDESHOW_MINUTES_LADDER, 30, false)), (45, 20));
    assert_eq!((ladder_step(SLIDESHOW_MINUTES_LADDER, 25, true), ladder_step(SLIDESHOW_MINUTES_LADDER, 25, false)), (30, 20));
    assert_eq!((ladder_step(SLIDESHOW_MINUTES_LADDER, 1, false), ladder_step(SLIDESHOW_MINUTES_LADDER, 1440, true)), (1, 1440));
    assert_eq!([minutes(45), minutes(60), minutes(90), minutes(1440)], ["45 min", "1 h", "1 h 30 min", "24 h"]);
    assert_eq!(hand_edit_line("wallpaper.interval", "30", "60"), "Interval: 30 min → 1 h");
    assert_eq!(hand_edit_line("wallpaper.intervals.ws3", "default", "10"), "Workspace 3 time per picture: default → 10 min");
}

#[test]
fn a_workspace_time_back_at_the_default_leaves_no_key_and_no_empty_intervals_table() {
    let text = "[wallpaper]\ninterval = 30\nws3 = \"beach\"\n";
    assert_eq!(edit_in_words(wall_interval_edit(loaded(text), 2, true)), "at wallpaper.intervals.ws3 = 45");
    let own = settings::edit::apply_for_test(text, &wall_interval_edit(loaded(text), 2, true).unwrap());
    assert_eq!(loaded(&own).interval_for(2), 45);
    assert_eq!(edit_in_words(wall_interval_edit(loaded(&own), 2, false)), "remove wallpaper.intervals.ws3");
    let back = settings::edit::apply_for_test(&own, &wall_interval_edit(loaded(&own), 2, false).unwrap());
    assert!(!back.contains("intervals"), "{back}");
    assert_eq!(edit_in_words(wall_interval_edit(loaded("[wallpaper]\ninterval = 1440\n"), 0, true)), "none", "already 24 h");
}

#[test]
fn a_long_wallpaper_menu_keeps_its_focus_in_view_and_windows_wallpaper_and_open_folder_never_move_it() {
    assert_eq!(menu_places_in_view(CLIENT_H, 40), 10);
    assert_eq!(menu_places_in_view(CLIENT_MIN_H, 40), 10);
    assert_eq!(menu_places_in_view(300.0, 40), 3);
    assert_eq!(menu_places_in_view(CLIENT_H, 2), 2);
    assert_eq!(first_place_keeping_line_in_view(0, 12, 40, 10), 2, "picture 12 is the last line in view");
    assert_eq!(first_place_keeping_line_in_view(5, 3, 40, 10), 2);
    assert_eq!(first_place_keeping_line_in_view(5, 0, 40, 10), 5);
    assert_eq!(first_place_keeping_line_in_view(5, 41, 40, 10), 5);
    assert_eq!(first_place_keeping_line_in_view(35, 40, 40, 10), 30);
    assert_eq!(first_place_keeping_line_in_view(0, 2, 2, 2), 0);
}
