use super::*;
use crate::settings_page::input::keys::{hit_at, keyboard_stops_and_tops};
use crate::settings_page::tests::{ONE_SETTINGS_TEST_AT_A_TIME, fake_win, measure, take};

#[test]
fn a_click_inside_a_tile_opens_the_picker_and_never_removes_a_workspace_and_the_tiles_are_no_keyboard_stop_of_their_own() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("workspaces = 4\n");
    let mut win = fake_win(ui::LIGHT, 1.0);
    win.hover = Some(Ctl::WsTile(0, 3));
    let out = measure(&win);
    take(&mut win, out);
    let tile = win.picker_anchors.tiles.iter().find(|(d, i, _)| d == "DISPLAY1" && *i == 3).unwrap().2;
    let inside_the_tile_and_the_x_box = (tile.0 + tile.2 - 2.0, tile.1 + 2.0);
    let in_the_x_box_past_the_tile = (tile.0 + tile.2 + 4.0, tile.1 - 4.0);
    assert_eq!(hit_at(&win, inside_the_tile_and_the_x_box), Some(Ctl::WsTile(0, 3)));
    assert_eq!(hit_at(&win, in_the_x_box_past_the_tile), Some(Ctl::TileRemove(0)));
    assert!(keyboard_stops_and_tops(&win, false).iter().any(|(c, _)| *c == Ctl::Tiles(0)));
    assert!(!keyboard_stops_and_tops(&win, false).iter().any(|(c, _)| matches!(c, Ctl::WsTile(..) | Ctl::ShowTile(..))));
}

#[test]
fn each_row_writes_its_own_line_and_a_lone_row_writes_the_shared_count_so_a_one_screen_file_looks_as_it_always_did() {
    assert_eq!(row_write(1, false, 5, 4), RowWrite::SharedCountOfTheOnlyRow(5));
    assert_eq!(row_write(1, true, 5, 4), RowWrite::OwnLine(5), "a lone row with its own line keeps it");
    assert_eq!(row_write(2, false, 3, 4), RowWrite::OwnLine(3));
    assert_eq!(row_write(2, true, 4, 4), RowWrite::LineOutSinceItEqualsTheSharedCount);
    let file = "workspaces = 4\n";
    let two = loaded_file(file);
    let added = settings::edit::apply_for_test(file, &row_edit(two, 2, "internal", 2));
    assert!(added.contains("[workspaces_per_screen]") && added.contains("internal = 2"), "{added}");
    assert_eq!(settings::parse::parse_for_test(&added).0.count_for("internal"), 2);
    let back = settings::edit::apply_for_test(&added, &row_edit(loaded_file(&added), 2, "internal", 4));
    assert_eq!(settings::parse::parse_for_test(&back).0.count_by_screen.len(), 0, "{back}");
    let one = settings::edit::apply_for_test(file, &row_edit(two, 1, "internal", 5));
    assert_eq!(one, "workspaces = 5\n");
}

#[test]
fn the_shared_count_carries_the_lines_equal_to_it_and_leaves_the_lines_that_differ() {
    let file = "workspaces = 5\n\n[workspaces_per_screen]\n\"internal\" = 5\n\"DEL-1\" = 3\n";
    let s = loaded_file(file);
    assert!(s.follows_shared("internal") && !s.follows_shared("DEL-1"));
    let lowered = settings::parse::parse_for_test(&settings::edit::apply_for_test(file, &shared_edit(s, 4))).0;
    assert_eq!((lowered.shared_count, lowered.count_for("internal"), lowered.count_for("DEL-1")), (4, 4, 3));
    let onto = settings::edit::apply_for_test(file, &shared_edit(s, 3));
    assert!(onto.contains("\"DEL-1\" = 3"), "{onto}");
    assert!(settings::parse::parse_for_test(&onto).0.follows_shared("DEL-1"));
    let lone = "workspaces = 4\n\n[workspaces_per_screen]\n\"internal\" = 4\n";
    let up = settings::parse::parse_for_test(&settings::edit::apply_for_test(lone, &row_edit(loaded_file(lone), 1, "internal", 5))).0;
    assert_eq!((up.shared_count, up.count_for("internal")), (5, 5));
    assert!(up.count_by_screen.is_empty(), "a lone row whose line equals the shared count follows it, so + takes the line out");
}

fn loaded_file(text: &str) -> &'static Settings {
    Box::leak(Box::new(settings::parse::parse_for_test(text).0))
}
