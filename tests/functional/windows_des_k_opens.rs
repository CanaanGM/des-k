use windows::Win32::Foundation::{HWND, POINT};

use crate::desk::{Desk, Opening};
use crate::shortcuts::{ENTER, ESCAPE, FINDER, NEXT, OVERVIEW, digit, jump};
use crate::{ACTS_WITHIN, NOTHING_HAPPENS_FOR, desk_with_two_windows, helper, input, look, screen_reader};

const FINDER_CLASS: &str = "des-k-finder";
const OVERVIEW_CLASS: &str = "des-k-overview";
const WELCOME_CLASS: &str = "des-k-welcome";
const WHATS_NEW_CLASS: &str = "des-k-whats-new";

fn finder_shown() -> bool {
    look::shown_window_of_class(FINDER_CLASS).is_some()
}

fn overview_shown() -> bool {
    look::shown_window_of_class(OVERVIEW_CLASS).is_some()
}

fn has_the_keyboard(class: &str) -> bool {
    look::class_of(look::foreground()) == class
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_finder_finds_a_hidden_window_by_its_title_and_takes_you_to_it() {
    let (desk, helper) = desk_with_two_windows("finder_jump", "");
    let wanted = helper.windows[1];
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    input::press_and_let_des_k_take_focus(&FINDER);
    look::eventually("the finder to open", ACTS_WITHIN, finder_shown);
    look::eventually("the finder to have the keyboard", ACTS_WITHIN, || has_the_keyboard(FINDER_CLASS));
    desk.wait_for_log("finder: opened on", ACTS_WITHIN);
    input::type_text(&helper::title_of(wanted));
    input::press(&ENTER);

    look::eventually("the finder closed and the found window shown", ACTS_WITHIN, || !finder_shown() && look::shown(wanted));
    desk.wait_for_log(&format!("finder: -> {} ({} workspace 1)", helper::exe_name(), desk.screen_id()), ACTS_WITHIN);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn escape_closes_the_finder_and_goes_nowhere() {
    let (_desk, helper) = desk_with_two_windows("finder_escape", "");
    input::press(&jump(2));
    look::eventually("helper windows hidden on workspace 2", ACTS_WITHIN, || helper.all_hidden());

    input::press_and_let_des_k_take_focus(&FINDER);
    look::eventually("the finder to open", ACTS_WITHIN, finder_shown);
    look::eventually("the finder to have the keyboard", ACTS_WITHIN, || has_the_keyboard(FINDER_CLASS));
    input::press(&ESCAPE);

    look::eventually("the finder to close", ACTS_WITHIN, || !finder_shown());
    look::stays("the helper windows stay hidden", NOTHING_HAPPENS_FOR, || helper.all_hidden());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn the_overview_opens_on_win_tab_and_escape_closes_it_where_you_were() {
    let (desk, helper) = desk_with_two_windows("overview_escape", "");

    input::press_and_let_des_k_take_focus(&OVERVIEW);
    look::eventually("the overview to open", ACTS_WITHIN, overview_shown);
    look::eventually("the overview to have the keyboard", ACTS_WITHIN, || has_the_keyboard(OVERVIEW_CLASS));
    desk.wait_for_log("overview: opened on 1 screen(s)", ACTS_WITHIN);
    input::press(&ESCAPE);

    look::eventually("the overview to close", ACTS_WITHIN, || !overview_shown());
    look::stays("the helper windows stay shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

pub fn open_the_overview() -> HWND {
    input::press_and_let_des_k_take_focus(&OVERVIEW);
    look::eventually("the overview to open", ACTS_WITHIN, overview_shown);
    look::eventually("the overview to have the keyboard", ACTS_WITHIN, || has_the_keyboard(OVERVIEW_CLASS));
    look::shown_window_of_class(OVERVIEW_CLASS).expect("the overview is open")
}

fn the_overview_stays_open_with_no_indicator_on(what: &str) {
    look::stays(&format!("the overview stays open with no indicator over it on {what}"), NOTHING_HAPPENS_FOR, || overview_shown() && look::shown_window_of_class(look::INDICATOR_CLASS).is_none());
}

fn you_stay_where_you_switched_with_focus_off_the_hidden_windows(helper: &helper::Helper) {
    look::stays("the helper windows stay hidden and none of them has the keyboard", NOTHING_HAPPENS_FOR, || helper.all_hidden() && !helper.windows.contains(&look::foreground()));
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn numbers_and_switch_keys_in_the_overview_switch_and_keep_it_open_until_win_tab() {
    let (_desk, helper) = desk_with_two_windows("overview_keys", "");
    open_the_overview();

    input::press(&[digit(3)]);
    look::eventually("the number 3 hides the helper windows", ACTS_WITHIN, || helper.all_hidden());
    the_overview_stays_open_with_no_indicator_on("a number");
    input::press(&jump(1));
    look::eventually("Win+1 shows the helper windows again", ACTS_WITHIN, || helper.all_shown());
    the_overview_stays_open_with_no_indicator_on("Win+1");
    input::press(&NEXT);
    look::eventually("the next key hides the helper windows", ACTS_WITHIN, || helper.all_hidden());
    the_overview_stays_open_with_no_indicator_on("the next key");

    input::press_and_let_des_k_take_focus(&OVERVIEW);
    look::eventually("Win+Tab closes the overview", ACTS_WITHIN, || !overview_shown());
    you_stay_where_you_switched_with_focus_off_the_hidden_windows(&helper);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_tile_click_shows_that_workspace_and_a_double_click_goes_there() {
    let (_desk, helper) = desk_with_two_windows("overview_tiles", "");
    let tiles = screen_reader::workspace_tile_centers(open_the_overview());
    assert_eq!(tiles.len(), 4, "the overview shows one tile per workspace");

    input::click_at(tiles[2]);
    look::eventually("a click on tile 3 hides the helper windows", ACTS_WITHIN, || helper.all_hidden());
    the_overview_stays_open_with_no_indicator_on("a tile click");
    input::click_at(tiles[0]);
    look::eventually("a click on tile 1 shows the helper windows again", ACTS_WITHIN, || helper.all_shown());
    the_overview_stays_open_with_no_indicator_on("a tile click");

    input::double_click_at(tiles[1]);
    look::eventually("a double click on tile 2 closes the overview", ACTS_WITHIN, || !overview_shown());
    you_stay_where_you_switched_with_focus_off_the_hidden_windows(&helper);
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_tile_dragged_before_another_takes_its_number_with_its_name_and_the_overview_stays_open() {
    let (desk, helper) = desk_with_two_windows("overview_reorder", "[names]\nws2 = \"Code\"\n");
    let tiles = screen_reader::workspace_tile_centers(open_the_overview());
    let past_the_first_tile = POINT { x: tiles[0].x - (tiles[1].x - tiles[0].x) * 3 / 4, y: tiles[0].y };

    input::drag(tiles[1], past_the_first_tile);
    desk.wait_for_log("workspace 2 is now", ACTS_WITHIN);
    the_overview_stays_open_with_no_indicator_on("a dragged tile");
    look::stays("the helper windows stay shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
    let settings = std::fs::read_to_string(desk.settings_path()).unwrap();
    assert!(settings.contains("ws1 = \"Code\"") && !settings.contains("ws2 = "), "the name did not go with its workspace:\n{settings}");

    input::press(&[digit(1)]);
    look::eventually("1 is now the empty workspace, so the helper windows hide", ACTS_WITHIN, || helper.all_hidden());
    input::press(&[digit(2)]);
    look::eventually("the helper windows' workspace is now 2", ACTS_WITHIN, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn a_first_start_writes_the_default_settings_and_opens_the_welcome_once() {
    let opening = Opening { settings_file: false, ..Opening::default() };
    let mut desk = Desk::start_with("first_start", &opening, "");

    look::eventually("the welcome window to open", ACTS_WITHIN, || look::shown_window_of_class(WELCOME_CLASS).is_some());
    assert!(desk.log().contains("settings: wrote defaults to settings.toml"), "no defaults line in the log:\n{}", desk.log());
    let settings = std::fs::read_to_string(desk.settings_path()).unwrap();
    assert!(settings.contains("[shortcuts]"), "the defaults were not written:\n{settings}");
    assert!(settings.contains("first_run_seen = true"), "the welcome is not marked seen at once, so a crash would open it again:\n{settings}");
    assert!(look::shown_window_of_class(WHATS_NEW_CLASS).is_none(), "a first start shows the welcome, not what's new");

    desk.quit();
    desk.start_again();
    look::stays("the welcome does not open a second time", NOTHING_HAPPENS_FOR, || look::shown_window_of_class(WELCOME_CLASS).is_none());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn starting_a_newer_version_shows_whats_new_once_and_marks_it_seen() {
    let opening = Opening { first_lines: "first_run_seen = true\nwhats_new_seen = \"0.9.0\"\n".to_string(), ..Opening::default() };
    let mut desk = Desk::start_with("whats_new", &opening, "");

    look::eventually("what's new to open", ACTS_WITHIN, || look::shown_window_of_class(WHATS_NEW_CLASS).is_some());
    desk.wait_for_log(&format!("what's new: shown for {}", env!("CARGO_PKG_VERSION")), ACTS_WITHIN);
    let settings = std::fs::read_to_string(desk.settings_path()).unwrap();
    assert!(settings.contains(&format!("whats_new_seen = \"{}\"", env!("CARGO_PKG_VERSION"))), "what's new is not marked seen:\n{settings}");

    desk.quit();
    desk.start_again();
    look::stays("what's new does not open a second time", NOTHING_HAPPENS_FOR, || look::shown_window_of_class(WHATS_NEW_CLASS).is_none());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn on_a_windows_layout_des_k_does_not_know_a_switch_hides_nothing() {
    let opening = Opening { arguments: &["--pretend-unknown-windows"], ..Opening::default() };
    let desk = Desk::start_with("unknown_layout", &opening, "");
    let helper = crate::helper::Helper::open(&["des-k functional unknown_layout A"]);
    input::put_mouse_on_primary_screen();

    input::press(&NEXT);
    desk.wait_for_log(&format!("{}: workspace 2/4 (hiding is off on this Windows)", desk.screen_id()), ACTS_WITHIN);
    look::stays("the helper window stays shown", NOTHING_HAPPENS_FOR, || helper.all_shown());
}

#[test]
#[ignore = "drives the real desktop: cargo test --test functional -- --ignored --test-threads=1, with your des-k quit"]
fn every_log_line_starts_with_its_time_its_offset_and_its_level() {
    let mut desk = Desk::start("log_format", "");
    let log = desk.quit();

    assert!(log.lines().next().is_some_and(|line| line.contains(&format!("INFO  des-k {} started: Windows", env!("CARGO_PKG_VERSION")))), "the first line names the version and Windows:\n{log}");
    let malformed: Vec<&str> = log.lines().filter(|line| !is_a_log_line(line)).collect();
    assert!(malformed.is_empty(), "lines without time, offset and level: {malformed:?}");
}

fn is_a_log_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    let digits_at = |positions: &[usize]| positions.iter().all(|&at| bytes.get(at).is_some_and(u8::is_ascii_digit));
    let separators = [(4, b'-'), (7, b'-'), (10, b' '), (13, b':'), (16, b':'), (19, b'.'), (23, b' '), (27, b':'), (30, b' ')];
    let level = line.get(31..37);
    line.len() > 37
        && digits_at(&[0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22, 25, 26, 28, 29])
        && separators.iter().all(|&(at, separator)| bytes[at] == separator)
        && matches!(bytes[24], b'+' | b'-')
        && matches!(level, Some("INFO  " | "WARN  " | "ERROR "))
}

#[test]
fn the_log_line_check_accepts_des_ks_format_and_refuses_others() {
    assert!(is_a_log_line("2026-12-14 12:25:49.814 +03:00 INFO  des-k running"));
    assert!(is_a_log_line("2026-12-14 12:25:49.814 -05:30 WARN  settings: x"));
    assert!(is_a_log_line("2026-12-14 12:25:49.814 +00:00 ERROR cannot"));
    assert!(!is_a_log_line("des-k running"));
    assert!(!is_a_log_line("2026-12-14 12:25:49 +03:00 INFO  no milliseconds"));
    assert!(!is_a_log_line("2026-12-14 12:25:49.814 +03:00 DEBUG unknown level"));
}
