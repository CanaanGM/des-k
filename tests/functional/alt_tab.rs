use crate::shortcuts::{ALT_TAB, jump};
use crate::helper::Helper;
use crate::store_app::StoreApp;
use crate::{ACTS_WITHIN, COOLDOWNS_PASSED, FOCUS_HOLDS_FOR, NOTHING_HAPPENS_FOR, desk_with_two_windows, input, look};

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn alt_tab_never_takes_you_to_a_store_app_on_another_workspace() {
    let (desk, helper) = desk_with_two_windows("alt_tab_store_app", "");
    let store_app = StoreApp::open();
    input::press(&jump(2));
    look::eventually("the Store app and the helper windows hidden on workspace 2", ACTS_WITHIN, || look::hidden(store_app.window) && helper.all_hidden());
    let on_workspace_two = Helper::open(&["des-k functional alt_tab_store_app on workspace 2"]);
    input::bring_to_front_and_keep_it_there(on_workspace_two.windows[0], FOCUS_HOLDS_FOR);
    std::thread::sleep(COOLDOWNS_PASSED);

    input::press(&ALT_TAB);
    look::stays("workspace 2 still shown, the Store app still hidden", NOTHING_HAPPENS_FOR, || look::hidden(store_app.window) && on_workspace_two.all_shown());
    assert!(!desk.log().contains("follow:"), "des-k followed a window Alt+Tab should not have listed:\n{}", desk.log());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_store_app_is_back_in_alt_tab_once_its_workspace_shows_again() {
    let (_desk, helper) = desk_with_two_windows("alt_tab_store_app_back", "");
    let store_app = StoreApp::open();
    input::bring_to_front_and_keep_it_there(store_app.window, FOCUS_HOLDS_FOR);
    input::bring_to_front_and_keep_it_there(helper.windows[0], FOCUS_HOLDS_FOR);
    input::press(&jump(2));
    look::eventually("the Store app hidden on workspace 2", ACTS_WITHIN, || look::hidden(store_app.window));

    input::press(&jump(1));
    look::eventually("the Store app and the helper windows shown on workspace 1", ACTS_WITHIN, || look::shown(store_app.window) && helper.all_shown());
    assert_ne!(look::foreground(), store_app.window, "Windows lists a Store app again when it gets focus, so this test must reach it unfocused");
    input::bring_to_front_and_keep_it_there(helper.windows[0], FOCUS_HOLDS_FOR);

    input::press(&ALT_TAB);
    look::eventually("Alt+Tab to reach the Store app", ACTS_WITHIN, || look::foreground() == store_app.window);
}
