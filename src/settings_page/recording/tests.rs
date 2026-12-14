use super::*;
use crate::settings_page::tests::ONE_SETTINGS_TEST_AT_A_TIME;

#[test]
fn a_key_back_has_gets_the_clash_prompt_naming_back_so_back_never_turns_off_unasked() {
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("workspaces = 4\n");
    let combo = settings::Combo { mods: settings::WIN, vk: 0x08 };
    let Plan::Ask(p) = plan_combo("shortcuts.finder", Some(0), combo) else { panic!("took back's key without asking") };
    assert_eq!(p.title, "Win Backspace is already in use");
    assert!(p.sub.contains("“Back to the last workspace” uses it"), "{}", p.sub);
}
