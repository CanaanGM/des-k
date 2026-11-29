use super::*;

#[test]
fn the_accents_neighbors_turn_thirty_degrees_either_way_and_keep_its_saturation_and_lightness() {
    let rose = 0xE0457B;
    let (purple, red) = (hue(rose, -30.0), hue(rose, 30.0));
    let rgb = |c: u32| (c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF);
    let (r, g, b) = rgb(purple);
    assert!(b > g && r > g && b >= 0x99, "{purple:06X}");
    let (r, g, b) = rgb(red);
    assert!(r == 0xE0 && g > b && g < 0x80, "{red:06X}");
    assert_eq!(hue(0x808080, 30.0), 0x808080);
    assert_eq!(hue(hue(rose, 30.0), -30.0), rose);
    assert_eq!(hue(0xFF0000, 120.0), 0x00FF00);
}

#[test]
fn every_color_survives_hsv_and_back_or_a_color_would_be_saved_one_step_off_untouched() {
    let mut keep = (0.0, 0.0, 0.0);
    for c in 0..=0xFF_FFFFu32 {
        keep = hsv_of(c, keep);
        assert_eq!(rgb_of(keep), c, "#{c:06X} via {keep:?}");
    }
}

#[test]
fn a_grey_or_black_keeps_the_last_hue_so_the_pickers_marks_never_jump_to_red() {
    let was = hsv_of(0xDDB43C, (0.0, 0.0, 0.0));
    let grey = hsv_of(0x808080, was);
    assert_eq!((grey.0, grey.1), (was.0, 0.0));
    let black = hsv_of(0x000000, was);
    assert_eq!((black.0, black.1, black.2), (was.0, was.1, 0.0));
    assert_eq!(hsv_of(0x000000, (0.0, 0.0, 0.0)), (0.0, 0.0, 0.0));
}

#[test]
fn very_close_is_a_cie76_distance_under_ten_and_no_two_presets_are_that_close() {
    assert_eq!(distance(0x79A4F3, 0x79A4F3), 0.0);
    assert!(distance(0x79A4F3, 0x7AA5F2) < 10.0);
    assert!(distance(0x79A4F3, 0xDDB43C) >= 10.0);
    for (i, &a) in PRESETS.iter().enumerate() {
        for &b in &PRESETS[i + 1..] {
            assert!(distance(a, b) >= 10.0, "#{a:06X} #{b:06X}");
        }
    }
}

#[test]
fn the_ring_shows_every_hue_with_no_grey_patch() {
    for h in 0..360 {
        assert_ne!(ring_color(h as f32), 0xB0B0B0, "hue {h}");
    }
}
