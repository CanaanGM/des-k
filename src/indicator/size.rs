use super::*;
use crate::settings::SIZE_USUAL;

pub(crate) fn scale_at_size(screen_scale: f32, size: u32, usual_dip: (f32, f32), work: RECT) -> f32 {
    if size == SIZE_USUAL {
        return screen_scale;
    }
    let wanted = (screen_scale * size as f32).round() / 100.0;
    if size < SIZE_USUAL {
        return wanted;
    }
    let fills_the_work_area = ((work.right - work.left) as f32 / usual_dip.0).min((work.bottom - work.top) as f32 / usual_dip.1);
    wanted.min((fills_the_work_area * 100.0).floor() / 100.0).max(screen_scale)
}

pub(crate) fn px((w, h): (f32, f32), scale: f32) -> (i32, i32) {
    ((w * scale).ceil() as i32, (h * scale).ceil() as i32)
}

pub(super) fn scale_fonts_and_px(style: Style, card: &Card, screen_scale: f32, size: u32, work: RECT, theme: Theme) -> (f32, Rc<Fonts>, (i32, i32)) {
    let usual_fonts = ui::fonts::fonts(screen_scale);
    let usual_dip = measured(style, card, screen_scale, theme, &usual_fonts);
    let scale = scale_at_size(screen_scale, size, usual_dip, work);
    if scale == screen_scale {
        return (scale, usual_fonts, px(usual_dip, scale));
    }
    let fonts = ui::fonts::sized(scale);
    let dip = measured(style, card, scale, theme, &fonts);
    (scale, fonts, px(dip, scale))
}

#[cfg(test)]
mod tests;
