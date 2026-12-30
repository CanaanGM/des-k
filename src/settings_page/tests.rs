use super::*;
use crate::settings_page::cards::colors::{ACCENT, Hex, ws_index};
use crate::settings_page::cards::names::NameRow;
use crate::settings_page::cards::wallpaper::previews_wanted;
use crate::settings_page::picker::draw::{keep_sets_widest_first, place, room_of};
use super::menu::Menu;
use super::picker::{Anchor, ColorPick, PICK_H, PICK_W, Stop, file_color};
use super::recording::Prompt;
use super::rows::Section;

pub(super) fn loaded(text: &str) -> &'static Settings {
    Box::leak(Box::new(settings::parse::parse_for_test(text).0))
}

pub(super) fn edit_in_words(e: Option<Edit>) -> String {
    match e {
        Some(Edit::At(p, v)) => format!("at {} = {}", p.join("."), v.to_string().trim()),
        Some(Edit::Remove(p)) => format!("remove {}", p.join(".")),
        Some(_) => "other".into(),
        None => "none".into(),
    }
}

pub(crate) static ONE_SETTINGS_TEST_AT_A_TIME: Mutex<()> = Mutex::new(());

fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
    RECT { left: l, top: t, right: r, bottom: b }
}

fn laptop_on_1_and_dell_on_2() -> Pics {
    let r = rect;
    Pics {
        screens: vec![
            crate::ws::views::ScreenInfo { device: "DISPLAY1".into(), number: 1, name: "Built-in display".into(), rect: r(0, 600, 1440, 1500), scale: 200 },
            crate::ws::views::ScreenInfo { device: "DISPLAY2".into(), number: 2, name: "DELL U2720Q".into(), rect: r(1440, 0, 4000, 1440), scale: 150 },
        ],
        view: crate::ws::views::View {
            active: vec![("DISPLAY1".into(), 0), ("DISPLAY2".into(), 1)],
            windows: [("DISPLAY1", 0), ("DISPLAY1", 0), ("DISPLAY1", 0), ("DISPLAY2", 0), ("DISPLAY2", 1), ("DISPLAY2", 1), ("DISPLAY2", 3)].iter().map(|(d, w)| (d.to_string(), *w, r(0, 0, 10, 10))).collect(),
            names: vec![("DISPLAY1".into(), "Built-in display".into()), ("DISPLAY2".into(), "DELL U2720Q".into())],
            present: vec![
                crate::ws::views::Present { id: "internal".into(), device: "DISPLAY1".into(), name: "Built-in display".into(), windows_name: "Built-in display".into(), full: r(0, 600, 1440, 1500), work: r(0, 600, 1440, 1452) },
                crate::ws::views::Present { id: "DEL-A0F5-1234".into(), device: "DISPLAY2".into(), name: "DELL U2720Q".into(), windows_name: "DELL U2720Q".into(), full: r(1440, 0, 4000, 1440), work: r(1440, 0, 4000, 1392) },
            ],
            removals: vec![
                vec![
                    crate::ws::screens::Moved { id: "internal".into(), name: "Built-in display".into(), device: Some("DISPLAY1".into()), unplugged: false, windows: 0, from: vec![], count: 3 },
                    crate::ws::screens::Moved { id: "DEL-A0F5-1234".into(), name: "DELL U2720Q".into(), device: Some("DISPLAY2".into()), unplugged: false, windows: 1, from: vec![3], count: 3 },
                ],
                vec![],
            ],
            waiting: vec![],
            open: vec![],
        },
        pad: Some(PadState { touchpad_present: true, reading_enabled: true, rows: [PadRow::Nothing; 4], windows_gestures_off: true, values_saved: true }),
        back: None,
        page_device: Some("DISPLAY2".into()),
        open_apps: vec![],
        wall_cant_draw: false,
        wall_problems: vec![],
        wall_now: BTreeMap::new(),
        wall_folder_counts: vec![],
    }
}

pub(super) fn fake_apps(w: &mut Win, ruled_only: bool) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
    let seen = |key: &str, name: &str, device: &str, ws: usize| crate::apps::Seen { key: key.into(), name: name.into(), icon, device: device.into(), ws };
    w.pics.open_apps = vec![
        seen("slack.exe", "Slack", "DISPLAY2", 1),
        seen("olk.exe", "Outlook", "DISPLAY1", 0),
        seen("microsoft.windowscalculator_8wekyb3d8bbwe!app", "Calculator", "DISPLAY1", 0),
    ];
    if !ruled_only {
        w.pics.open_apps.insert(1, seen("msedge.exe", "Microsoft Edge", "DISPLAY1", 0));
        w.pics.open_apps.push(seen("windowsterminal.exe", "Terminal", "DISPLAY2", 1));
        w.pics.open_apps.push(seen("code.exe", "Visual Studio Code", "DISPLAY2", 1));
    }
}

pub(super) fn picture_or_none(name: &str) -> Pick {
    if name.is_empty() { Pick::None } else { Pick::Picture(name.into()) }
}

pub(super) fn fake_win(theme: Theme, scale: f32) -> Win {
    Win { last_input_was_a_key: true, pics: laptop_on_1_and_dell_on_2(), ..fresh_win(HWND::default(), scale, theme) }
}

fn fake_wall_previews(w: &Win) {
    let Some((rect, size, files)) = previews_wanted(w, &settings::get()) else { return };
    let pic = |top: u32, bottom: u32| {
        let (pw, ph) = size;
        let px = (0..ph).flat_map(|y| std::iter::repeat_n(0xFF00_0000 | mix(top, bottom, y as f32 / (ph - 1).max(1) as f32), pw as usize)).collect();
        ui::canvas::Picture { w: pw, h: ph, px }
    };
    crate::wallpaper::put_for_test(rect, None, size, pic(0x9CD0FF, 0x0B2C6B));
    for f in files {
        let (a, b) = match f.rsplit('\\').next().unwrap_or_default() {
            "beach.jpg" => (0x7FD3F2, 0xF2DDA9),
            "forest.jpg" => (0x8FCBE6, 0x2F6B45),
            "desk.png" => (0xEAD9C3, 0x9A6644),
            "city.jpg" => (0x0E1A3F, 0x47306F),
            "dunes.jpg" => (0xF9D58C, 0xB65A2A),
            _ => (0xF4C7C3, 0x9CB6D6),
        };
        crate::wallpaper::put_for_test(rect, Some(&f), size, pic(a, b));
    }
}

pub(super) fn measure(win: &Win) -> Out {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { GetDC(None) };
    let out = compose(&mut Canvas::new(dc, false, win.scale, painted_theme(win), &win.fonts), win);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(None, dc) };
    out
}

pub(super) fn take(win: &mut Win, out: Out) {
    (win.hits, win.column_h, win.banners_h, win.section_tops, win.picker_anchors) = (out.hits, out.column_h, out.banners_h, out.section_tops, out.picker_anchors);
}

fn open_picker_holding(key: &'static str, anchor: Anchor, color: u32) -> ColorPick {
    let start = file_color(&settings::get(), key).unwrap_or(color);
    ColorPick {
        key, swatch_to_refocus: None, anchor, file_raw_at_open: None, color_at_open: start, file_holds: color, color, hsv: ui::color::hsv_of(color, (0.0, 0.0, 0.0)), preview: None, write_in_flight: None, not_saved_because: None,
        a_write_worked: false, held_edit: None, placed: None, scroll_at_open: 0.0, opening_click: None, focus: Stop::Ring, last_swatch: 0, dragging: None, held_arrow: None,
    }
}

pub(super) fn each_state(skip_picks: bool, theme: Theme, scale: f32, f: &mut dyn FnMut(&str, &Win)) {
    type Setup = fn(&mut Win);
    const NAMES: &str = "[names]
ws1 = \"Mail\"
ws2 = \"Code\"
ws4 = \"Research and reading\"
[names.screens.internal]
screen = \"Left\"
ws2 = \"Notes\"
ws3 = \"\"
";
    const DOWN_TO_NAMES: f32 = 380.0;
    const WALL: &str = "[wallpaper]
dim = 30
ws1 = \"forest.jpg\"
ws2 = \"desk.png\"
ws4 = \"dunes.jpg\"
[wallpaper.screens.\"DEL-A0F5-1234\"]
ws2 = \"city.jpg\"
ws4 = \"\"
";
    const DOWN_TO_WALL: f32 = 720.0;
    const SLIDES: &str = "[wallpaper]
dim = 30
ws1 = \"forest.jpg\"
ws2 = \"beach\"
ws3 = [\"desk.png\", \"dunes.jpg\", \"forest.jpg\"]
ws4 = \"city nights\"
[wallpaper.intervals]
ws4 = 5
[wallpaper.screens.\"DEL-A0F5-1234\"]
ws4 = \"trips\"
";
    fn slideshows_now_each_screen_on_its_own(w: &mut Win) {
        for (id, beach) in [("internal", "beach\\beach.jpg"), ("DEL-A0F5-1234", "beach\\lake at dawn.PNG")] {
            w.pics.wall_now.insert((id.into(), 1), beach.into());
            w.pics.wall_now.insert((id.into(), 2), "dunes.jpg".into());
            w.pics.wall_now.insert((id.into(), 3), "city nights\\city.jpg".into());
        }
        w.pics.wall_folder_counts = vec![("beach".into(), 12), ("city nights".into(), 8), ("trips".into(), 0)];
    }
    const DIRS: [(&str, usize); 3] = [("beach", 12), ("city nights", 8), ("trips", 0)];
    const FILES: [&str; 5] = ["city.jpg", "desk.png", "dunes.jpg", "forest.jpg", "lake at dawn.PNG"];
    fn dell_turned_on_its_side(w: &mut Win) {
        w.pics.view.present[1].full = RECT { left: 1440, top: 0, right: 2880, bottom: 2560 };
        w.wall_screen = Some("DEL-A0F5-1234".into());
    }
    const APPS: &str = "[names]
ws1 = \"Mail\"
ws2 = \"Code\"
ws3 = \"Research\"
[apps]
\"slack.exe\" = { workspace = 3, screen = \"DEL-A0F5-1234\" }
\"olk.exe\" = { workspace = 1, screen = \"internal\" }
\"microsoft.windowscalculator_8wekyb3d8bbwe!app\" = { workspace = 4 }
\"spotify.exe\" = { workspace = 2 }
";
    const APPS_ALONE: &str = "[apps]
\"slack.exe\" = { workspace = 3 }
\"code.exe\" = \"alone\"
\"ms-teams.exe\" = \"alone\"
";
    let states: [(&str, Option<Section>, Setup); 74] = [
        ("wallpaper-alone-own", Some(Section::Workspaces), |w| {
            settings::store::use_for_test("[wallpaper]\nws1 = \"forest.jpg\"\nws2 = [\"desk.png\", \"dunes.jpg\"]\n[wallpaper.screens.internal]\nws2 = \"forest.jpg\"\n");
            w.pics.view.present.truncate(1);
            w.pics.view.waiting.clear();
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-unused", Some(Section::Workspaces), |w| {
            settings::store::use_for_test("[wallpaper]\nws1 = \"forest.jpg\"\nws2 = [\"desk.png\", \"dunes.jpg\"]\n[wallpaper.screens.internal]\nws2 = \"forest.jpg\"\n[wallpaper.screens.\"DEL-A0F5-1234\"]\nws1 = \"city.jpg\"\nws2 = \"city.jpg\"\n");
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides-end", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            w.focus = Some(Ctl::Stepper("wallpaper.interval"));
            w.scroll = DOWN_TO_WALL + 330.0;
        }),
        ("wallpaper-slides-folders", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            w.wall_files = FILES.map(String::from).to_vec();
            w.wall_dirs = DIRS.map(|(f, n)| (f.to_string(), n)).to_vec();
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides-tick", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            w.wall_files = FILES.map(String::from).to_vec();
            w.wall_dirs = DIRS.map(|(f, n)| (f.to_string(), n)).to_vec();
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides-screen", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            dell_turned_on_its_side(w);
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides-gone", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(SLIDES);
            slideshows_now_each_screen_on_its_own(w);
            w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
            w.wall_screen = Some("LG-2".into());
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-slides-cant", Some(Section::Workspaces), |w| {
            settings::store::use_for_test("workspaces = 5
[wallpaper]
dim = 30
ws1 = \"beach\"
ws2 = \"trips\"
ws3 = \"scans\"
ws4 = [\"a.jpg\", \"b.jpg\", \"c.jpg\"]
ws5 = [\"old 1.png\", \"old 2.png\"]
[wallpaper.intervals]
ws3 = 10
");
            use crate::wallpaper::Problem;
            w.pics.wall_problems = vec![("beach".into(), Problem::Missing), ("trips".into(), Problem::Empty), ("scans".into(), Problem::Unreadable), ("a.jpg/b.jpg/c.jpg".into(), Problem::Missing), ("old 1.png/old 2.png".into(), Problem::Unreadable)];
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-screen", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            dell_turned_on_its_side(w);
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-menu", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.wall_files = FILES.map(String::from).to_vec();
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-menu-screen", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            dell_turned_on_its_side(w);
            w.wall_files = FILES.map(String::from).to_vec();
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-empty", Some(Section::Workspaces), |w| w.scroll = DOWN_TO_WALL),
        ("wallpaper-many", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            let many = ["alps.jpg", "aurora.png", "beach 2.jpg", "canyon.jpg", "city.jpg", "desk.png", "dunes.jpg", "fjord.jpg", "forest.jpg", "glacier.png", "harbor.jpg", "lake at dawn.PNG", "meadow.jpg", "moon.png"];
            w.wall_files = many.map(String::from).to_vec();
            w.wall_menu_top = 3;
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-cant-show", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.pics.wall_problems = vec![("forest.jpg".into(), crate::wallpaper::Problem::Missing), ("desk.png".into(), crate::wallpaper::Problem::Undecodable)];
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-cant-draw", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.pics.wall_cant_draw = true;
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-fit", Some(Section::Workspaces), |w| {
            settings::store::use_for_test("fastest = true
[wallpaper]
fit = \"center\"
transition = \"fade\"
ws1 = \"forest.jpg\"
ws2 = \"desk.png\"
");
            w.focus = Some(Ctl::Stepper("wallpaper.dim"));
            w.scroll = DOWN_TO_WALL + 120.0;
        }),
        ("wallpaper-chooser", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
            w.scroll = DOWN_TO_WALL;
        }),
        ("wallpaper-one", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(WALL);
            w.pics.screens.truncate(1);
            w.pics.view.present.truncate(1);
            w.pics.view.names.truncate(1);
            w.scroll = DOWN_TO_WALL - 200.0;
        }),
        ("apps-add-many", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, false);
            let more: Vec<crate::apps::Seen> = (1..=27).map(|i| crate::apps::Seen { key: format!("app{i}.exe"), name: format!("App number {i}"), ..w.pics.open_apps[1].clone() }).collect();
            w.pics.open_apps.extend(more);
        }),
        ("apps", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, false);
        }),
        ("apps-notes", Some(Section::Apps), |w| {
            settings::store::use_for_test("[apps]
\"spotify.exe\" = { workspace = 6 }
\"ms-teams.exe\" = { workspace = 2, screen = \"LG-2\" }
\"notepad.exe\" = { workspace = 1, screen = \"GSM-5B7F-12345\" }
\"olk.exe\" = { workspace = 1, screen = \"internal\" }
");
            fake_apps(w, false);
            w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
            w.hover = Some(Ctl::AppX(3));
        }),
        ("apps-add", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, false);
        }),
        ("apps-add-none", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, true);
        }),
        ("apps-ws", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, false);
        }),
        ("apps-screen", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS);
            fake_apps(w, false);
            w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
        }),
        ("apps-empty", Some(Section::Apps), |w| fake_apps(w, false)),
        ("apps-alone", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS_ALONE);
            fake_apps(w, false);
        }),
        ("apps-alone-ws", Some(Section::Apps), |w| {
            settings::store::use_for_test(APPS_ALONE);
            fake_apps(w, false);
        }),
        ("colors", Some(Section::Colors), |_| {}),
        ("colors-own", Some(Section::Colors), |w| {
            settings::store::use_for_test("[colors]\naccent = \"#E0457B\"\nws2 = \"#FFF4B0\"\nws3 = \"blue\"\n");
            w.focus = Some(Ctl::Hex(ACCENT));
            w.unsaved_hexes = vec![Hex { key: ACCENT, digits: "2E8B5".into(), caret: 5, anchor: 5, warning: None }];
            w.own_accent = Some(0x2E8B57);
        }),
        ("place", Some(Section::Indicator), |w| {
            settings::store::use_for_test("[indicator]\nspot = \"top-right\"\n");
            w.scroll = 470.0;
            w.focus = Some(Ctl::Picture);
        }),
        ("place-screen", Some(Section::Indicator), |w| {
            settings::store::use_for_test("[indicator]\nspot = \"top-right\"\n[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"custom\"\nx = 70\ny = 120\n");
            w.place_screen = Some("DEL-A0F5-1234".into());
            w.scroll = 470.0;
        }),
        ("place-size", Some(Section::Indicator), |w| {
            settings::store::use_for_test("[indicator]\nsize = 80\n[indicator.screens.\"DEL-A0F5-1234\"]\nspot = \"bottom-right\"\nsize = 220\n");
            w.place_screen = Some("DEL-A0F5-1234".into());
            w.hover = Some(Ctl::Corner);
            w.scroll = 470.0;
        }),
        ("top", None, |_| {}),
        ("removing", None, |w| {
            w.hover = Some(Ctl::TileRemove(0));
            w.scroll = 140.0;
        }),
        ("clash", Some(Section::Shortcuts), |w| {
            let held = vec!["Win".to_string(), "Tab".to_string()];
            let sub = "“Open overview” uses it. Move it here and “Open overview” loses this key. Cancel changes nothing.".into();
            w.prompt = Some(Prompt { under_row: "shortcuts.finder", clashing_caps: held, title: "Win Tab is already in use".into(), sub, edit: Edit::Gestures(vec![]) });
            w.focus = Some(Ctl::Cancel("shortcuts.finder"));
            w.scroll = 300.0;
        }),
        ("menu", Some(Section::Touchpad), |_| {}),
        ("keys", Some(Section::Shortcuts), |_| {}),
        ("indicator", Some(Section::Indicator), |_| {}),
        ("attention", Some(Section::Attention), |_| {}),
        ("attention-own", Some(Section::Attention), |w| {
            settings::store::use_for_test("[attention]\ntext = \"{{AppName}} has something for you\"\n[indicator]\nstyle = \"dots\"\n");
            w.focus = Some(Ctl::Words);
        }),
        ("attention-off", Some(Section::Attention), |_| settings::store::use_for_test("[attention]\nenabled = false\n")),
        ("overview", Some(Section::Overview), |w| w.focus = Some(Ctl::Stepper("overview.fade_ms"))),
        ("motion", Some(Section::Motion), |w| w.focus = Some(Ctl::Toggle("fastest"))),
        ("touchpad", Some(Section::Touchpad), |_| {}),
        ("tile-hover", None, |w| {
            w.hover = Some(Ctl::WsTile(1, 2));
            w.last_input_was_a_key = false;
        }),
        ("overview-slots", Some(Section::Overview), |w| {
            settings::store::use_for_test("workspaces = 3\n");
            w.hover = Some(Ctl::ShowTile(0, 1));
            w.last_input_was_a_key = false;
        }),
        ("pick-tile", None, |w| {
            w.pick = Some(open_picker_holding("colors.ws2", Anchor::Tile("DISPLAY2".into(), 1), 0xDDB43C));
            w.last_input_was_a_key = false;
        }),
        ("pick-swatch", Some(Section::Colors), |w| {
            let mut p = open_picker_holding("colors.ws3", Anchor::Swatch("colors.ws3"), 0x79A4F3);
            (p.focus, p.swatch_to_refocus) = (Stop::Swatches(0), Some(Ctl::Swatch("colors.ws3")));
            w.pick = Some(p);
            w.focus = Some(Ctl::Swatch("colors.ws3"));
        }),
        ("pick-close", Some(Section::Colors), |w| {
            let mut p = open_picker_holding("colors.ws3", Anchor::Swatch("colors.ws3"), 0x7AA5F2);
            p.focus = Stop::Square;
            w.pick = Some(p);
        }),
        ("pick-accent", Some(Section::Colors), |w| {
            settings::store::use_for_test("[colors]\naccent = \"#E0457B\"\n");
            let mut p = open_picker_holding(ACCENT, Anchor::Swatch(ACCENT), 0x2E8B57);
            p.focus = Stop::Done;
            w.pick = Some(p);
        }),
        ("pick-failed", Some(Section::Colors), |w| {
            let mut p = open_picker_holding("colors.ws2", Anchor::Swatch("colors.ws2"), 0xDDB43C);
            (p.not_saved_because, p.focus) = (Some("os error 32".into()), Stop::Cancel);
            w.pick = Some(p);
        }),
        ("pick-notes", None, |w| {
            w.client_h = CLIENT_MIN_H;
            w.failed_save = Some(("Workspace 4 color".into(), "os error 32".into()));
            w.hand_edit_banner = Some(("14:02".into(), vec!["Indicator stays: 550 → 800 ms".into()]));
            w.pick = Some(open_picker_holding("colors.ws1", Anchor::Tile("DISPLAY1".into(), 0), 0x79A4F3));
            w.last_input_was_a_key = false;
        }),
        ("pick-ring", None, |w| {
            let mut p = open_picker_holding("colors.ws4", Anchor::Tile("DISPLAY2".into(), 3), 0x2E8B57);
            p.focus = Stop::Ring;
            w.pick = Some(p);
        }),
        ("pick-preset", None, |w| {
            let mut p = open_picker_holding("colors.ws2", Anchor::Tile("DISPLAY2".into(), 1), 0x92BF4F);
            (p.focus, p.last_swatch) = (Stop::Swatches(10), 10);
            w.pick = Some(p);
            w.hover = Some(Ctl::Preset(4));
        }),
        ("pick-overview", Some(Section::Overview), |w| {
            w.pick = Some(open_picker_holding("colors.ws2", Anchor::Show("DISPLAY1".into(), 1), 0xDDB43C));
            w.last_input_was_a_key = false;
        }),
        ("names", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-empty", Some(Section::Workspaces), |w| w.scroll = DOWN_TO_NAMES),
        ("names-screen", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.pics.view.present[0].name = "Left".into();
            w.names_screen = Some("internal".into());
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-follow", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.pics.view.present[0].name = "Left".into();
            (w.names_screen, w.focus) = (Some("internal".into()), Some(Ctl::Name(NameRow::Ws(0))));
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-own-emptied", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.pics.view.present[0].name = "Left".into();
            (w.names_screen, w.focus, w.typed_name) = (Some("internal".into()), Some(Ctl::Name(NameRow::Ws(1))), Some(String::new()));
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-all-emptied", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            (w.focus, w.typed_name) = (Some(Ctl::Name(NameRow::Ws(0))), Some(String::new()));
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-typing", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            (w.focus, w.typed_name) = (Some(Ctl::Name(NameRow::Ws(2))), Some("Ideas 💡".into()));
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-failed", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.unsaved_names = vec![(None, NameRow::Ws(1), "Codex".into())];
            w.failed_save = Some(("Workspace 2 name".into(), "os error 32".into()));
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-one", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            w.pics.screens.truncate(1);
            w.pics.view.present.truncate(1);
            w.pics.view.names.truncate(1);
            w.scroll = DOWN_TO_NAMES - 120.0;
        }),
        ("names-menu", Some(Section::Workspaces), |w| {
            settings::store::use_for_test("[names.screens.internal]
screen = \"Desk\"
[names.screens.\"DEL-A0F5-1234\"]
screen = \"Desk\"
");
            for p in w.pics.view.present.iter_mut() {
                p.name = "Desk".into();
            }
            w.pics.view.waiting = vec![crate::ws::views::Waiting { id: "LG-2".into(), name: "LG 27UL850".into(), windows_name: "LG 27UL850".into(), windows: vec![] }];
            w.scroll = DOWN_TO_NAMES;
        }),
        ("names-readonly", Some(Section::Workspaces), |w| {
            settings::store::use_for_test(NAMES);
            settings::store::broken_for_test("expected `=`, found newline at line 3 column 9");
            w.names_screen = Some("internal".into());
            w.scroll = DOWN_TO_NAMES;
        }),
        ("indicator-names", Some(Section::Indicator), |_| settings::store::use_for_test(NAMES)),
        ("indicator-no-screen", Some(Section::Indicator), |w| {
            settings::store::use_for_test(&format!("{NAMES}[indicator]
screen_name = false
"));
            w.scroll = 200.0;
        }),
        ("indicator-dots", Some(Section::Indicator), |w| {
            settings::store::use_for_test("[indicator]
style = \"dots\"
");
            w.scroll = 200.0;
        }),
        ("indicator-off", Some(Section::Indicator), |w| {
            settings::store::use_for_test("[indicator]
enabled = false
");
            w.scroll = 200.0;
        }),
        ("attention-names", Some(Section::Attention), |_| settings::store::use_for_test(NAMES)),
    ];
    for (sname, sec, setup) in &states {
        if sname.starts_with("pick") && skip_picks {
            continue;
        }
        let mut win = fake_win(theme, scale);
        settings::store::use_for_test("");
        setup(&mut win);
        fake_wall_previews(&win);
        let out = measure(&win);
        if let Some(top) = out.section_tops.iter().find(|(s, _)| *s == *sec).map(|(_, t)| *t) {
            win.scroll = (top - 8.0 + win.scroll).clamp(0.0, (out.column_h - (win.client_h - out.banners_h)).max(0.0));
        }
        let out = measure(&win);
        take(&mut win, out);
        if *sname == "menu"
            && let Some(at) = win.hits.iter().find(|h| h.ctl == Ctl::Picker(2)).map(|h| h.at)
        {
            win.menu = Some(Menu { row: 2, times: 1, digit_family: None, picker_at: at, focus: 0 });
        }
        if *sname == "names-menu"
            && let Some(at) = win.hits.iter().find(|h| h.ctl == Ctl::NameScreens).map(|h| h.at)
        {
            win.chooser = Some((Ctl::NameScreens, at, 2));
        }
        let apps_menu = match *sname {
            "apps-add" | "apps-add-none" | "apps-add-many" => Some((Ctl::AppAdd, 0)),
            "apps-ws" => Some((Ctl::AppWs(0), 1)),
            "apps-screen" => Some((Ctl::AppScreen(0), 3)),
            "apps-alone-ws" => Some((Ctl::AppWs(1), 4)),
            "wallpaper-menu" | "wallpaper-many" => Some((Ctl::WallPick(0), 5)),
            "wallpaper-menu-screen" => Some((Ctl::WallPick(1), 1)),
            "wallpaper-empty" => Some((Ctl::WallPick(0), 1)),
            "wallpaper-chooser" => Some((Ctl::WallScreens, 2)),
            "wallpaper-slides-folders" => Some((Ctl::WallPick(1), 7)),
            "wallpaper-slides-tick" => Some((Ctl::WallPick(2), 5)),
            _ => None,
        };
        if let Some((from, focus)) = apps_menu
            && let Some(at) = win.hits.iter().find(|h| h.ctl == from).map(|h| h.at)
        {
            win.chooser = Some((from, at, focus));
        }
        if let Some((anchor, keep_sets, beside)) = win.pick.as_ref().and_then(|p| keep_sets_widest_first(&p.anchor, &win.picker_anchors).map(|(a, l)| (a, l, !matches!(p.anchor, Anchor::Swatch(_))))) {
            let (at, d) = place(&room_of(&win), &keep_sets, anchor, beside, (PICK_W, PICK_H), true);
            win.scroll += d;
            let p = win.pick.as_mut().unwrap();
            p.placed = Some(at);
            let shown = ws_index(p.key).map_or(theme.b.acc, |i| theme.b.ws[i]);
            p.preview = (shown != p.color).then(|| ui::theme_preview(!theme.dark, ui::tests::plain(), ws_index(p.key), p.color));
            let out = measure(&win);
            take(&mut win, out);
        }
        f(sname, &win);
    }
}

#[test]
#[ignore]
fn render_settings() {
    assert!(ui::canvas::gdiplus());
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("settings");
    std::fs::create_dir_all(&dir).unwrap();
    let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let runs: Vec<(&str, Theme, f32)> = vec![("light", ui::LIGHT, 1.0), ("dark", ui::DARK, 1.0), ("hc", night_sky, 1.0), ("light-150", ui::LIGHT, 1.5), ("rose", ui::tests::rose(true), 1.0), ("rose-dark", ui::tests::rose(false), 1.0)];
    for (tname, theme, scale) in &runs {
        let picker_states_left_out = theme.hc || tname.starts_with("rose");
        each_state(picker_states_left_out, *theme, *scale, &mut |sname, win| {
            let (pw, ph) = ((CLIENT_W * scale).round() as i32, (win.client_h * scale).round() as i32);
            let t = painted_theme(win);
            ui::tests::save_png(pw, ph, &dir.join(format!("{sname}-{tname}.png")), |dc| {
                let mut c = Canvas::new(dc, true, *scale, t, &win.fonts);
                c.boxed((0.0, 0.0, CLIENT_W + 1.0, win.client_h + 1.0), 0.0, t.b.bg, None);
                compose(&mut c, win);
            });
        });
    }
}

#[test]
#[ignore]
fn snapshot_settings() {
    use std::fmt::Write;
    assert!(ui::canvas::gdiplus());
    let _one = ONE_SETTINGS_TEST_AT_A_TIME.lock();
    let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let mut got = String::new();
    for (tname, theme) in [("light", ui::LIGHT), ("hc", night_sky)] {
        each_state(theme.hc, theme, 1.0, &mut |sname, win| {
            let out = measure(win);
            let _ = writeln!(got, "== {sname} {tname}");
            for h in &out.hits {
                let _ = writeln!(got, "hit {:?} {} {}", h.ctl, h.group, crate::snapshot::dip_box_to_a_tenth(h.at));
            }
            for (ctl, n) in &out.narrator_reads {
                let _ = writeln!(got, "say {ctl:?} {}", crate::snapshot::what_narrator_hears(n));
            }
        });
    }
    crate::snapshot::check("settings_page", &got);
}
