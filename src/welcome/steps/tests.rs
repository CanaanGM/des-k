use super::*;
use crate::settings::ALT;

#[test]
fn a_shortcut_row_says_where_its_windows_key_went_so_giving_one_back_never_leaves_you_guessing() {
    let defaults = Settings::default();
    assert_eq!(held(&defaults, TAKES[2].keys), Held::DesKHasIt);
    let bare = Settings { finder: vec![], ..Settings::default() };
    assert_eq!(held(&bare, TAKES[2].keys), Held::GivenBackNoKey);
    let own = Settings { finder: vec![Combo { mods: WIN | ALT, vk: b'F' as u16 }], ..Settings::default() };
    assert_eq!(held(&own, TAKES[2].keys), Held::GivenBackYourKey { taken_from: None });
    let jump_took_the_send_and_stay_key = Settings { jump: Some(WIN | CTRL), send_to_stay: None, ..Settings::default() };
    assert_eq!(held(&jump_took_the_send_and_stay_key, TAKES[3].keys), Held::GivenBackYourKey { taken_from: Some("Send window to 1–9 and stay") });
    assert!(matches!(held(&jump_took_the_send_and_stay_key, TAKES[5].keys), Held::AnotherActionHasIt("Go to workspace 1–9")));
    assert_eq!(take_caption(&jump_took_the_send_and_stay_key, 5), "No key. Win Ctrl 1–9 now goes to workspace 1–9.");
    let only_the_left_arrow = Settings { next: vec![], ..Settings::default() };
    assert_ne!(held(&only_the_left_arrow, TAKES[0].keys), Held::DesKHasIt);
}

#[test]
fn a_pair_shows_as_one_key_only_when_both_arrows_share_modifiers_so_it_never_pretends_they_match() {
    let defaults = Settings::default();
    assert_eq!(shown_key_caps(&defaults, TAKES[0].keys).map(|caps| keys_in_words(&caps)), Some("Win Ctrl ← →".into()));
    let odd = Settings { next: vec![Combo { mods: WIN | ALT, vk: VK_RIGHT.0 }], ..Settings::default() };
    assert_eq!(shown_key_caps(&odd, TAKES[0].keys).map(|caps| keys_in_words(&caps)), Some("Win Ctrl ←".into()));
}

#[test]
fn step_1_says_how_to_aim_the_switch_keys_by_the_rule_in_force_so_the_first_try_hits_the_right_screen() {
    let focus = Settings { act_on: settings::ActOn::Focus, ..Settings::default() };
    let (switch, overview) = (TRIES[0].how, TRIES[1].how);
    assert_eq!(how_to_try(0, switch, &Settings::default()), "Move your mouse to a screen, then press the keys.");
    assert_eq!(how_to_try(0, switch, &focus), "Click a window on a screen, then press the keys.");
    assert_eq!(how_to_try(1, overview, &focus), overview, "only the switch row changes");
}
