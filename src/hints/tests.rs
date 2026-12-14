use super::*;
use super::rows::read;
use crate::settings::{ALT, CTRL, Gesture, WIN};
use crate::setup::Wrote;
use crate::ui::{DARK, LIGHT};

pub(super) fn combo_of(mods: u8, vk: u16) -> Combo {
    Combo { mods, vk }
}

pub(super) fn touchpad_running() -> State {
    State { touchpad_present: true, reading_enabled: true, rows: [PadRow::Nothing; 4], windows_gestures_off: true, values_saved: true }
}

pub(super) fn designs_own_settings() -> Settings {
    let mut s = Settings::default();
    s.previous.push(combo_of(CTRL | ALT, VK_LEFT.0));
    s.next.push(combo_of(CTRL | ALT, VK_RIGHT.0));
    s.send_previous.clear();
    s.jump = None;
    s.finder = vec![combo_of(WIN | ALT, b'F' as u16)];
    s.copilot_as_right_ctrl = false;
    s.hints = vec![combo_of(WIN | CTRL, b'H' as u16)];
    let set = |s: &mut Settings, f, m, t, a| {
        s.gestures.retain(|g: &Gesture| (g.fingers, g.motion, g.times) != (f, m, t));
        s.gestures.push(Gesture { fingers: f, motion: m, times: t, action: a });
    };
    set(&mut s, 4, Motion::Up, 2, Action::Finder);
    set(&mut s, 3, Motion::Down, 1, Action::Nothing);
    set(&mut s, 3, Motion::Tap, 1, Action::Combo(combo_of(CTRL | ALT, b'T' as u16)));
    set(&mut s, 4, Motion::Tap, 1, Action::Jump(2));
    s
}

type Shot<'a> = (&'a str, &'a Settings, State, Option<GaveBack>, Rec, f32);

#[test]
#[ignore]
fn render() {
    ui::canvas::gdiplus();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("hints");
    std::fs::create_dir_all(&dir).unwrap();
    let d = Settings::default();
    let keyed = Settings { hints: vec![combo_of(WIN | CTRL, b'H' as u16)], ..Settings::default() };
    let rec = Rec::Recording(None);
    let clash = after_recording(&d, combo_of(WIN, b'F' as u16)).unwrap();
    let rows = |r: [PadRow; 4]| State { rows: r, ..touchpad_running() };
    let wait = rows([PadRow::StillOn, PadRow::Nothing, PadRow::StillOn, PadRow::Nothing]);
    let cant = rows([PadRow::Nothing, PadRow::CantRead, PadRow::Nothing, PadRow::Nothing]);
    let back = Some(GaveBack { wrote_per_row: [Wrote::All; 4], forgot_saved_values: true });
    let my = designs_own_settings();
    let all = Settings { copilot_as_right_ctrl: true, act_on: crate::settings::ActOn::Focus, ..Settings::default() };
    let states: Vec<Shot> = vec![
        ("defaults", &d, touchpad_running(), None, Rec::Idle, CLIENT_H),
        ("key-set", &keyed, touchpad_running(), None, Rec::Idle, CLIENT_H),
        ("recording", &d, touchpad_running(), None, rec, CLIENT_H),
        ("clash", &d, touchpad_running(), None, clash, CLIENT_H),
        ("mine", &my, touchpad_running(), None, Rec::Idle, CLIENT_H),
        ("still-on", &d, wait, None, Rec::Idle, CLIENT_H),
        ("cant-read", &d, cant, None, Rec::Idle, CLIENT_H),
        ("given-back", &d, State { rows: [PadRow::StillOn; 4], windows_gestures_off: false, values_saved: false, ..touchpad_running() }, back, Rec::Idle, CLIENT_H),
        ("reading-off", &d, State { reading_enabled: false, ..touchpad_running() }, None, Rec::Idle, CLIENT_H),
        ("reading-off-windows", &d, State { reading_enabled: false, windows_gestures_off: false, ..touchpad_running() }, None, Rec::Idle, CLIENT_H),
        ("no-touchpad", &d, State { touchpad_present: false, ..touchpad_running() }, None, Rec::Idle, CLIENT_H),
        ("short", &d, touchpad_running(), None, Rec::Idle, 528.0),
        ("tall", &all, touchpad_running(), None, Rec::Idle, 860.0),
    ];
    let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
    let themes: [(&str, Theme, f32); 5] = [("light", LIGHT, 1.0), ("dark", DARK, 1.0), ("hc", aquatic, 1.0), ("desert", desert, 1.0), ("light-150", LIGHT, 1.5)];
    for (tname, t, scale) in themes {
        let fonts = ui::fonts::fonts(scale);
        for (name, s, state, back, rec, height) in &states {
            let v = read(s, state, *back);
            let (w, h) = ((CLIENT_W * scale).round() as i32, (height * scale).round() as i32);
            ui::tests::save_png(w, h, &dir.join(format!("{name}-{tname}.png")), |dc| {
                let c = Canvas::new(dc, true, scale, t, &fonts);
                let mut places = vec![];
                compose(&c, &mut places, &v, rec, None, *height, 0.0);
                for p in &places {
                    let focus = p.id == ID_CANCEL_RECORDING && matches!(rec, Rec::Clash { .. });
                    c.fill_rr((p.bx.0 - FOCUS_RING_ROOM, p.bx.1 - FOCUS_RING_ROOM, p.bx.2 + 2.0 * FOCUS_RING_ROOM, p.bx.3 + 2.0 * FOCUS_RING_ROOM), 0.0, op(p.back));
                    paint_button(&c, p, p.bx, false, focus);
                }
            });
        }
    }
}
