use super::*;
use crate::settings_page::recording::Prompt;

#[test]
fn esc_cancels_the_clash_prompt_never_the_page_then_takes_one_banner_each_and_closes_only_with_nothing_left() {
    let p = Prompt { under_row: "shortcuts.next", clashing_caps: vec![], title: String::new(), sub: String::new(), edit: Edit::Gestures(vec![]) };
    assert_eq!(what_esc_backs_out_of_or_none_to_close(Some(&p), true, true), Some(Ctl::Cancel("shortcuts.next")));
    assert_eq!(what_esc_backs_out_of_or_none_to_close(None, true, true), Some(Ctl::Dismiss));
    assert_eq!(what_esc_backs_out_of_or_none_to_close(None, false, true), Some(Ctl::DismissEdit));
    assert_eq!(what_esc_backs_out_of_or_none_to_close(None, false, false), None);
}
