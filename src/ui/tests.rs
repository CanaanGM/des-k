use super::*;
use windows::core::GUID;

const PLAIN: Look = Look { apps_light: true, system_light: true, transparency: true, hc: None, accent: None };

pub(crate) fn rose(light: bool) -> Theme {
    let mut ws = [None; 9];
    (ws[0], ws[1]) = (Some(0x1E2A78), Some(0xFFE066));
    resolve(light, PLAIN, Accent::Rgb(0xE0457B), ws)
}

#[test]
fn with_no_accent_and_no_colors_the_constants_the_renders_draw_are_look_b_exactly_as_approved() {
    let t = resolve(true, PLAIN, Accent::Windows, [None; 9]).b;
    let hexes = |v: &[u32]| v.iter().map(|c| format!("{c:06X}")).collect::<Vec<_>>();
    assert_eq!(hexes(&[t.acc_a, t.acc_b, t.on_acc_b, t.link, t.held]), hexes(&[ACC_A, ACC_B, ON_ACC_B, 0x8E3FD9, 0xF1E8FA]));
    let d = resolve(false, PLAIN, Accent::Windows, [None; 9]).b;
    assert_eq!(hexes(&[d.link, d.held]), hexes(&[0xB27CE5, 0x3F2F4E]));
    assert!(resolve(true, PLAIN, Accent::Windows, [None; 9]) == LIGHT);
    assert!(resolve(false, PLAIN, Accent::Windows, [None; 9]) == DARK);
}

#[test]
fn ink_on_a_color_is_whichever_of_near_black_or_white_reads_better_on_it() {
    assert_eq!(ink(0xFFE066), 0x14141A);
    assert_eq!(ink(0x1E2A78), 0xFFFFFF);
    assert_eq!(ink(0x8E3FD9), 0xFFFFFF);
    assert!(WS.iter().all(|c| ink(*c) == 0x14141A));
}

#[test]
fn a_link_reaches_4_5_to_1_on_its_card_for_any_accent_so_a_small_link_always_reads() {
    assert_eq!(resolve(false, PLAIN, Accent::Windows, [None; 9]).b.link, 0xB27CE5);
    for (light, acc) in [(true, 0xE0457B), (false, 0xE0457B), (true, 0xFFE066), (false, 0x1E2A78), (true, 0x8E3FD9)] {
        let b = resolve(light, PLAIN, Accent::Rgb(acc), [None; 9]).b;
        assert!(contrast(b.link, b.card) >= 4.5, "{acc:06X} light {light}: {:06X}", b.link);
    }
}

#[test]
fn window_marks_turn_dark_on_a_pale_tile_you_chose_and_stay_white_on_des_ks_nine() {
    let mut ws = [None; 9];
    ws[4] = Some(0xFFF4B0);
    let b = resolve(true, PLAIN, Accent::Windows, ws).b;
    assert_eq!(b.marks_on_ws[4], mix(0xFFF4B0, 0x14141A, 0.55));
    assert!((0..9).filter(|&i| i != 4).all(|i| b.marks_on_ws[i] == 0xFFFFFF));
    assert!(WS.iter().all(|c| contrast(0xFFFFFF, *c) >= 1.6));
}

#[test]
fn the_windows_accent_fills_light_windows_with_dark1_and_dark_ones_with_light2_and_your_color_wins_in_both() {
    let mut bytes = [0u8; 32];
    bytes[16..19].copy_from_slice(&[0xC4, 0x2B, 0x1C]);
    bytes[4..7].copy_from_slice(&[0xF0, 0x9A, 0x8C]);
    let p = palette_of(&bytes).unwrap();
    let with = Look { accent: Some(p), ..PLAIN };
    assert_eq!(resolve(true, with, Accent::Windows, [None; 9]).b.acc, 0xC42B1C);
    assert_eq!(resolve(false, with, Accent::Windows, [None; 9]).b.acc, 0xF09A8C);
    assert_eq!(palette_of(&bytes[..31]), None);
    assert_eq!(resolve(false, with, Accent::Rgb(0xE0457B), [None; 9]).b.acc, 0xE0457B);
}

#[test]
fn your_color_changes_only_its_own_workspace_and_high_contrast_ignores_every_color_but_windows_own() {
    let mut ws = [None; 9];
    ws[2] = Some(0x1E2A78);
    let b = resolve(true, PLAIN, Accent::Rgb(0xFFE066), ws).b;
    assert_eq!((b.ws[2], b.on_ws[2], b.ws[0], b.on_ws[0]), (0x1E2A78, 0xFFFFFF, WS[0], 0x14141A));
    assert_eq!(b.on_acc, 0x14141A);
    let hc = Look { hc: Some([0x000000, 0xFFFFFF, 0x1AEBFF, 0x000001, 0x3FF23F]), accent: Some([0xC42B1C; 8]), ..PLAIN };
    let b = resolve(true, hc, Accent::Rgb(0xE0457B), ws).b;
    assert_eq!((b.acc, b.acc_a, b.acc_b, b.ws[2], b.on_ws), (0x1AEBFF, 0x1AEBFF, 0x1AEBFF, 0x1AEBFF, [0x000001; 9]));
    assert_eq!(resolve(true, PLAIN, Accent::Rgb(0xE0457B), ws).b.logo, LOGO);
}

pub(crate) const fn plain() -> Look {
    PLAIN
}

#[test]
fn the_presets_start_with_the_nine_workspace_colors_so_a_workspaces_default_sits_at_its_number() {
    assert_eq!(PRESETS[..9], WS);
    assert_eq!(PRESETS[9..], [0x8E3FD9, 0x92BF4F, 0x92A7BD]);
}

pub(crate) fn save_png(w: i32, h: i32, path: &std::path::Path, f: impl FnOnce(HDC)) {
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        f(mem);
        SelectObject(mem, old);
        let mut image = std::ptr::null_mut();
        gp::GdipCreateBitmapFromHBITMAP(bmp, HPALETTE::default(), &mut image);
        let png = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        let status = gp::GdipSaveImageToFile(image.cast(), &HSTRING::from(path.as_os_str()), &png, std::ptr::null());
        assert_eq!(status.0, 0, "{}", path.display());
        gp::GdipDisposeImage(image.cast());
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
    }
}
