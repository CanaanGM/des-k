use super::*;

#[test]
fn a_cut_name_never_ends_in_a_stub_of_three_letters_or_fewer_and_a_name_with_no_room_is_dropped() {
    let fonts = Fonts::new(1.0);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    let dc = unsafe { GetDC(None) };
    let c = Canvas::new(dc, false, 1.0, LIGHT, &fonts);
    let name = "Research and reading";
    assert_eq!(c.fit(name, F::Small, c.width("Research and r…", F::Small)), "Research and r…");
    assert_eq!(c.fit_name(name, F::Small, c.width("Research and r…", F::Small)), "Research and…");
    assert_eq!(c.fit_name(name, F::Small, c.width("Research and read…", F::Small)), "Research and read…");
    assert_eq!(c.fit_name("Mail and more", F::Small, c.width("Mail and…", F::Small)), "Mail and…");
    assert_eq!(c.fit_name(name, F::Small, 1.0), "");
    assert_eq!(c.fit_name(name, F::Small, 400.0), name);
    // why unsafe: https://canaangm.github.io/des-k/code.html#drawing
    unsafe { ReleaseDC(None, dc) };
}
