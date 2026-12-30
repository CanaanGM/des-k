use super::*;

fn button(app_id: &str, name: &str) -> Button {
    Button { app_id: app_id.into(), name: name.into() }
}

fn window(raw: isize, app_id: &str, title: &str) -> Window {
    Window { raw, app_id: app_id.into(), title: title.into() }
}

fn found(raws: &[isize]) -> Order {
    Order { on_the_taskbar: raws.to_vec(), not_found: vec![] }
}

#[test]
fn windows_follow_their_buttons_whatever_their_stacking_so_a_dragged_order_is_the_one_kept() {
    let buttons = [button("Browser", "Mail - Browser - 1 running window"), button("Explorer", "Photos - File Explorer - 1 running window"), button("Chat", "Chat - 1 running window")];
    let stacked = [window(1, "Browser", "Mail - Browser"), window(3, "Chat", "Chat"), window(2, "Explorer", "Photos - File Explorer")];
    assert_eq!(order_of(&stacked, &buttons), found(&[1, 2, 3]));
}

#[test]
fn two_windows_of_one_app_are_told_apart_by_title_the_longest_first_so_a_shorter_one_never_takes_its_button() {
    let buttons = [button("Browser", "Mail - Browser - 1 running window"), button("Editor", "Notes - 1 running window"), button("Browser", "Mail - 1 running window")];
    let windows = [window(1, "Browser", "Mail"), window(2, "Browser", "Mail - Browser"), window(3, "Editor", "Notes")];
    assert_eq!(order_of(&windows, &buttons), found(&[2, 3, 1]));
}

#[test]
fn windows_with_one_app_and_one_title_keep_the_order_they_had_since_nothing_tells_them_apart() {
    let buttons = [button("Editor", "Untitled - 1 running window"), button("Chat", "Chat"), button("Editor", "Untitled - 1 running window")];
    let windows = [window(8, "Editor", "Untitled"), window(7, "Editor", "Untitled"), window(9, "Chat", "Chat")];
    assert_eq!(order_of(&windows, &buttons), found(&[8, 9, 7]));
}

#[test]
fn combined_buttons_name_the_app_so_its_windows_share_one_place_and_keep_their_own_order() {
    let buttons = [button("Chat", "Chat - 1 running window"), button("Browser", "Browser - 2 running windows"), button("Explorer", "File Explorer - 1 running window")];
    let windows = [window(1, "Explorer", "Photos"), window(2, "browser", "Mail"), window(3, "Browser", "News"), window(4, "Chat", "General")];
    assert_eq!(order_of(&windows, &buttons), found(&[4, 2, 3, 1]));
}

#[test]
fn a_window_whose_app_windows_does_not_name_is_found_by_its_title() {
    let buttons = [button("Chat", "Chat"), button("", "Tool window - 1 running window"), button("Editor", "Notes")];
    let windows = [window(1, "Editor", "Notes"), window(2, "", "Tool window"), window(3, "Other id", "Chat")];
    assert_eq!(order_of(&windows, &buttons), found(&[3, 2, 1]));
}

#[test]
fn a_window_with_no_button_is_reported_not_guessed() {
    let buttons = [button("Chat", "Chat"), button("Editor", "Notes")];
    let windows = [window(1, "Editor", "Notes"), window(2, "Hidden in the overflow", "Far right"), window(3, "Chat", "Chat"), window(4, "", "")];
    assert_eq!(order_of(&windows, &buttons), Order { on_the_taskbar: vec![3, 1], not_found: vec![2, 4] });
    assert_eq!(order_of(&windows[..1], &[]), Order { on_the_taskbar: vec![], not_found: vec![1] });
}

#[test]
fn buttons_are_read_the_way_the_taskbar_runs_so_a_right_to_left_windows_is_not_kept_backwards() {
    let at = |left: i32, top: i32| RECT { left, top, right: left + 40, bottom: top + 40 };
    let sorted = |direction: Direction, mut places: Vec<RECT>| {
        places.sort_by_key(|place| direction.position(place));
        places
    };
    assert_eq!(sorted(Direction::LeftToRight, vec![at(90, 0), at(10, 0), at(50, 0)]), [at(10, 0), at(50, 0), at(90, 0)]);
    assert_eq!(sorted(Direction::RightToLeft, vec![at(10, 0), at(90, 0), at(50, 0)]), [at(90, 0), at(50, 0), at(10, 0)]);
    assert_eq!(sorted(Direction::TopDown, vec![at(0, 90), at(0, 10)]), [at(0, 10), at(0, 90)]);
}
