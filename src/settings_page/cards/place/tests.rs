use super::*;
use crate::settings_page::tests::{loaded, edit_in_words};

#[test]
fn a_screen_key_equal_to_all_screens_goes_so_it_follows_all_screens_again_but_never_the_last_so_walking_the_spots_keeps_its_place() {
    let id = "DEL-A0F5-1234";
    let two = loaded("[indicator]\ngap = 24\n[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"top-right\"\ngap = 40\n");
    assert_eq!(edit_in_words(place_edit(two, Some(id), GAP, 24.0)), "remove indicator.screens.DEL-A0F5-1234.gap");
    let one = loaded("[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"top-right\"\n");
    let center = spot_index(settings::Spot::Center) as f64;
    assert_eq!(edit_in_words(place_edit(one, Some(id), SPOT, center)), "at indicator.screens.DEL-A0F5-1234.spot = \"center\"");
    assert_eq!(edit_in_words(place_edit(one, Some(id), GAP, 24.0)), "none", "it follows All screens' gap already");
    assert_eq!(edit_in_words(place_edit(one, Some(id), GAP, 40.0)), "at indicator.screens.DEL-A0F5-1234.gap = 40");
    let none = loaded("");
    assert_eq!(edit_in_words(place_edit(none, Some(id), SPOT, center)), "none");
    assert_eq!(edit_in_words(place_edit(none, None, SPOT, 2.0)), "at indicator.spot = \"top-right\"");
    assert_eq!(edit_in_words(place_edit(none, None, ACROSS, 70.0)), "at indicator.x = 70");
    let text = "[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"top-right\"\n";
    let after = settings::parse::parse_for_test(&settings::edit::apply_for_test(text, &place_edit(one, Some(id), GAP, 40.0).unwrap())).0;
    assert_eq!(place_in_use(&after, Some(id)).gap, 40, "the rest comes from All screens");
    assert_eq!(place_in_use(&after, Some(id)).spot, settings::Spot::TopRight, "its spot comes from its own table");
}

#[test]
fn spots_from_custom_picks_the_spot_of_the_third_the_card_sits_in_across_and_down() {
    assert_eq!(SPOT_NAMES[nearest_spot(70.0, 20.0)], "Top right");
    assert_eq!(SPOT_NAMES[nearest_spot(50.0, 50.0)], "Center");
    assert_eq!(SPOT_NAMES[nearest_spot(0.0, 100.0)], "Bottom left");
}

#[test]
fn a_size_saves_like_the_place_for_all_screens_or_for_one_and_reset_takes_a_screens_own_line_out() {
    let id = "DEL-A0F5-1234";
    let none = loaded("");
    assert_eq!(edit_in_words(place_edit(none, None, SIZE, 140.0)), "at indicator.size = 140");
    assert_eq!(edit_in_words(place_edit(none, None, SIZE, 100.0)), "none", "a drag back to where it was writes nothing");
    assert_eq!(edit_in_words(place_edit(none, Some(id), SIZE, 140.0)), "at indicator.screens.DEL-A0F5-1234.size = 140");
    let text = "[indicator]\nsize = 80\n[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"top-right\"\nsize = 140\n";
    let own = loaded(text);
    assert_eq!((place_in_use(own, None).size, place_in_use(own, Some(id)).size), (80, 140));
    assert_eq!(edit_in_words(place_edit(own, Some(id), SIZE, 80.0)), "remove indicator.screens.DEL-A0F5-1234.size");
    let after = settings::parse::parse_for_test(&settings::edit::apply_for_test(text, &place_edit(own, Some(id), SIZE, 80.0).unwrap())).0;
    assert_eq!((place_in_use(&after, Some(id)).size, place_in_use(&after, Some(id)).spot), (80, settings::Spot::TopRight));
}
