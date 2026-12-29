mod alt_tab;
mod apps;
mod desk;
mod following;
mod helper;
mod input;
mod layout;
mod look;
mod moving;
mod pause;
mod screen_reader;
mod settings_file;
mod shortcuts;
mod store_app;
mod switching;
mod windows_des_k_opens;

use std::time::Duration;

pub const ACTS_WITHIN: Duration = Duration::from_secs(3);
pub const NOTHING_HAPPENS_FOR: Duration = Duration::from_millis(1500);
pub const COOLDOWNS_PASSED: Duration = Duration::from_millis(1200);
pub const FOCUS_HOLDS_FOR: Duration = Duration::from_millis(300);

pub fn desk_with_two_windows(test_name: &str, settings: &str) -> (desk::Desk, helper::Helper) {
    let desk = desk::Desk::start(test_name, settings);
    let helper = helper::Helper::open(&[&format!("des-k functional {test_name} A"), &format!("des-k functional {test_name} B")]);
    input::put_mouse_on_primary_screen();
    input::bring_to_front_and_keep_it_there(helper.windows[0], FOCUS_HOLDS_FOR);
    (desk, helper)
}

#[test]
#[ignore = "a helper process the functional tests start themselves"]
fn helper_windows_process() {
    helper::run_helper_windows_until_killed();
}
