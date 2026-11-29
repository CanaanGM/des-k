use super::*;

#[test]
fn hand_edits_read_in_the_page_words_never_the_files() {
    assert_eq!(hand_edit_line("indicator.hold_ms", "550", "800"), "Indicator stays: 550 → 800 ms");
    assert_eq!(hand_edit_line("shortcuts.overview", "[Win+Tab]", "[]"), "Open overview: Win Tab → no key");
    assert_eq!(hand_edit_line("fastest", "false", "true"), "Skip animations: off → on");
    assert_eq!(hand_edit_line("overview.animation", "off", "fade"), "Overview animation: None → Fade");
    assert_eq!(hand_edit_line("apps", "[notepad.exe: 3]", "[notepad.exe: 3, mspaint.exe: 2 on XYZ-0000-1]"), "App rules: changed", "app rules are no shortcut keys, so they never read as keys");
}
