use super::*;
use crate::overview::draw::bar_box;
use crate::overview::tests::screen;
use crate::ui::{LIGHT, fonts::Fonts};

fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

#[test]
fn tiles_fit_between_the_margins_and_keep_the_screen_aspect_so_a_mini_sits_where_its_window_does() {
    let tiles = tile_strip(1920, 1080, 4, 1.0);
    assert_eq!(tiles.len(), 4);
    assert_eq!(tiles[0], RECT { left: 474, top: 24, right: 705, bottom: 154 });
    let tiles = tile_strip(1080, 1920, 9, 1.0);
    assert!(tiles[0].left >= 48 && tiles[8].right <= 1080 - 48, "nine tiles on a narrow screen shrink to fit: {:?}", (tiles[0], tiles[8]));
    let (w, h) = (tiles[0].right - tiles[0].left, tiles[0].bottom - tiles[0].top);
    assert!((w as f64 / h as f64 - 1080.0 / 1920.0).abs() < 0.02);
    assert!((tiles[0].left - (1080 - tiles[8].right)).abs() <= 1);
}

fn sized(w: i32, h: i32) -> RECT {
    RECT { left: 0, top: 0, right: w, bottom: h }
}

#[test]
fn the_spread_shows_every_window_at_once_never_overlaps_never_enlarges_and_keeps_labels_inside() {
    let area = RECT { left: 48, top: 200, right: 1872, bottom: 1032 };
    let reals = [sized(1920, 1080), sized(800, 600), sized(300, 200), sized(1200, 1000), sized(640, 480)];
    let (got, cell_w) = spread(area, &reals, 32, 22);
    assert_eq!(got.len(), reals.len());
    for (i, rect) in got.iter().enumerate() {
        assert!(rect.left >= area.left && rect.right <= area.right && rect.top >= area.top && rect.bottom + 22 <= area.bottom, "{rect:?}");
        assert!(rect.right - rect.left <= reals[i].right && rect.bottom - rect.top <= reals[i].bottom);
        assert!(rect.right - rect.left <= cell_w, "a hover label as wide as the cell never runs into the next one");
        let with_label = |rect: &RECT| RECT { bottom: rect.bottom + 22, ..*rect };
        assert!(got.iter().skip(i + 1).all(|other| !overlap(&with_label(rect), &with_label(other))), "{rect:?}");
    }
    assert_eq!(got[2].right - got[2].left, 300, "small enough to show at its real size");
}

#[test]
fn the_spread_picks_the_row_count_that_shows_windows_largest_so_four_read_as_two_by_two() {
    let area = RECT { left: 0, top: 0, right: 1600, bottom: 900 };
    let (got, _) = spread(area, &[sized(1920, 1080); 4], 0, 0);
    assert_eq!(got[0].top, got[1].top);
    assert!(got[2].top > got[0].top);
    assert_eq!(got[0].right - got[0].left, 800);
    let (one, _) = spread(area, &[sized(3200, 900)], 0, 0);
    assert_eq!(one, [RECT { left: 0, top: 225, right: 1600, bottom: 675 }], "one window alone gets the whole area, centered");
    assert!(spread(area, &[], 0, 0).0.is_empty());
}

#[test]
fn the_spread_keeps_each_window_on_its_side_of_the_screen_so_you_find_it_where_you_left_it() {
    let area = RECT { left: 0, top: 0, right: 1600, bottom: 900 };
    let at = |x: i32, y: i32| RECT { left: x, top: y, right: x + 800, bottom: y + 600 };
    let (got, _) = spread(area, &[at(1400, 0), at(0, 0), at(0, 700)], 0, 0);
    assert!(got[0].left > got[1].left && got[0].left > got[2].left, "{got:?}");
    let (got, _) = spread(area, &[at(0, 700), at(1000, 700), at(1000, 0), at(0, 0)], 0, 0);
    assert!(got[0].top > got[3].top && got[1].top > got[2].top, "in a 2 by 2 the lower windows take the lower row: {got:?}");
    assert!(got[1].left > got[0].left && got[2].left > got[3].left, "{got:?}");
}

#[test]
fn a_mini_sits_where_its_window_sits_on_its_own_screen_not_offset_by_where_the_screen_is() {
    let screen = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
    let tile = RECT { left: 100, top: 24, right: 292, bottom: 132 };
    let right_half = RECT { left: 2880, top: 0, right: 3840, bottom: 1080 };
    assert_eq!(place_in(right_half, screen, tile), RECT { left: 196, top: 24, right: 292, bottom: 132 });
}

#[test]
fn a_mini_cut_at_its_tile_edge_shows_the_matching_part_of_the_picture_so_it_never_draws_on_the_next_tile() {
    let maximized_past_its_screen = RECT { left: -10, top: 0, right: 90, bottom: 100 };
    let shown = intersect(maximized_past_its_screen, RECT { left: 0, top: 0, right: 200, bottom: 200 }).unwrap();
    assert_eq!(shown, RECT { left: 0, top: 0, right: 90, bottom: 100 });
    assert_eq!(source_part_shown(maximized_past_its_screen, shown, SIZE { cx: 200, cy: 200 }), RECT { left: 20, top: 0, right: 200, bottom: 200 });
    assert_eq!(intersect(maximized_past_its_screen, RECT { left: 90, top: 0, right: 200, bottom: 200 }), None);
}

#[test]
fn arrows_walk_the_spread_the_way_it_looks_so_right_stays_in_the_row_before_dropping() {
    let at = |x: i32, y: i32, w: i32, h: i32| RECT { left: x, top: y, right: x + w, bottom: y + h };
    let below_is_closer_than_the_row_mate = [at(0, 0, 400, 300), at(600, 100, 400, 100), at(100, 400, 400, 300), at(700, 400, 300, 300)];
    let rects = below_is_closer_than_the_row_mate;
    assert_eq!(nearest(&rects, 0, (1, 0)), Some(1));
    assert_eq!(nearest(&rects, 0, (0, 1)), Some(2));
    assert_eq!(nearest(&rects, 1, (0, 1)), Some(3));
    assert_eq!(nearest(&rects, 3, (-1, 0)), Some(2));
    assert_eq!(nearest(&rects, 0, (-1, 0)), None, "nothing that way keeps the selection where it is");
    assert_eq!(nearest(&rects, 0, (0, -1)), None);
}

#[test]
fn narrator_reads_a_tiles_name_after_its_number_as_it_is_painted_and_an_unnamed_tile_as_before() {
    let tile = |name: &str| Tile { rect: RECT::default(), minis_back_to_front: Vec::new(), name: name.into(), picture_file: None, decoded_picture: None };
    assert_eq!(tile_words(1, &tile("Mail"), true), "Workspace 2, Mail, shown, no windows");
    assert_eq!(tile_words(2, &tile(""), false), "Workspace 3, not shown, no windows");
}

#[test]
fn a_drop_lands_on_the_tile_or_the_spread_under_the_mouse_and_a_missed_drop_moves_nothing() {
    let screen = screen(1920, 1080, 1.0, 2, 4);
    let middle = |rect: RECT| POINT { x: (rect.left + rect.right) / 2, y: (rect.top + rect.bottom) / 2 };
    assert_eq!(screen.drop_target(middle(screen.tiles[0].rect)), Some(0));
    assert_eq!(screen.drop_target(middle(screen.tiles[3].rect)), Some(3));
    assert_eq!(screen.drop_target(POINT { x: 960, y: 700 }), Some(2), "the spread means the shown workspace");
    assert_eq!(screen.drop_target(POINT { x: 10, y: 700 }), None, "a side margin is neither");
    assert_eq!(screen.drop_target(POINT { x: 10, y: 10 }), None);
    assert_eq!(screen.drop_target(POINT { x: 960, y: 1080 - 30 }), None, "the bar's room is not the spread");
}

#[test]
fn the_spread_leaves_room_for_the_band_and_the_bar_at_every_scale_so_no_window_runs_under_them() {
    for scale in [1.0, 1.5] {
        let (w, h) = ((1280.0 * scale) as i32, (720.0 * scale) as i32);
        let screen = screen(w, h, scale, 1, 4);
        let px = |dip: f32| (dip * scale).round() as i32;
        let tile = screen.tiles[0].rect;
        assert_eq!(screen.band_h(), tile.bottom + px(8.0 + 18.0 + 16.0));
        let area = screen.spread_area();
        assert_eq!(area.top, screen.band_h() + px(24.0));
        assert_eq!(area.bottom, h - px(64.0));
        assert_eq!((area.left, area.right), (px(48.0), w - px(48.0)));
        let fonts = Fonts::new(scale);
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        let dc = unsafe { CreateCompatibleDC(None) };
        let c = Canvas::new(dc, false, scale, LIGHT, &fonts);
        let (_, y, _, bar_h) = bar_box(&c, &screen, Bar::Keys);
        assert!(y * scale >= area.bottom as f32 && (y + bar_h) * scale <= h as f32, "the bar sits inside those 64 dip: {y} {bar_h}");
        // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
        unsafe { let _ = DeleteDC(dc); }
    }
}

#[test]
fn the_selection_starts_at_the_top_left_window_where_you_start_reading_whatever_the_z_order() {
    let at = |x: i32, y: i32| RECT { left: x, top: y, right: x + 100, bottom: y + 100 };
    assert_eq!(top_left(&[at(500, 400), at(500, 0), at(0, 400), at(0, 0)]), Some(3));
    assert_eq!(top_left(&[]), None);
}

#[test]
fn tab_reads_one_screen_like_a_page_and_wraps_around_on_it_never_onto_another_screen() {
    let rect = |x: i32, top: i32, h: i32| RECT { left: x, top, right: x + 100, bottom: top + h };
    let row_one_centers_a_pixel_apart = [rect(0, 300, 100), rect(200, 0, 99), rect(0, 0, 100)];
    let rects = row_one_centers_a_pixel_apart;
    assert_eq!(tab_step(&rects, None, 1), Some(2));
    assert_eq!(tab_step(&rects, Some(2), 1), Some(1), "the right one still comes after the left one");
    assert_eq!(tab_step(&rects, Some(1), 1), Some(0));
    assert_eq!(tab_step(&rects, Some(0), 1), Some(2), "Tab wraps to the top of this screen");
    assert_eq!(tab_step(&rects, Some(2), -1), Some(0), "Shift+Tab wraps to the bottom");
    assert_eq!(tab_step(&[], None, 1), None, "an empty screen has no stop");
}
