use crate::shortcuts::jump;
use crate::{ACTS_WITHIN, desk_with_two_windows, helper, input, look};

fn hidden_window_lines(state: &str) -> Vec<Vec<String>> {
    state
        .lines()
        .filter(|line| line.starts_with("W "))
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

fn line_for(state: &str, window: windows::Win32::Foundation::HWND) -> Option<Vec<String>> {
    let raw = (window.0 as isize).to_string();
    hidden_window_lines(state).into_iter().find(|fields| fields[0].split_whitespace().nth(3) == Some(raw.as_str()))
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn quitting_shows_every_window_des_k_hid() {
    let (mut desk, helper) = desk_with_two_windows("quit_shows_all", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    desk.quit();
    look::eventually("helper windows shown after quit", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_killed_des_k_started_again_adopts_the_windows_it_hid() {
    let (mut desk, helper) = desk_with_two_windows("killed_then_started", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    look::eventually("state.txt lists both hidden windows", ACTS_WITHIN, || helper.windows.iter().all(|&window| line_for(&desk.file("state.txt"), window).is_some()));

    desk.kill();
    assert!(helper.all_hidden(), "the windows stay hidden while des-k is down");
    desk.start_again();
    desk.wait_for_log("loaded saved layout", ACTS_WITHIN);

    input::put_mouse_on_primary_screen();
    input::press(&jump(1));
    look::eventually("the windows the killed copy hid shown again on workspace 1", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn quit_with_nothing_running_shows_what_a_killed_des_k_hid() {
    let (mut desk, helper) = desk_with_two_windows("killed_then_quit", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());
    look::eventually("state.txt lists both hidden windows", ACTS_WITHIN, || helper.windows.iter().all(|&window| line_for(&desk.file("state.txt"), window).is_some()));

    desk.kill();
    desk.show_what_a_stopped_des_k_hid();
    look::eventually("helper windows shown by des-k --quit", ACTS_WITHIN, || helper.all_shown());
    desk.wait_for_log("des-k was not running:", ACTS_WITHIN);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_saved_layout_names_a_program_by_its_exe_file_name_and_keeps_its_title() {
    let (desk, helper) = desk_with_two_windows("state_names", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    look::eventually("state.txt lists the first helper window", ACTS_WITHIN, || line_for(&desk.file("state.txt"), helper.windows[0]).is_some());
    let fields = line_for(&desk.file("state.txt"), helper.windows[0]).unwrap();
    assert_eq!(fields[1], helper::exe_name(), "the exe field is the file name alone, never a path");
    assert_eq!(fields[3], helper::title_of(helper.windows[0]), "with restore on, the title is kept so a reboot can match the window");
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn with_restore_off_the_saved_layout_keeps_no_titles() {
    let (desk, helper) = desk_with_two_windows("state_no_titles", "[restore]\nenabled = false\n");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    look::eventually("state.txt lists the first helper window", ACTS_WITHIN, || line_for(&desk.file("state.txt"), helper.windows[0]).is_some());
    let fields = line_for(&desk.file("state.txt"), helper.windows[0]).unwrap();
    assert_eq!(fields[1], helper::exe_name());
    assert_eq!(fields.get(3).map(String::as_str).unwrap_or_default(), "", "restore is off, so no window title is written to disk");
}
