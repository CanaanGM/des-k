use super::*;
use crate::overview::tests::{design_windows, laid_out, pixels, screen};
use crate::ui::LIGHT;

#[test]
fn the_shadow_fades_to_nothing_at_its_edge_so_no_hard_line_shows_and_is_full_under_the_box() {
    let (reach, sigma) = (18, 6.0);
    let alphas = shadow_alphas(reach, sigma, 0.5);
    let side = (4 * reach + 1) as usize;
    let at = |x: usize, y: usize| alphas[y * side + x];
    assert_eq!(at(0, 0), 0);
    assert_eq!(at(0, side / 2), 0, "the outer edge");
    assert!((126..=128).contains(&at(side / 2, side / 2)), "the middle, under the box: {}", at(side / 2, side / 2));
    let row: Vec<u8> = (0..side / 2).map(|x| at(x, side / 2)).collect();
    assert!(row.windows(2).all(|pair| pair[0] <= pair[1]), "{row:?}");
    assert_eq!(at(3, side / 2), at(side - 4, side / 2), "symmetric, so stretching the middle never shows a seam");
}

#[test]
fn the_bar_greys_what_cannot_act_so_you_know_before_you_try() {
    let mut screen = screen(1280, 720, 1.0, 0, 4);
    let greyed = |screen: &Screen| bar_items(screen, Bar::Keys, &LIGHT).items.iter().map(|item| item.greyed).collect::<Vec<_>>();
    assert_eq!(greyed(&screen), [true, true, false, true, false]);
    screen.tiles[2].minis_back_to_front.push(Slot { hwnd: HWND::default(), rect: RECT::default(), title: String::new(), icon: HICON::default(), pinned: false, shown_as_card: false, preview: None });
    assert_eq!(greyed(&screen), [true, false, false, true, false], "a hidden window can still be dragged");
}

#[test]
fn a_part_painted_alone_matches_the_whole_paint_so_partial_repaints_are_safe() {
    ui::canvas::gdiplus();
    let code = HWND(std::ptr::without_provenance_mut(13));
    let web = HWND(std::ptr::without_provenance_mut(12));
    let screen = laid_out(1.5, 1, 4, &design_windows(), &[], Labels::Hover);
    let marks = Marks { selected: Some(code), hovered: Some(web), hovered_tile: Some(2), bar: Some(Bar::Keys), ..Marks::default() };
    let (w, h) = screen.size();
    let whole = pixels(&screen, &marks, LIGHT, (w, h), (0, 0));
    let dragged_tile = Marks { dragged_tile: Some(2), aim: Some(Aim::Gap(4)), bar: Some(Bar::DragWorkspace), ..Marks::default() };
    let hover_mark_tile_ring_and_bar = [screen.ring_and_label_rect(web).unwrap(), screen.tile_ring(2).unwrap(), screen.bar_strip()];
    let whole_while_dragging = pixels(&screen, &dragged_tile, LIGHT, (w, h), (0, 0));
    let hovering = hover_mark_tile_ring_and_bar.map(|part| (part, &marks, &whole));
    let dragging = [screen.tile_ring(2).unwrap(), grow(screen.gap_mark(4).unwrap(), 1), screen.bar_strip()].map(|part| (part, &dragged_tile, &whole_while_dragging));
    for (part, marks, whole) in hovering.into_iter().chain(dragging) {
        let (part_w, part_h) = (part.right - part.left, part.bottom - part.top);
        let alone = pixels(&screen, marks, LIGHT, (part_w, part_h), (part.left, part.top));
        for y in 0..part_h {
            for x in 0..part_w {
                let (a, b) = (alone[(y * part_w + x) as usize], whole[((part.top + y) * w + part.left + x) as usize]);
                assert_eq!(a & 0xFFFFFF, b & 0xFFFFFF, "{part:?} at {x}, {y}");
            }
        }
    }
}
