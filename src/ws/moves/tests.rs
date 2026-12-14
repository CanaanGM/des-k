use super::*;
use crate::ws::tests::rect;

#[test]
fn map_rect_keeps_the_relative_place_and_size_so_a_left_half_stays_a_left_half() {
    let laptop = rect(0, 0, 1920, 1140);
    let external = rect(1920, -200, 1920 + 2560, -200 + 1400);
    let left_half = rect(0, 0, 960, 1140);
    assert_eq!(map_rect(laptop, external, left_half), rect(1920, -200, 1920 + 1280, 1200));
}

#[test]
fn map_rect_stays_inside_the_new_work_area_so_no_window_is_lost_off_an_edge() {
    let old_screen = rect(0, 0, 1000, 1000);
    let new_screen = rect(1000, 0, 2000, 1000);
    assert_eq!(map_rect(old_screen, new_screen, rect(800, 900, 1200, 1300)), rect(1600, 600, 2000, 1000));
    assert_eq!(map_rect(old_screen, new_screen, rect(-50, -50, 1100, 1100)), rect(1000, 0, 2000, 1000));
}
