use super::*;
use crate::settings_page::tests::{ONE_SETTINGS_TEST_AT_A_TIME, fake_win, measure, take};

#[test]
fn with_2_workspaces_tiles_3_and_4_are_empty_slots_that_open_nothing_and_1_and_2_open_the_picker() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("workspaces = 2\n");
    let mut win = fake_win(ui::LIGHT, 1.0);
    let out = measure(&win);
    take(&mut win, out);
    let live: Vec<(usize, usize)> = win.hits.iter().filter_map(|h| match h.ctl {
        Ctl::ShowTile(r, i) => Some((r, i)),
        _ => None,
    }).collect();
    assert_eq!(live, [(0, 0), (0, 1), (1, 0), (1, 1)]);
    assert_eq!(win.picker_anchors.overview_tiles.len(), 4);
}
