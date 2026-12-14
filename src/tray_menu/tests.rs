use super::*;
use crate::settings::{CTRL, WIN};
use crate::ui::{DARK, LIGHT, fonts::Fonts};

fn screen(name: &str, (x, y, w, h): (i32, i32, i32, i32), active: usize, main: bool) -> TrayScreen {
    TrayScreen { name: name.into(), rect: RECT { left: x, top: y, right: x + w, bottom: y + h }, active, main, ws_name: String::new() }
}

fn named(s: TrayScreen, ws_name: &str) -> TrayScreen {
    TrayScreen { ws_name: ws_name.into(), ..s }
}

#[test]
fn a_chip_line_cuts_the_workspace_name_to_ten_letters_before_the_screen_since_the_screen_is_what_the_line_is_about() {
    let fonts = Fonts::new(1.0);
    measure(|dc| {
        let c = Canvas::new(dc, false, 1.0, LIGHT, &fonts);
        let room = CONTENT_RIGHT - CONTENT_X - 20.0 - 6.0;
        let fits = |(a, b): &(String, String)| c.width(a, F::Small) + c.width(SEP, F::Small) + c.width(b, F::Small) <= room;
        assert_eq!(tray_cut(&c, "DELL U2720Q", "Code", room), ("DELL U2720Q".into(), "Code".into()));
        let name_cut = tray_cut(&c, "DELL U2720Q #1", "Quarterly planning and budget 26", room);
        assert!(name_cut.0 == "DELL U2720Q #1" && name_cut.1.ends_with('…') && name_cut.1.chars().count() > 10 && fits(&name_cut), "{name_cut:?}");
        let both = tray_cut(&c, "Studio monitor above the desk 32 #2", "Quarterly planning and budget 26", room);
        assert!(both.0.starts_with("Studio") && both.0.ends_with("… #2") && both.1.chars().count() <= 11 && fits(&both), "{both:?}");
        let long = "LG ULTRAGEAR 27GR95QE OLED Gaming Monitor and then some more words";
        assert_eq!(tray_cut(&c, long, "", room), (c.fit(long, F::Small, room), String::new()));
    });
}

fn menu(screens: Vec<TrayScreen>) -> Menu {
    Menu { version: "0.3.0".into(), screens, broken: false, hints_key: None, paused: false, swipes_off: false, log_file_exists: true, check: Check::Ready, quit: Quit::Plain }
}

fn wall_on_a_grid_of_16_by_9_units(units: &[(i32, i32, i32, i32, usize)]) -> Vec<TrayScreen> {
    units.iter().enumerate().map(|(i, &(x, y, w, h, workspace_number))| screen(&format!("Screen {}", i + 1), (x * 240, y * 240, w * 240, h * 240), workspace_number - 1, i == 0)).collect()
}

#[test]
fn the_map_fits_and_keeps_the_arrangement_and_no_screen_is_too_small_to_see_or_point_at() {
    let twelve: Vec<RECT> = (0..12).map(|i| RECT { left: (i % 4) * 3840, top: (i / 4) * 2160, right: (i % 4 + 1) * 3840, bottom: (i / 4 + 1) * 2160 }).collect();
    let (boxes, h) = screen_map(&twelve);
    assert!(h <= MAP_H);
    assert!(boxes.iter().all(|&(x, y, w, bh)| x >= 0.0 && x + w <= MAP_W && y + bh <= MAP_H && w >= MAP_SCREEN_LEAST_SIDE && bh >= MAP_SCREEN_LEAST_SIDE), "{boxes:?}");
    assert!(boxes[0].0 < boxes[1].0 && boxes[0].1 < boxes[4].1, "the arrangement is kept");
    let small_beside_a_huge_one_grows_the_map_rather_than_lose_it = [RECT { left: 0, top: 0, right: 20000, bottom: 8000 }, RECT { left: 20000, top: 0, right: 20400, bottom: 300 }];
    let (boxes, _) = screen_map(&small_beside_a_huge_one_grows_the_map_rather_than_lose_it);
    assert!(boxes[1].2 >= MAP_SCREEN_LEAST_SIDE - 0.5 && boxes[1].3 >= MAP_SCREEN_LEAST_SIDE - 0.5, "{boxes:?}");
}

#[test]
fn a_screen_says_its_workspaces_name_after_its_number_in_the_tooltip_too_and_an_unnamed_one_keeps_no_workspace_words() {
    let mut named = screen("Left", (0, 0, 1920, 1080), 1, true);
    named.ws_name = "Mail".into();
    let m = menu(vec![named, screen("Right", (1920, 0, 1920, 1080), 0, false)]);
    let s = Session { menu: m, lay: Lay::default(), scale: 1.0, theme: LIGHT, item_under_mouse: None, item_with_key_focus: None, screen_the_menu_is_on: None, map_screen_under_mouse: None, came_from: HWND::default() };
    assert_eq!((s.screen_words(0, true), s.screen_words(0, false)), ("Left, workspace 2, Mail, main display".into(), "Left, workspace 2, Mail, main display".into()));
    assert_eq!((s.screen_words(1, true), s.screen_words(1, false)), ("Right, workspace 1".into(), "Right".into()));
}

#[test]
fn the_items_say_what_they_do_now_so_a_greyed_one_cannot_run_and_a_newer_release_says_where_it_goes() {
    let mut m = menu(vec![]);
    m.log_file_exists = false;
    m.check = Check::Busy;
    m.hints_key = Some(Combo { mods: WIN | CTRL, vk: b'H' as u16 });
    let items = m.items();
    assert_eq!(items.iter().map(|i| i.id).collect::<Vec<_>>(), [Id::Hints, Id::Settings, Id::Log, Id::Update, Id::Pause, Id::Quit]);
    assert_eq!((items[2].works_now, items[3].works_now, items[3].label.as_str()), (false, false, "Checking for updates…"));
    assert_eq!(items[0].keys, ["Win", "Ctrl", "H"]);
    m.check = Check::Newer(Version(0, 4, 0));
    let up = &m.items()[3];
    assert_eq!((up.label.as_str(), up.line.as_str(), up.new_badge, up.works_now), ("Update to 0.4.0", "Opens its page on github.com", true, true));
    m.check = Check::Install(Version(0, 4, 2));
    let up = &m.items()[3];
    assert_eq!((up.label.as_str(), up.line.as_str(), up.new_badge, up.works_now), ("Install 0.4.2", "Downloads and installs it", true, true));
    m.check = Check::Downloading(Version(0, 4, 2));
    assert_eq!((m.items()[3].label.as_str(), m.items()[3].works_now), ("Downloading des-k 0.4.2…", false));
    m.check = Check::Installing(Version(0, 4, 2));
    assert_eq!((m.items()[3].label.as_str(), m.items()[3].works_now), ("Installing des-k 0.4.2…", false));
    for (f, line) in [
        (InstallFail::Unsigned, "Not signed by des-k's publisher"),
        (InstallFail::BadSignature, "Not signed by des-k's publisher"),
        (InstallFail::Mismatch, "Did not match its signed checksum"),
    ] {
        m.check = Check::Refused(Version(0, 9, 0), f);
        let up = &m.items()[3];
        assert_eq!((up.label.as_str(), up.line.as_str(), up.icon, up.new_badge, up.works_now), ("des-k 0.9.0 refused", line, "\u{E7BA}", false, true), "{f:?}");
    }
    m.check = Check::Failed(Fail::NoConnection);
    assert_eq!(m.items()[3].line, "Couldn't check: no connection to GitHub.");
    m.check = Check::Failed(Fail::Timeout);
    assert_eq!(m.items()[3].line, "Couldn't check: GitHub did not answer in time.");
    m.quit = Quit::NoGesturesUntilYouTurnThemOn;
    assert!(m.items()[5].line.contains("no gestures until you turn Windows' on"));
}

#[test]
fn the_pause_item_says_pause_or_resume_and_a_paused_des_k_with_windows_gestures_off_says_why_a_swipe_does_nothing() {
    let mut m = menu(vec![]);
    let it = &m.items()[4];
    assert_eq!((it.id, it.label.as_str(), it.line.as_str(), it.works_now), (Id::Pause, "Pause des-k", "", true));
    m.paused = true;
    assert_eq!((m.items()[4].label.as_str(), m.items()[4].line.as_str()), ("Resume des-k", ""));
    m.swipes_off = true;
    assert_eq!(m.items()[4].line, "Swipes do nothing until you resume");
    m.paused = false;
    assert_eq!(m.items()[4].line, "", "running, swipes work: no line");
}

fn twelve_mixed() -> Vec<TrayScreen> {
    let mut s = wall_on_a_grid_of_16_by_9_units(&[(9, 0, 16, 9, 1), (25, 0, 16, 9, 2), (41, 0, 16, 9, 3), (57, 0, 16, 9, 4), (9, 9, 16, 9, 5), (25, 9, 16, 9, 6), (41, 9, 16, 9, 7), (57, 9, 16, 9, 8), (0, 1, 9, 16, 9), (73, 1, 9, 16, 1), (26, 18, 14, 8, 2), (42, 18, 14, 8, 3)]);
    for (i, x) in s.iter_mut().enumerate() {
        x.main = i == 10;
    }
    s
}

#[test]
#[ignore]
fn render_every_menu_state_in_every_theme_to_compare_by_eye_with_the_design() {
    ui::canvas::gdiplus();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("tray");
    std::fs::create_dir_all(&dir).unwrap();
    let two = || vec![screen("DELL U2720Q", (0, 0, 3840, 2160), 1, true), screen("Built-in display", (3840, 600, 2560, 1600), 0, false)];
    let three = wall_on_a_grid_of_16_by_9_units(&[(0, 0, 16, 9, 2), (16, 0, 16, 9, 5), (32, 0, 16, 9, 1)]);
    let wall12 = wall_on_a_grid_of_16_by_9_units(&[(0, 0, 16, 9, 3), (16, 0, 16, 9, 1), (32, 0, 16, 9, 7), (48, 0, 16, 9, 2), (0, 9, 16, 9, 4), (16, 9, 16, 9, 2), (32, 9, 16, 9, 6), (48, 9, 16, 9, 1), (0, 18, 16, 9, 5), (16, 18, 16, 9, 9), (32, 18, 16, 9, 3), (48, 18, 16, 9, 8)]);
    type Setup = fn(&mut Session);
    let states: Vec<(&str, Vec<TrayScreen>, Option<usize>, Setup)> = vec![
        ("pointed", two(), Some(0), |s| s.item_under_mouse = Some(0)),
        ("hints-key", two(), Some(0), |s| {
            s.menu.hints_key = Some(Combo { mods: WIN | CTRL, vk: b'H' as u16 });
            s.item_under_mouse = Some(0);
        }),
        ("checking", two(), Some(0), |s| s.menu.check = Check::Busy),
        ("broken-newer", two(), Some(0), |s| {
            s.menu.broken = true;
            s.menu.check = Check::Newer(Version(0, 4, 0));
            s.menu.log_file_exists = false;
            s.item_under_mouse = Some(3);
        }),
        ("broken-newest", two(), Some(0), |s| {
            s.menu.broken = true;
            s.menu.check = Check::UpToDate(Version(0, 3, 0));
        }),
        ("refused", two(), Some(0), |s| {
            s.menu.check = Check::Refused(Version(0, 9, 0), InstallFail::Unsigned);
            s.item_under_mouse = Some(3);
        }),
        ("broken-failed", two(), Some(0), |s| {
            s.menu.broken = true;
            s.menu.check = Check::Failed(Fail::NoConnection);
        }),
        ("quit-saved", two(), Some(0), |s| {
            s.menu.quit = Quit::GesturesBackAtSignIn;
            s.item_under_mouse = Some(5);
        }),
        ("paused", two(), Some(0), |s| {
            s.menu.paused = true;
            s.menu.swipes_off = true;
            s.item_under_mouse = Some(4);
        }),
        ("quit-stops", two(), Some(0), |s| s.menu.quit = Quit::NoGesturesUntilYouTurnThemOn),
        ("keyboard", two(), Some(0), |s| s.item_with_key_focus = Some(0)),
        ("one", vec![screen("Built-in display", (0, 0, 2560, 1600), 0, true)], Some(0), |_| {}),
        ("three", three, Some(0), |s| s.item_under_mouse = Some(1)),
        ("twelve-wall", wall12, Some(8), |s| s.item_under_mouse = Some(1)),
        ("twelve-mixed", twelve_mixed(), Some(10), |_| {}),
        ("names-one", vec![named(screen("Built-in display", (0, 0, 2560, 1600), 0, true), "Mail")], Some(0), |_| {}),
        ("names-two", vec![named(two()[0].clone(), "Code"), named(two()[1].clone(), "Mail")], Some(0), |_| {}),
        (
            "names-long",
            vec![
                named(screen("DELL U2720Q #1", (0, 0, 3840, 2160), 1, true), "Quarterly planning and budget 26"),
                named(screen("DELL U2720Q #2", (3840, 0, 3840, 2160), 0, false), "Reading list and papers to file"),
            ],
            Some(0),
            |_| {},
        ),
        ("names-long-rename", vec![named(screen("Studio monitor above the desk 32", (0, 0, 3840, 2160), 1, true), "Quarterly planning and budget 26")], Some(0), |_| {}),
        ("names-three", wall_on_a_grid_of_16_by_9_units(&[(0, 0, 16, 9, 2), (16, 0, 16, 9, 5), (32, 0, 16, 9, 1)]).into_iter().enumerate().map(|(i, s)| named(s, ["Code", "", "Mail"][i])).collect(), Some(0), |s| s.item_under_mouse = Some(0)),
    ];
    let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
    let (rose, rose_dark) = (ui::tests::rose(true), ui::tests::rose(false));
    let themes: [(&str, Theme, f32); 7] = [("light", LIGHT, 1.0), ("dark", DARK, 1.0), ("hc", aquatic, 1.0), ("desert", desert, 1.0), ("light-150", LIGHT, 1.5), ("rose", rose, 1.0), ("rose-dark", rose_dark, 1.0)];
    for (tname, t, scale) in themes {
        let fonts = Fonts::new(scale);
        for (name, screens, landed, setup) in &states {
            let m = menu(screens.clone());
            let lay = measure(|dc| layout(&Canvas::new(dc, false, scale, t, &fonts), &m));
            let mut s = Session { menu: m, lay, scale, theme: t, item_under_mouse: None, item_with_key_focus: None, screen_the_menu_is_on: *landed, map_screen_under_mouse: None, came_from: HWND::default() };
            setup(&mut s);
            s.lay = measure(|dc| layout(&Canvas::new(dc, false, scale, t, &fonts), &s.menu));
            let (w, h) = (s.px(MENU_WIDTH), s.px(s.lay.height));
            ui::tests::save_png(w, h, &dir.join(format!("{name}-{tname}.png")), |dc| {
                let c = Canvas::new(dc, true, scale, t, &fonts);
                draw(&c, &s);
                let windows_1_px_edge_as_ui_border_asks_for_it = (0.5 / scale, 0.5 / scale, MENU_WIDTH - 1.0 / scale, s.lay.height - 1.0 / scale);
                c.stroke_rr(windows_1_px_edge_as_ui_border_asks_for_it, 8.0, 1.0 / scale, op(t.b.popup_edge));
            });
        }
    }
}
