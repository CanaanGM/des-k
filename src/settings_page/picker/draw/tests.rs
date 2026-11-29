use super::*;

fn assert_never_covers_the_click_stays_in_the_window_keeps_the_click_in_view_and_scrolls_within_the_page(room: &Room, anchor: Bx, (at, d): (Place, f32)) {
    let card = (PICK_W, PICK_H);
    assert!(at.x >= room.least_x - 0.5 && at.x <= room.most_x + 0.5, "x {at:?}");
    assert!(at.y >= CARD_GAP - 0.5 && at.y + PICK_H <= room.window_h - CARD_GAP + 0.5, "y {at:?}");
    let a = with_ring_and_hover_scrolled(anchor, d);
    assert!(!covers(a, (at.x, at.y), card), "covers what you clicked: {at:?} {a:?}");
    assert!(a.1 >= room.banners_h + CARD_GAP - 0.5 && a.1 + a.3 <= room.window_h - CARD_GAP + 0.5, "what you clicked is out of view: {a:?}");
    assert!(room.scroll + d >= -0.5 && room.scroll + d <= room.max_scroll + 0.5, "scrolled past the page: {d}");
}

fn room(window_h: f32, banners_h: f32, scroll: f32, max_scroll: f32) -> Room {
    Room { window_h, banners_h, least_x: COLUMN_X, most_x: COLUMN_X + (CLIENT_W - COLUMN_X - COLUMN_PAD_RIGHT) - PICK_W, scroll, max_scroll }
}

fn tile_keep_sets(rows: &[Bx], row: usize, tile: Bx) -> Vec<KeepSet> {
    let one = |b: Bx| KeepSet { sits_by: b, in_view_and_uncovered: vec![b] };
    vec![one(rows.iter().copied().reduce(union).unwrap()), one(rows[row]), one(tile)]
}

#[test]
fn the_card_never_covers_what_you_clicked_scrolls_the_least_it_must_and_lies_over_the_notes_only_when_nothing_else_fits() {
    let card = (PICK_W, PICK_H);
    let sound = assert_never_covers_the_click_stays_in_the_window_keeps_the_click_in_view_and_scrolls_within_the_page;
    let (rows, tile) = ([(744.0, 300.0, 264.0, 34.0), (744.0, 360.0, 264.0, 34.0)], (798.0, 360.0, 48.0, 34.0));
    let a_528_window_with_210_dip_of_notes = room(CLIENT_MIN_H, 210.0, 400.0, 1800.0);
    let got = place(&a_528_window_with_210_dip_of_notes, &tile_keep_sets(&rows, 1, tile), tile, true, card, true);
    sound(&a_528_window_with_210_dip_of_notes, tile, got);
    assert!(got.0.y < 210.0, "no room below the notes, so it opens beside the tiles, over the notes: {got:?}");
    let (rows, tile) = ([(632.0, 560.0, 376.0, 34.0), (632.0, 600.0, 376.0, 34.0)], (920.0, 600.0, 40.0, 34.0));
    let nine_workspaces_scrolled_to_the_end = room(CLIENT_H, 0.0, 1800.0, 1800.0);
    let got = place(&nine_workspaces_scrolled_to_the_end, &tile_keep_sets(&rows, 1, tile), tile, true, card, true);
    sound(&nine_workspaces_scrolled_to_the_end, tile, got);
    let (sw, legend) = ((828.0, 420.0, 48.0, 32.0), (604.0, 300.0, 300.0, 132.0));
    let keep_sets = [KeepSet { sits_by: sw, in_view_and_uncovered: vec![sw, legend] }, KeepSet { sits_by: sw, in_view_and_uncovered: vec![sw] }];
    let your_accent_with_both_notes = room(CLIENT_H, 230.0, 900.0, 1800.0);
    let got = place(&your_accent_with_both_notes, &keep_sets, sw, false, card, true);
    sound(&your_accent_with_both_notes, sw, got);
    let sw = (828.0, 560.0, 48.0, 32.0);
    let r = room(CLIENT_H, 0.0, 900.0, 1800.0);
    let (at, d) = place(&r, &[KeepSet { sits_by: sw, in_view_and_uncovered: vec![sw] }], sw, false, card, true);
    assert_eq!((d, at.y), (0.0, 560.0 - CARD_GAP - PICK_H), "a swatch near the bottom: below doesn't fit, above does, nothing scrolls");
    let (rows, tile) = ([(744.0, 608.0, 264.0, 34.0)], (798.0, 608.0, 48.0, 34.0));
    let r = room(CLIENT_H, 0.0, 300.0, 1800.0);
    let (at, d) = place(&r, &tile_keep_sets(&rows, 0, tile), tile, true, card, true);
    assert_eq!(d, 608.0 + 34.0 + RING_AND_HOVER_OUTSET - (CLIENT_H - CARD_GAP), "a tile 10 dip into the bottom margin: the least scroll that brings it in view with its ring");
    sound(&r, tile, (at, d));
    assert_eq!(place(&r, &tile_keep_sets(&rows, 0, tile), tile, true, card, false).1, 0.0, "placed again without the scroll step, the page never moves");
}

#[test]
fn the_card_stays_put_while_it_fits_and_is_placed_again_when_what_it_keeps_clear_moves_under_it() {
    let card = (PICK_W, PICK_H);
    let sw = (828.0, 200.0, 48.0, 32.0);
    let r = room(CLIENT_H, 0.0, 0.0, 1800.0);
    let keep_sets = [KeepSet { sits_by: sw, in_view_and_uncovered: vec![sw] }];
    let (at, _) = place(&r, &keep_sets, sw, false, card, true);
    assert!(still_fits_at(&r, &keep_sets, at, card));
    let moved = [KeepSet { sits_by: (828.0, 300.0, 48.0, 32.0), in_view_and_uncovered: vec![(828.0, 300.0, 48.0, 32.0)] }];
    assert!(!still_fits_at(&r, &moved, at, card), "the swatch moved under the card");
}
