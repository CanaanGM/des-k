use super::*;
use crate::ws::tests::rect;

#[test]
fn screens_are_numbered_left_to_right_then_top_down_so_the_numbers_match_what_you_see() {
    let square_at = |left, top| rect(left, top, left + 100, top + 100);
    let got = in_order(vec![("D1".into(), square_at(0, 0)), ("D2".into(), square_at(-1920, 0)), ("D3".into(), square_at(0, -1080)), ("D4".into(), square_at(2560, 200))]);
    assert_eq!(got, ["D2", "D3", "D1", "D4"]);
}
