use super::*;
use crate::settings::{SIZE_LEAST, SIZE_MOST};
use crate::ui::LIGHT;

const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
const CARD: (f32, f32) = (238.0, 76.0);

#[test]
fn the_usual_size_is_the_screens_own_scale_to_the_last_bit_so_nothing_changes_until_you_ask() {
    for screen_scale in [1.0, 1.0416666, 1.25, 1.5, 1.75, 2.0, 2.25, 3.5] {
        assert_eq!(scale_at_size(screen_scale, SIZE_USUAL, CARD, WORK), screen_scale);
    }
    let tiny = RECT { left: 0, top: 0, right: 100, bottom: 50 };
    assert_eq!(scale_at_size(1.5, SIZE_USUAL, CARD, tiny), 1.5, "even where it doesn't fit");
}

#[test]
fn a_size_multiplies_the_screens_scale_in_whole_hundredths() {
    assert_eq!(scale_at_size(1.0, 115, CARD, WORK), 1.15);
    assert_eq!(scale_at_size(1.5, 150, CARD, WORK), 2.25);
    assert_eq!(scale_at_size(1.25, SIZE_LEAST, CARD, WORK), 0.63);
    assert_eq!(scale_at_size(1.0, SIZE_MOST, CARD, WORK), 3.0);
}

#[test]
fn a_big_size_stops_where_the_card_would_leave_the_screen_but_never_under_the_usual_size() {
    let small = RECT { left: -1280, top: 40, right: 0, bottom: 760 };
    let long = (380.0, 160.0);
    let scale = scale_at_size(1.5, SIZE_MOST, long, small);
    let (w, h) = px(long, scale);
    assert!(scale > 1.5 && scale < 4.5, "{scale}");
    assert!(w <= 1280 && h <= 720, "{w} x {h}");
    let tiny = RECT { left: 0, top: 0, right: 300, bottom: 200 };
    assert_eq!(scale_at_size(1.5, SIZE_MOST, long, tiny), 1.5);
}

#[test]
fn both_styles_grow_and_shrink_in_proportion_and_a_card_with_a_long_line_stays_inside() {
    let plain = Card::new(1, 4, Some("DELL U2720Q".into()));
    let wants = Line::Wants { text: "Microsoft Teams (work or school) wants you back on that call right now".into(), ws: 2 };
    let long = Card::new(1, 9, Some("DELL U2720Q".into())).with(wants);
    for style in [Style::Card, Style::Dots] {
        let at = |card: &Card, size: u32| scale_fonts_and_px(style, card, 1.0, size, WORK, LIGHT).2;
        let ((w, h), (big_w, big_h), (small_w, small_h)) = (at(&plain, 100), at(&plain, 200), at(&plain, 50));
        assert!((big_w - 2 * w).abs() <= 16 && (big_h - 2 * h).abs() <= 2, "{style:?}: {w} x {h} became {big_w} x {big_h}");
        assert!((2 * small_w - w).abs() <= 16 && (2 * small_h - h).abs() <= 2, "{style:?}: {w} x {h} became {small_w} x {small_h}");
        let (w, h) = at(&long, SIZE_MOST);
        assert!(w <= 1920 && h <= 1040, "{style:?}: {w} x {h}");
    }
}
