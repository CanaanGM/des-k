use super::*;
use crate::hints::tests::{combo_of, designs_own_settings, touchpad_running};
use crate::settings::{CTRL, SHIFT, WIN};
use crate::setup::Wrote;

#[test]
fn every_row_shows_what_the_file_holds_now_so_the_sheet_never_hides_a_key_you_set() {
    let d = read(&Settings::default(), &touchpad_running(), None);
    assert_eq!(d.around[0], KeyRow { title: "Switch workspace".into(), keys: vec![vec!["Win".into(), "Ctrl".into(), "Left".into(), "Right".into()]] });
    assert_eq!(d.around[1].keys, [["Win", "1–9"]]);
    assert_eq!(d.around[2], KeyRow { title: "Back to the last workspace".into(), keys: vec![vec!["Win".into(), "Backspace".into()]] }, "right after Go to workspace (spec 0024 AC-6)");
    assert_eq!(d.windows.len(), 5);
    let v = read(&designs_own_settings(), &touchpad_running(), None);
    assert_eq!(v.around[0].keys.len(), 2, "both switch combos");
    assert!(v.around[1].keys.is_empty(), "Win 1–9 given back: No key");
    assert_eq!(v.around[4].keys, [["Win", "Alt", "F"]]);
    let titles: Vec<&str> = v.windows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles[..2], ["Send window to next workspace", "Send window to previous workspace"]);
    assert!(v.windows[1].keys.is_empty());
    assert!(!v.copilot);
    assert_eq!(v.opens_with, [combo_of(WIN | CTRL, b'H' as u16)]);
}

#[test]
fn the_act_on_line_says_swipes_still_use_the_pointer_when_keys_follow_focus() {
    assert_eq!(read(&Settings::default(), &touchpad_running(), None).act_on_line, "Keys act on the screen under the mouse.");
    let focus = Settings { act_on: crate::settings::ActOn::Focus, ..Settings::default() };
    assert_eq!(read(&focus, &touchpad_running(), None).act_on_line, "Keys act on the focused window's screen; swipes on the screen under the pointer.");
}

#[test]
fn each_gesture_shows_its_action_its_twice_action_nothing_or_the_keys_it_types() {
    let v = read(&designs_own_settings(), &touchpad_running(), None);
    let (three, four) = (&v.cards[0].1, &v.cards[1].1);
    assert_eq!(three[0].once, Does::Name("Next app".into()));
    assert_eq!(three[3].once, Does::Nothing);
    assert_eq!(three[4].once, Does::Types(vec!["Ctrl".into(), "Alt".into(), "T".into()]));
    assert_eq!((four[2].once.clone(), four[2].twice.as_deref()), (Does::Name("Overview".into()), Some("Twice: Find a window")));
    assert_eq!(four[4].once, Does::Name("Go to workspace 3".into()));
}

#[test]
fn every_touchpad_state_says_why_a_gesture_does_nothing_and_offers_the_fix() {
    assert_eq!(pad_state(&touchpad_running(), None), Pad::On);
    let wait = State { rows: [PadRow::StillOn, PadRow::Nothing, PadRow::StillOn, PadRow::Nothing], ..touchpad_running() };
    let (status, words, button) = touchpad_column_words(pad_state(&wait, None));
    let PadNote { title, line, warns: warn, .. } = words.unwrap();
    assert_eq!((status, title.as_str(), warn, button), ("Not running", "2 of 4 are still on in Windows", true, Some("Touchpad setup")));
    assert_eq!(line, "Still on: three-finger swipes, four-finger swipes. des-k runs these once all four are off; until then, the 2 you turned off don't work.");
    let cant = State { rows: [PadRow::Nothing, PadRow::CantRead, PadRow::Nothing, PadRow::Nothing], ..touchpad_running() };
    assert!(touchpad_column_words(pad_state(&cant, None)).1.unwrap().line.starts_with("It is the 3-finger tap setting."));
    let back = GaveBack { wrote_per_row: [Wrote::All; 4], forgot_saved_values: true };
    let given = State { rows: [PadRow::StillOn; 4], windows_gestures_off: false, values_saved: false, ..touchpad_running() };
    assert_eq!(pad_state(&given, Some(back)), Pad::GaveBack);
    assert_eq!(pad_state(&touchpad_running(), Some(back)), Pad::On, "Windows' gestures read off again: the give back is over");
    assert_eq!(pad_state(&State { reading_enabled: false, ..touchpad_running() }, None), Pad::ReadingAndWindowsOff);
    assert_eq!(pad_state(&State { reading_enabled: false, windows_gestures_off: false, ..touchpad_running() }, None), Pad::ReadingOffWindowsRunsItsOwn);
    assert_eq!(touchpad_column_words(Pad::ReadingOffWindowsRunsItsOwn).2, Some("Turn reading on"));
    assert_eq!(pad_state(&State { touchpad_present: false, ..touchpad_running() }, None), Pad::NoPrecisionTouchpad);
    assert_eq!(touchpad_column_words(Pad::NoPrecisionTouchpad).2, None);
}

#[test]
fn a_free_key_saves_at_once_and_a_taken_one_asks_first_and_costs_its_owner_only_that_key() {
    let s = Settings::default();
    assert_eq!(after_recording(&s, combo_of(WIN | CTRL, b'H' as u16)), Some(Rec::Idle));
    match after_recording(&s, combo_of(WIN, b'F' as u16)) {
        Some(Rec::Clash { title, sub, other, .. }) => {
            assert_eq!(title, "Win F is already in use");
            assert_eq!(sub, "“Find a window” uses it. Move it here and “Find a window” loses this key. Cancel changes nothing.");
            assert_eq!(other, Some(("shortcuts.finder", vec![])));
        }
        r => panic!("{r:?}"),
    }
    match after_recording(&s, combo_of(WIN, b'3' as u16)) {
        Some(Rec::Clash { sub, other: None, .. }) => assert!(sub.contains("skips 3"), "{sub}"),
        r => panic!("{r:?}"),
    }
    let set = Settings { hints: vec![combo_of(WIN | SHIFT, b'H' as u16)], ..Settings::default() };
    assert_eq!(after_recording(&set, combo_of(WIN | SHIFT, b'H' as u16)), None, "already its key");
}
