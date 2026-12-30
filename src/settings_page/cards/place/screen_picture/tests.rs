use super::*;

const FULL_HD: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };

fn picture(pos: Pos) -> ScreenPicture {
    ScreenPicture { work_area_at: (300.0, 100.0), dip_per_px: 344.0 / 1920.0, work: FULL_HD, screen_scale: 1.0, usual_dip: (238.0, 76.0), pos }
}

fn every_spot() -> impl Iterator<Item = Pos> {
    let spots = settings::SPOTS.iter().filter(|(_, spot)| *spot != Spot::Custom).map(|&(_, spot)| Pos { spot, ..Pos::default() });
    let custom = [(0.0, 0.0), (50.0, 50.0), (100.0, 100.0), (20.0, 80.0), (90.0, 10.0), (100.0, 50.0)].map(|(x, y)| Pos { spot: Spot::Custom, x, y, ..Pos::default() });
    spots.chain(custom)
}

#[test]
fn the_card_in_the_picture_takes_the_same_share_of_the_screen_as_the_real_one() {
    for size in [50, 100, 200, 300] {
        let p = picture(Pos { size, ..Pos::default() });
        let (_, _, w, h) = p.card_at(p.pos);
        let (_, _, work_w, work_h) = p.work_box();
        let share = size as f32 / 100.0;
        assert!((w / work_w - 238.0 * share / 1920.0).abs() < 0.001, "{size}");
        assert!((h / work_h - 76.0 * share / 1032.0).abs() < 0.001, "{size}");
    }
}

#[test]
fn a_press_on_the_corner_with_no_move_keeps_the_size_even_one_typed_between_the_steps() {
    for pos in every_spot() {
        for size in [50, 73, 100, 137, 300] {
            let p = picture(Pos { size, ..pos });
            let (cx, cy) = p.corner();
            let mut drag = CornerDrag::start(p, (cx + 3.0, cy - 2.0));
            drag.move_to((cx + 3.0, cy - 2.0));
            assert_eq!(drag.size, size, "{pos:?}");
        }
    }
}

#[test]
fn the_corner_follows_the_mouse_to_any_step_from_any_place() {
    for pos in every_spot() {
        let p = picture(pos);
        for size in (SIZE_LEAST..=SIZE_MOST).step_by(SIZE_STEP) {
            let mut drag = CornerDrag::start(p, p.corner());
            drag.move_to(p.corner_at(Pos { size, ..pos }));
            assert_eq!(drag.size, size, "{pos:?}");
        }
    }
}

#[test]
fn far_past_either_end_is_the_least_or_the_most() {
    for pos in every_spot() {
        let p = picture(pos);
        let (left, top) = p.inner_corner_is_left_and_top();
        let toward = |far: f32| (if left { -far } else { far }, if top { -far } else { far });
        let mut drag = CornerDrag::start(p, p.corner());
        let (cx, cy) = p.corner();
        let (dx, dy) = toward(2000.0);
        drag.move_to((cx + dx, cy + dy));
        assert_eq!(drag.size, SIZE_MOST, "{pos:?}");
        drag.move_to((cx - dx, cy - dy));
        assert_eq!(drag.size, SIZE_LEAST, "{pos:?}");
    }
}

#[test]
fn the_corner_you_drag_faces_the_middle_of_the_screen_so_it_never_hides_in_an_edge() {
    let (work_x, work_y, work_w, work_h) = picture(Pos::default()).work_box();
    for pos in every_spot() {
        let (x, y) = picture(pos).corner();
        assert!(x > work_x + 1.0 && x < work_x + work_w - 1.0 && y > work_y + 1.0 && y < work_y + work_h - 1.0, "{pos:?}: {x} {y}");
    }
    let leans = |spot| picture(Pos { spot, ..Pos::default() }).corner_leans_like_a_backslash();
    assert!(leans(Spot::TopLeft) && leans(Spot::Center) && leans(Spot::BottomRight));
    assert!(!leans(Spot::TopRight) && !leans(Spot::BottomLeft));
}
