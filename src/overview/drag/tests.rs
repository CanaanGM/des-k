use super::*;
use crate::overview::tests::screen;

fn hwnd(n: usize) -> HWND {
    HWND(std::ptr::without_provenance_mut(n))
}

fn mini(window: HWND, rect: RECT, pinned: bool) -> Slot {
    Slot { hwnd: window, rect, title: String::new(), icon: HICON::default(), pinned, shown_as_card: false, preview: None }
}

fn drag_of(cargo: Cargo, device: &str, workspace: usize) -> Drag {
    let home = Home { device: device.into(), workspace };
    Drag { cargo, home, pressed_at_on_screen: POINT::default(), pressed_screen_scale: 1.0, stage: Stage::StillAClick, would_drop_on: None }
}

fn named_screen(device: &str, shown: usize) -> Screen {
    let mut named = screen(1280, 720, 1.0, shown, 4);
    named.device = device.into();
    named
}

#[test]
fn a_press_on_a_window_drags_that_window_and_on_the_rest_of_its_tile_the_whole_workspace() {
    let mut screen = screen(1280, 720, 1.0, 0, 4);
    let tile = screen.tiles[2].rect;
    let left_half = RECT { right: (tile.left + tile.right) / 2, ..tile };
    screen.tiles[2].minis_back_to_front.push(mini(hwnd(7), left_half, false));
    let on_the_window = POINT { x: tile.left + 2, y: tile.top + 2 };
    let beside_it = POINT { x: tile.right - 2, y: tile.top + 2 };
    assert_eq!(cargo_under(&screen, on_the_window), Some((Cargo::Window(hwnd(7)), 2)));
    assert_eq!(cargo_under(&screen, beside_it), Some((Cargo::WholeWorkspace, 2)));
}

#[test]
fn the_number_under_a_tile_drags_it_too_so_a_workspace_full_of_maximized_windows_can_still_be_picked_up() {
    let mut screen = screen(1280, 720, 1.0, 0, 4);
    let tile = screen.tiles[1].rect;
    screen.tiles[1].minis_back_to_front.push(mini(hwnd(7), tile, false));
    let middle = (tile.left + tile.right) / 2;
    let on_its_number = POINT { x: middle, y: tile.bottom + screen.px(TILE_TO_CHIP + CHIP_H / 2.0) };
    assert_eq!(cargo_under(&screen, on_its_number), Some((Cargo::WholeWorkspace, 1)));
    let below_the_number = POINT { x: middle, y: tile.bottom + screen.px(TILE_TO_CHIP + CHIP_H) + 1 };
    assert_eq!(cargo_under(&screen, below_the_number), None);
}

#[test]
fn the_mark_shows_only_where_a_drop_changes_something_and_is_allowed() {
    let home = |workspace: usize| Home { device: "L".into(), workspace };
    let screens = [named_screen("L", 0), named_screen("R", 0)];
    assert!(would_land(&screens, &home(1), "R", 0) && would_land(&screens, &home(1), "R", 4));
    assert!(would_land(&screens, &home(1), "L", 0) && would_land(&screens, &home(1), "L", 3));
    assert!(!would_land(&screens, &home(1), "L", 1) && !would_land(&screens, &home(1), "L", 2), "beside itself");
    let sized = |device: &str, count: usize| {
        let mut sized = screen(1280, 720, 1.0, 0, count);
        sized.device = device.into();
        sized
    };
    assert!(!would_land(&[sized("L", 2), sized("R", 4)], &home(1), "R", 0), "its screen would keep only 1");
    assert!(!would_land(&[sized("L", 4), sized("R", 9)], &home(1), "R", 0), "that screen is full");
}

#[test]
fn the_whole_band_aims_at_the_nearest_gap_so_you_need_not_hit_the_space_between_two_tiles() {
    let screen = screen(1280, 720, 1.0, 0, 4);
    let at = |x: i32, y: i32| screen.gap_at(POINT { x, y });
    let second = screen.tiles[1].rect;
    let middle = (second.left + second.right) / 2;
    assert_eq!((at(middle - 5, second.top), at(middle + 5, second.top)), (Some(1), Some(2)));
    assert_eq!((at(0, 0), at(1279, second.bottom)), (Some(0), Some(4)));
    assert_eq!(at(middle, screen.band_h()), None, "below the band nothing is aimed at");
}

#[test]
fn the_mark_stands_between_two_tiles_and_just_outside_the_first_and_the_last() {
    let screen = screen(1280, 720, 1.0, 0, 4);
    let mark = |gap: usize| screen.gap_mark(gap).unwrap();
    assert!(mark(0).right < screen.tiles[0].rect.left && mark(0).left > 0);
    for gap in 1..4 {
        assert!(mark(gap).left > screen.tiles[gap - 1].rect.right && mark(gap).right < screen.tiles[gap].rect.left);
    }
    assert!(mark(4).left > screen.tiles[3].rect.right && mark(4).right < 1280);
    assert!(mark(2).top >= 0 && mark(2).top < screen.tiles[1].rect.top, "it reaches above the tiles, so what you drag never covers it whole");
    assert_eq!(screen.gap_mark(5), None);
}

#[test]
fn the_windows_that_will_go_look_picked_up_and_a_pinned_one_does_not_since_it_stays() {
    let (left, right) = (named_screen("L", 1), named_screen("R", 1));
    let (loose, pinned) = (mini(hwnd(7), RECT::default(), false), mini(hwnd(8), RECT::default(), true));
    let workspace = drag_of(Cargo::WholeWorkspace, "L", 1);
    assert!(workspace.carries(&left, 1, &loose));
    assert!(!workspace.carries(&left, 1, &pinned));
    assert!(!workspace.carries(&left, 0, &loose), "another workspace of that screen");
    assert!(!workspace.carries(&right, 1, &loose), "the same number on another screen");
    assert_eq!((workspace.dragged_tile_on(&left), workspace.dragged_tile_on(&right)), (Some(1), None));
}
