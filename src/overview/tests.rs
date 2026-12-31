use super::*;
use crate::ws::rearrange::Refused;
use super::drag::{Aim, Cargo, Home};
use super::draw::{draw_close_x, paint_ghost_tile, paint_screen};
use super::layout::{Slot, intersect, place_in, spread, tile_strip};
use super::switching::focus_back_after_a_switch;
use crate::ui::{DARK, LIGHT, fonts::Fonts};
use windows::core::Error;

pub(super) fn screen(w: i32, h: i32, scale: f32, shown: usize, workspaces: usize) -> Screen {
    let monitor_rect = RECT { left: 0, top: 0, right: w, bottom: h };
    let tiles = tile_strip(w, h, workspaces, scale).into_iter().map(|rect| Tile { rect, minis_back_to_front: Vec::new(), name: String::new(), picture_file: None, decoded_picture: None }).collect();
    Screen { device: "D".into(), popup: HWND::default(), monitor_rect, scale, shown, tiles, slots: Vec::new(), spread_cell_w: 0, labels_laid_out_for: Labels::Hover, tile_face: Face::Card, hover_close_button: HWND::default(), note: None, first_full_paint_done: false, tree: Tree::default(), marked_by_workspace: Vec::new() }
}

#[test]
fn only_access_denied_blames_an_admin_window_so_a_note_never_blames_the_wrong_thing() {
    assert_eq!(close_note(&Error::from_hresult(ERROR_ACCESS_DENIED.to_hresult())), Note::CantCloseAdmin);
    assert_eq!(close_note(&Error::from_hresult(windows::Win32::Foundation::E_FAIL)), Note::CantClose);
    assert_eq!(Note::CantCloseAdmin.words().line, "Can't close an admin window");
    assert_eq!(Note::CantClose.words().line, "Can't close this window");
    assert!(!Note::DidntClose.words().warns && Note::CantMove.words().warns, "a window coming back is news, not a warning: nothing failed");
}

fn place(raw: usize, device: &str, on_screen: bool) -> ws::views::Place {
    ws::views::Place { hwnd: HWND(raw as *mut _), device: device.into(), workspace: 0, on_screen, screen: String::new(), pinned: false, unplugged: false, ws_name: String::new() }
}

#[test]
fn closing_after_a_switch_never_gives_focus_to_a_window_the_switch_hid() {
    let came_from = HWND(0x10 as *mut _);
    let hid_by_the_switch = [place(0x30, "R", true), place(0x20, "L", true), place(0x10, "L", false)];
    assert_eq!(focus_back_after_a_switch(&hid_by_the_switch, came_from, "L"), HWND(0x20 as *mut _), "the front window of the workspace now shown there");
    let other_screen_switched = [place(0x30, "R", true), place(0x10, "L", true)];
    assert_eq!(focus_back_after_a_switch(&other_screen_switched, came_from, "R"), came_from, "a window still in view keeps focus");
    let now_empty = [place(0x30, "R", true), place(0x10, "L", false)];
    assert_eq!(focus_back_after_a_switch(&now_empty, came_from, "L"), HWND::default(), "an empty workspace gives the desktop");
}

#[test]
fn the_speed_line_flags_an_open_over_the_limit_so_a_slow_one_is_easy_to_find() {
    assert_eq!(speed_line(3, 100), "overview: shown on 3 screens in 100 ms");
    assert_eq!(speed_line(3, 101), "overview: shown on 3 screens in 101 ms (over the 100 ms limit)");
}

#[test]
fn the_keys_show_only_on_the_screen_they_act_on_and_a_note_on_its_own_screen() {
    let mut session = Session {
        screens: vec![screen(1280, 720, 1.0, 0, 4), screen(1280, 720, 1.0, 0, 4)],
        came_from: HWND::default(),
        hovered: None,
        hovered_tile: None,
        selected: Selected { screen: 1, window: None },
        closing: Vec::new(),
        drag: None,
        laid_out_from: Vec::new(),
        fade_in_started: None,
        popups_alpha: 255,
        key_pressed_at_tick: 0,
        speed_logged: false,
        slides_gen_tiles_took: 0,
    };
    assert_eq!((session.bar(0), session.bar(1)), (None, Some(Bar::Keys)));
    session.screens[0].note = Some(Note::CantMove);
    assert_eq!((session.bar(0), session.bar(1)), (Some(Bar::Note(Note::CantMove)), Some(Bar::Keys)));
    let home = Home { device: "D".into(), workspace: 0 };
    session.drag = Some(Drag { cargo: Cargo::Window(HWND::default()), home, pressed_at_on_screen: POINT::default(), pressed_screen_scale: 1.0, stage: Stage::Cancelled, would_drop_on: None });
    assert_eq!(session.bar(1), Some(Bar::Keys), "a press that is not moving says nothing new");
}

#[test]
fn live_rebuilds_only_on_a_real_change_so_previews_never_blink_and_not_live_only_drops_what_went() {
    let window = |n: usize| HWND(std::ptr::without_provenance_mut(n));
    let lives = |n: usize, workspace: usize, on_screen: bool| (window(n), "D".to_string(), workspace, on_screen);
    let before = [lives(1, 0, true), lives(2, 1, false), lives(3, 0, true)];
    assert_eq!(refresh_plan(true, &before, &before), Refresh::Nothing);
    let moved = [lives(1, 0, true), lives(2, 2, false), lives(3, 0, true)];
    assert_eq!(refresh_plan(true, &before, &moved), Refresh::Rebuild);
    let opened = [lives(4, 0, true), lives(1, 0, true), lives(2, 1, false), lives(3, 0, true)];
    assert_eq!(refresh_plan(true, &before, &opened), Refresh::Rebuild);
    assert_eq!(refresh_plan(false, &before, &opened), Refresh::Nothing, "new windows wait for the next open");
    assert_eq!(refresh_plan(false, &before, &moved), Refresh::Nothing, "the rest stay put");
    let went = [lives(4, 0, true), lives(3, 0, true)];
    assert_eq!(refresh_plan(false, &before, &went), Refresh::DropGone(vec![window(1), window(2)]));
}

pub(super) fn design_windows() -> Vec<(&'static str, usize, RECT, bool)> {
    let rect = |left: i32, top: i32, right: i32, bottom: i32| RECT { left, top, right, bottom };
    vec![
        ("Administrator: PowerShell", 0, rect(0, 0, 1280, 672), false),
        ("Settings", 0, rect(180, 70, 900, 610), false),
        ("des-k issues · GitHub - Google Chrome", 1, rect(0, 0, 760, 672), false),
        ("overview.rs - des-k - Visual Studio Code", 1, rect(600, 0, 1280, 672), false),
        ("Downloads - File Explorer", 1, rect(120, 300, 660, 640), false),
        ("notes.txt - Notepad", 1, rect(880, 360, 1240, 660), false),
        ("Spotify Premium", 1, rect(240, 80, 1060, 600), false),
        ("Inbox - Outlook", 2, rect(80, 30, 1200, 660), false),
    ]
}

pub(super) fn laid_out(scale: f32, shown: usize, workspaces: usize, windows: &[(&str, usize, RECT, bool)], cards: &[&str], labels: Labels) -> Screen {
    let (w, h) = ((1280.0 * scale) as i32, (720.0 * scale) as i32);
    let mut screen = screen(w, h, scale, shown, workspaces);
    let px = |rect: RECT| RECT { left: (rect.left as f32 * scale) as i32, top: (rect.top as f32 * scale) as i32, right: (rect.right as f32 * scale) as i32, bottom: (rect.bottom as f32 * scale) as i32 };
    let window = |i: usize| HWND(std::ptr::without_provenance_mut(i + 10));
    for (i, (_, workspace, rect, pinned)) in windows.iter().enumerate() {
        for (k, tile) in screen.tiles.iter_mut().enumerate() {
            if (*pinned && k == shown) || (!pinned && *workspace == k) {
                let full = place_in(px(*rect), screen.monitor_rect, tile.rect);
                if let Some(rect) = intersect(full, tile.rect) {
                    tile.minis_back_to_front.push(Slot { hwnd: window(i), rect, title: String::new(), icon: HICON::default(), pinned: false, shown_as_card: cards.contains(&windows[i].0), preview: None });
                }
            }
        }
    }
    let mine: Vec<usize> = (0..windows.len()).filter(|&i| windows[i].1 == shown || windows[i].3).collect();
    let label_band = if labels == Labels::None { 0 } else { screen.px(LABEL_BAND) };
    let (rects, cell_w) = spread(screen.spread_area(), &mine.iter().map(|&i| px(windows[i].2)).collect::<Vec<_>>(), screen.px(SLOT_GAP), label_band);
    screen.spread_cell_w = cell_w;
    screen.labels_laid_out_for = labels;
    screen.slots = mine.iter().zip(rects).map(|(&i, rect)| Slot { hwnd: window(i), rect, title: windows[i].0.into(), icon: HICON::default(), pinned: windows[i].3, shown_as_card: cards.contains(&windows[i].0), preview: None }).collect();
    screen
}

pub(super) fn pixels(screen: &Screen, marks: &Marks, theme: Theme, (w, h): (i32, i32), at: (i32, i32)) -> Vec<u32> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    unsafe {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let old = SelectObject(dc, bitmap.into());
        paint_screen(dc, (w, h), screen, marks, at, theme);
        let _ = GdiFlush();
        let out = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        out
    }
}

#[test]
#[ignore]
fn render() {
    ui::canvas::gdiplus();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("overview");
    std::fs::create_dir_all(&dir).unwrap();
    let code = HWND(std::ptr::without_provenance_mut(13));
    let web = HWND(std::ptr::without_provenance_mut(12));
    let note = HWND(std::ptr::without_provenance_mut(15));
    let mut many = design_windows();
    for (i, title) in ["Pull requests · des-k - Google Chrome", "des-k - File Explorer", "todo.txt - Notepad", "Calendar", "Photos"].iter().enumerate() {
        many.push((title, 1, RECT { left: 60 * i as i32, top: 40, right: 60 * i as i32 + 700, bottom: 560 }, false));
    }
    let mut pinned = design_windows();
    pinned.push(("Chat | Microsoft Teams", 0, RECT { left: 700, top: 120, right: 1240, bottom: 600 }, true));
    pinned.push(("Calculator", 1, RECT { left: 960, top: 60, right: 1280, bottom: 560 }, false));
    let one = vec![design_windows()[3]];
    let three = design_windows().into_iter().filter(|window| window.1 == 1).take(3).collect::<Vec<_>>();
    type Set = (Vec<(&'static str, usize, RECT, bool)>, usize, usize, Labels, &'static [&'static str]);
    let states: Vec<(&str, Set, Marks)> = vec![
        ("opened", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("hover", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), hovered: Some(web), bar: Some(Bar::Keys), ..Marks::default() }),
        ("always", (design_windows(), 1, 4, Labels::Always, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("none", (design_windows(), 1, 4, Labels::None, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("tile-hover", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), hovered_tile: Some(2), bar: Some(Bar::Keys), ..Marks::default() }),
        ("empty", (design_windows(), 3, 4, Labels::Hover, &[]), Marks { bar: Some(Bar::Keys), ..Marks::default() }),
        ("nine", (design_windows(), 1, 9, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("pinned-card", (pinned, 1, 4, Labels::Always, &["Calculator"]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("one", (one, 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("three", (three, 1, 4, Labels::Hover, &[]), Marks { selected: Some(web), bar: Some(Bar::Keys), ..Marks::default() }),
        ("twelve", (many, 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("drag-tile", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { dragged: Some(note), aim: Some(Aim::Tile(2)), bar: Some(Bar::Drag), ..Marks::default() }),
        ("drag-spread", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { aim: Some(Aim::Spread), bar: Some(Bar::Drag), ..Marks::default() }),
        ("drag-workspace", (design_windows(), 0, 4, Labels::Hover, &["Settings", "Spotify Premium"]), Marks { dragged_tile: Some(1), aim: Some(Aim::Gap(3)), bar: Some(Bar::DragWorkspace), ..Marks::default() }),
        ("workspace-too-few", (design_windows(), 1, 2, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Note(Note::CantMoveWorkspace(Refused::LeavesTooFew))), ..Marks::default() }),
        ("some-stayed", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Note(Note::SomeStayed)), ..Marks::default() }),
        ("cant-move", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Note(Note::CantMove)), ..Marks::default() }),
        ("cant-close-admin", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Note(Note::CantCloseAdmin)), ..Marks::default() }),
        ("cant-close", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Note(Note::CantClose)), ..Marks::default() }),
        ("didnt-close", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(note), bar: Some(Bar::Note(Note::DidntClose)), ..Marks::default() }),
        ("wants", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("wants-drag", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { dragged: Some(note), aim: Some(Aim::Tile(2)), bar: Some(Bar::Drag), ..Marks::default() }),
        ("names", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("names-nine", (design_windows(), 1, 9, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
        ("names-wants", (design_windows(), 1, 4, Labels::Hover, &[]), Marks { selected: Some(code), bar: Some(Bar::Keys), ..Marks::default() }),
    ];
    let outlook_on_3_and_powershell_on_1_marked = |name: &str| if name.contains("wants") { vec![(0, HWND(std::ptr::without_provenance_mut(10))), (2, HWND(std::ptr::without_provenance_mut(17)))] } else { vec![] };
    let named = |name: &str| -> Vec<&str> {
        match name {
            "names-nine" => vec!["Mail", "Code", "Research and reading", "Music", "設計レビュー", "Chat 💬", "", "Admin and billing", "ألعاب الفيديو"],
            name if name.starts_with("names") => vec!["Mail", "Code", "", "Music"],
            _ => vec![],
        }
    };
    let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
    let themes: [(&str, Theme, f32, u32); 5] = [("light", LIGHT, 1.0, 0xCFD9EE), ("dark", DARK, 1.0, 0x1A2030), ("hc", aquatic, 1.0, 0x000000), ("desert", desert, 1.0, 0xFFFAEF), ("light-150", LIGHT, 1.5, 0xCFD9EE)];
    for (theme_name, theme, scale, wallpaper_color) in themes {
        for (name, (windows, shown, workspaces, labels, cards), marks) in &states {
            let mut screen = laid_out(scale, *shown, *workspaces, windows, cards, *labels);
            screen.tile_face = Face::Color(wallpaper_color);
            screen.marked_by_workspace = outlook_on_3_and_powershell_on_1_marked(name);
            screen.tiles.iter_mut().zip(named(name)).for_each(|(tile, name)| tile.name = name.into());
            let (w, h) = screen.size();
            let path = dir.join(format!("{name}-{theme_name}.png"));
            ui::tests::save_png(w, h, &path, |dc| {
                paint_screen(dc, (w, h), &screen, marks, (0, 0), theme);
                draw_flat_stand_ins_for_what_dwm_draws(dc, &screen, marks, theme, scale);
            });
            if let Some(tile) = marks.dragged_tile.map(|i| &screen.tiles[i]) {
                let (w, h) = screen.tile_size();
                ui::tests::save_png(w, h, &dir.join(format!("{name}-ghost-{theme_name}.png")), |dc| paint_ghost_tile(dc, (w, h), &screen, tile, theme));
            }
        }
    }
}

fn draw_flat_stand_ins_for_what_dwm_draws(dc: HDC, screen: &Screen, marks: &Marks, theme: Theme, scale: f32) {
    let fonts = Fonts::new(scale);
    let c = Canvas::new(dc, true, scale, theme, &fonts);
    let stand_in = if theme.hc { 0x000000 } else if theme.dark { 0x3A3F4A } else { 0xFFFFFF };
    for slot in screen.all_previews().filter(|slot| !slot.shown_as_card) {
        let rect = slot.rect;
        let faded = marks.dragged == Some(slot.hwnd) && !theme.hc;
        let color = if faded { mix(theme.b.bg, stand_in, 0.4) } else { stand_in };
        let dip = (rect.left as f32 / scale, rect.top as f32 / scale, (rect.right - rect.left) as f32 / scale, (rect.bottom - rect.top) as f32 / scale);
        c.fill_rr(dip, 0.0, op(color));
        c.fill_rr((dip.0, dip.1, dip.2, dip.3.min(12.0)), 0.0, op(mix(color, 0x808080, 0.25)));
    }
    if let Some(at) = marks.hovered.and_then(|window| screen.close_button_spot(window)) {
        draw_close_x(&c, at.x as f32 / scale, at.y as f32 / scale, false);
    }
}
