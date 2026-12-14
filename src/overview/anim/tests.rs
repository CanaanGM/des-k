use super::*;

#[test]
fn a_fade_ends_exactly_at_full_strength_or_the_overview_stays_a_little_see_through() {
    assert_eq!((ease_out_squared_not_cubed(0.0), ease_out_squared_not_cubed(1.0)), (0.0, 1.0));
    assert!(ease_out_squared_not_cubed(0.5) > 0.5, "ease out covers most of the way early, then settles");
}
