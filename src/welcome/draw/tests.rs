use super::*;

#[test]
fn the_done_steps_taken_line_drops_a_key_given_back_so_you_never_think_windows_still_lost_it() {
    let defaults = Settings { copilot_as_right_ctrl: true, ..Settings::default() };
    assert_eq!(taken_line(&defaults), "Taken over from Windows: Win Tab, Win F, Win Ctrl ← →, Win 1–9 (also with Shift or Ctrl) and the Copilot key. Change any in des-k settings › Shortcuts.");
    let some_given_back = Settings { finder: vec![], send_to: None, copilot_as_right_ctrl: false, ..Settings::default() };
    assert_eq!(taken_line(&some_given_back), "Taken over from Windows: Win Tab, Win Ctrl ← →, Win 1–9 and Win Ctrl 1–9. Change any in des-k settings › Shortcuts.");
    let none = Settings { finder: vec![], overview: vec![], previous: vec![], next: vec![], jump: None, send_to: None, send_to_stay: None, copilot_as_right_ctrl: false, ..Settings::default() };
    assert!(taken_line(&none).starts_with("des-k takes no keys"));
}
