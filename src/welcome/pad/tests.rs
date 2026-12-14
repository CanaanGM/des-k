use super::*;

#[test]
fn each_touchpad_state_has_its_own_words_and_a_failed_give_back_offers_try_again_not_give_back() {
    let (nothing, still_on) = (PadRow::Nothing, PadRow::StillOn);
    let pad = |rows: [PadRow; 4], saved| PadState { touchpad_present: true, reading_enabled: true, rows, windows_gestures_off: rows == [nothing; 4], values_saved: saved };
    assert!(pad_view(&pad([still_on; 4], false), None).note.is_some_and(|note| note.title == "Turn off four gestures in Windows"));
    assert_eq!(pad_view(&pad([still_on, nothing, still_on, nothing], true), None).sub, "2 of 4 done. des-k starts once all four are off in Windows. Until then, the 2 you turned off don't work.");
    assert!(pad_view(&pad([nothing; 4], true), None).des_k_runs_gestures_now);
    let failed = GaveBack { wrote_per_row: [Wrote::NotOne; 4], forgot_saved_values: false };
    let view = pad_view(&pad([nothing; 4], true), Some(failed));
    assert!(!view.shows_give_back && view.note.is_some_and(|note| note.buttons[0].1 == "Try again"));
}
