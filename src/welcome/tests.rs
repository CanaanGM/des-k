use super::*;

pub(super) fn each_state(theme: Theme, scale: f32, f: &mut dyn FnMut(&str, &Win)) {
    let rect = |left, top, right, bottom| RECT { left, top, right, bottom };
    let screens = vec![
        crate::ws::views::ScreenInfo { device: "DISPLAY1".into(), number: 1, name: "Built-in display".into(), rect: rect(0, 540, 1440, 1440), scale: 150 },
        crate::ws::views::ScreenInfo { device: "DISPLAY2".into(), number: 2, name: "DELL U2720Q".into(), rect: rect(1440, 0, 4000, 1440), scale: 150 },
    ];
    let view = crate::ws::views::View {
        active: vec![("DISPLAY1".into(), 0), ("DISPLAY2".into(), 0)],
        windows: vec![("DISPLAY1".into(), 0, rect(0, 0, 9, 9)), ("DISPLAY2".into(), 0, rect(0, 0, 9, 9)), ("DISPLAY2".into(), 3, rect(0, 0, 9, 9))],
        names: vec![("DISPLAY1".into(), "Built-in display".into()), ("DISPLAY2".into(), "DELL U2720Q".into())],
        removals: vec![vec![
            crate::ws::screens::Moved { id: "DEL-A0F5-1234".into(), name: "DELL U2720Q".into(), device: Some("DISPLAY2".into()), unplugged: false, windows: 1, from: vec![3], count: 3 },
            crate::ws::screens::Moved { id: "internal".into(), name: "Built-in display".into(), device: Some("DISPLAY1".into()), unplugged: false, windows: 0, from: vec![], count: 3 },
        ]],
        waiting: vec![],
        present: vec![],
        open: vec![],
    };
    let nothing = PadRow::Nothing;
    let pad = |rows: [PadRow; 4], saved| Some(PadState { touchpad_present: true, reading_enabled: true, rows, windows_gestures_off: rows == [nothing; 4], values_saved: saved });
    type Setup = fn(&mut Win);
    let states: Vec<(&str, Setup)> = vec![
        ("f0-try", |_| {}),
        ("f1-switched", |win| {
            win.tried = [true, false, false];
            win.switched = Some(Switched { screen_name: "DELL U2720Q".into(), to: 1, only_screen: false });
            win.pics.view.active[1].1 = 1;
        }),
        ("f2-keys", |win| {
            win.step = Step::Keys;
            win.focus = Some(Ctl::Side(2));
        }),
        ("f3-behavior", |win| win.step = Step::Behavior),
        ("f4-pad-first", |win| {
            win.step = Step::Pad;
            win.pics.pad = Some(PadState { touchpad_present: true, reading_enabled: true, rows: [PadRow::StillOn; 4], windows_gestures_off: false, values_saved: false });
        }),
        ("f5-pad-saved", |win| {
            win.step = Step::Pad;
            win.pics.pad = Some(PadState { touchpad_present: true, reading_enabled: true, rows: [PadRow::StillOn, PadRow::Nothing, PadRow::StillOn, PadRow::Nothing], windows_gestures_off: false, values_saved: true });
        }),
        ("f6-pad-all", |win| win.step = Step::Pad),
        ("f7-done", |win| {
            win.step = Step::Done;
            win.pics.pad = Some(PadState { touchpad_present: true, reading_enabled: true, rows: [PadRow::StillOn, PadRow::Nothing, PadRow::StillOn, PadRow::Nothing], windows_gestures_off: false, values_saved: true });
        }),
        ("f8-keys-more", |win| {
            win.step = Step::Keys;
            win.more_open[1] = true;
            win.scroll_to_end_next = true;
        }),
        ("f10-keys-rec", |win| {
            win.step = Step::Keys;
            win.rec = Some(Rec::Digits("shortcuts.jump"));
            win.focus = Some(Ctl::Cancel);
        }),
        ("f12-keys-clash", |win| {
            win.step = Step::Keys;
            let held = vec!["Win".to_string(), "Ctrl".to_string(), "1–9".to_string()];
            let sub = "“Send window to 1–9 and stay” uses it. Move it here and that action has no key. Cancel changes nothing.".into();
            win.prompt = Some(Prompt { under_row: "shortcuts.jump", clashing_caps: held, title: "Win Ctrl 1–9 is already in use".into(), sub, edit: Edit::Gestures(vec![]) });
            win.focus = Some(Ctl::Cancel);
        }),
        ("f14-behavior-more", |win| {
            win.step = Step::Behavior;
            win.more_open[2] = true;
            win.focus = Some(Ctl::Minus("workspaces"));
        }),
        ("r15-f0-behavior-more-end", |win| {
            win.step = Step::Behavior;
            win.more_open[2] = true;
            win.scroll_to_end_next = true;
        }),
        ("f15-try-all", |win| {
            win.tried = [true; 3];
            win.switched = Some(Switched { screen_name: "DELL U2720Q".into(), to: 1, only_screen: false });
        }),
        ("f24-pad-menu", |win| win.step = Step::Pad),
        ("f26-done-hints-rec", |win| {
            win.step = Step::Done;
            win.rec = Some(Rec::List { key: "shortcuts.hints", replaces: None });
            win.focus = Some(Ctl::Cancel);
        }),
    ];
    for (state, setup) in &states {
        let mut win = Win {
            hwnd: HWND::default(), scale, theme, fonts: Fonts::new(scale), step: Step::Try, more_open: [false; 5], tried: [false; 3], switched: None,
            scroll: 0.0, scroll_to_end_next: false, content: 0.0, step_view: (0.0, 0.0), hits: vec![], focus: Some(Ctl::Next), last_input_was_a_key: true, hover: None, press: None, client_w: CLIENT_W, client_h: SHORT_CLIENT_H, tallest_client_h: TALL_CLIENT_H,
            grow: None, rec: None, refused: None, prompt: None, menu: None, failed_save: None,
            pics: Pics { screens: screens.clone(), view: view.clone(), pad: pad([nothing; 4], true), screen_under_mouse: "DISPLAY2".into() },
            tree: Arc::new(Mutex::new(Node::default())),
        };
        setup(&mut win);
        win.last_input_was_a_key = win.focus != Some(Ctl::Next);
        win.client_h = win.step.height();
        let out = measure(&win);
        let view_h = out.step_view.1 - out.step_view.0;
        if win.scroll_to_end_next {
            win.scroll = (out.content - view_h).max(0.0);
        } else if let Some(at) = out.hits.iter().find(|hit| Some(hit.ctl.keyboard_stop()) == win.focus && hit.group == IN_THE_STEP).map(|hit| hit.at)
            && at.1 + at.3 + 12.0 > out.step_view.1
        {
            win.scroll = (at.1 + at.3 + 12.0 - out.step_view.1).min((out.content - view_h).max(0.0));
        }
        win.hits = measure(&win).hits;
        if *state == "f24-pad-menu"
            && let Some(at) = win.hits.iter().find(|hit| hit.ctl == Ctl::Picker(settings::GESTURE_ROWS.iter().position(|row| *row == (3, Motion::Up)).unwrap())).map(|hit| hit.at)
        {
            let row = settings::GESTURE_ROWS.iter().position(|row| *row == (3, Motion::Up)).unwrap();
            win.menu = Some(Menu { row, times: 1, digit_family: None, picker_at: at, focus: 0 });
        }
        f(state, &win);
    }
}

#[test]
#[ignore]
fn render_first_run() {
    assert!(ui::canvas::gdiplus());
    let _no_settings_page_render_swaps_the_settings_meanwhile = crate::settings_page::tests::ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("welcome");
    std::fs::create_dir_all(&dir).unwrap();
    let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let runs: Vec<(&str, Theme, f32)> = vec![("light", ui::LIGHT, 1.0), ("dark", ui::DARK, 1.0), ("hc", night_sky, 1.0), ("light-150", ui::LIGHT, 1.5), ("rose", ui::tests::rose(true), 1.0), ("rose-dark", ui::tests::rose(false), 1.0)];
    for (theme_name, theme, scale) in &runs {
        each_state(*theme, *scale, &mut |state, win| {
            let (width_px, height_px) = ((CLIENT_W * scale).round() as i32, (win.client_h * scale).round() as i32);
            ui::tests::save_png(width_px, height_px, &dir.join(format!("{state}-{theme_name}.png")), |dc| {
                let mut c = Canvas::new(dc, true, *scale, *theme, &win.fonts);
                c.boxed((0.0, 0.0, CLIENT_W + 1.0, win.client_h + 1.0), 0.0, theme.b.bg, None);
                compose(&mut c, win);
            });
        });
    }
}

#[test]
#[ignore]
fn snapshot_first_run() {
    use std::fmt::Write;
    assert!(ui::canvas::gdiplus());
    let _no_settings_page_render_swaps_the_settings_meanwhile = crate::settings_page::tests::ONE_SETTINGS_TEST_AT_A_TIME.lock();
    settings::store::use_for_test("");
    let night_sky = ui::high_contrast([0x000000, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let mut got = String::new();
    for (theme_name, theme) in [("light", ui::LIGHT), ("hc", night_sky)] {
        each_state(theme, 1.0, &mut |state, win| {
            let out = measure(win);
            let _ = writeln!(got, "== {state} {theme_name}");
            for hit in &out.hits {
                let _ = writeln!(got, "hit {:?} {} {}", hit.ctl, hit.group, crate::snapshot::dip_box_to_a_tenth(hit.at));
            }
            for (ctl, node) in &out.narrator_reads {
                let _ = writeln!(got, "say {ctl:?} {}", crate::snapshot::what_narrator_hears(node));
            }
            for node in &out.words_around_stops {
                let _ = writeln!(got, "text {}", crate::snapshot::what_narrator_hears(node));
            }
        });
    }
    crate::snapshot::check("welcome", &got);
}
