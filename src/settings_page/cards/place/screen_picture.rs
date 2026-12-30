use super::*;
use crate::indicator::size;
use crate::settings::{Pos, SIZE_LEAST, SIZE_MOST, Spot};

const SIZE_STEP: usize = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::settings_page) struct ScreenPicture {
    pub(super) work_area_at: (f32, f32),
    pub(super) dip_per_px: f32,
    pub(super) work: RECT,
    pub(super) screen_scale: f32,
    pub(super) usual_dip: (f32, f32),
    pub(super) pos: Pos,
}

impl ScreenPicture {
    pub(super) fn work_box(&self) -> Bx {
        let k = self.dip_per_px;
        (self.work_area_at.0, self.work_area_at.1, (self.work.right - self.work.left) as f32 * k, (self.work.bottom - self.work.top) as f32 * k)
    }

    pub(super) fn picture_dip_per_indicator_dip(&self, pos: Pos) -> f32 {
        size::scale_at_size(self.screen_scale, pos.size, self.usual_dip, self.work) * self.dip_per_px
    }

    pub(super) fn card_at(&self, pos: Pos) -> Bx {
        let k = self.dip_per_px;
        let (w, h) = size::px(self.usual_dip, size::scale_at_size(self.screen_scale, pos.size, self.usual_dip, self.work));
        let (x, y) = crate::indicator::place(self.work, w, h, pos, self.screen_scale);
        (self.work_area_at.0 + (x - self.work.left) as f32 * k, self.work_area_at.1 + (y - self.work.top) as f32 * k, w as f32 * k, h as f32 * k)
    }

    fn inner_corner_is_left_and_top(&self) -> (bool, bool) {
        match self.pos.spot {
            Spot::Custom => (self.pos.x > 50.0, self.pos.y > 50.0),
            spot => (spot_index(spot) % 3 == 2, spot_index(spot) / 3 == 2),
        }
    }

    pub(in crate::settings_page) fn corner_leans_like_a_backslash(&self) -> bool {
        let (left, top) = self.inner_corner_is_left_and_top();
        left == top
    }

    fn corner_at(&self, pos: Pos) -> (f32, f32) {
        let (left, top) = self.inner_corner_is_left_and_top();
        let (x, y, w, h) = self.card_at(pos);
        (if left { x } else { x + w }, if top { y } else { y + h })
    }

    pub(in crate::settings_page) fn corner(&self) -> (f32, f32) {
        self.corner_at(self.pos)
    }

    pub(super) fn grip_box(&self, side: f32, out_from_the_card: f32) -> Bx {
        let (left, top) = self.inner_corner_is_left_and_top();
        let (x, y) = self.corner();
        let middle = (if left { x - out_from_the_card } else { x + out_from_the_card }, if top { y - out_from_the_card } else { y + out_from_the_card });
        (middle.0 - side / 2.0, middle.1 - side / 2.0, side, side)
    }

    pub(in crate::settings_page) fn size_with_its_corner_nearest(&self, (x, y): (f32, f32)) -> u32 {
        let off = |size: &u32| {
            let (cx, cy) = self.corner_at(Pos { size: *size, ..self.pos });
            (cx - x).powi(2) + (cy - y).powi(2)
        };
        std::iter::once(self.pos.size).chain((SIZE_LEAST..=SIZE_MOST).step_by(SIZE_STEP)).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(self.pos.size)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::settings_page) struct CornerDrag {
    pub(in crate::settings_page) picture_when_grabbed: ScreenPicture,
    pub(in crate::settings_page) grabbed_off_the_corner_by: (f32, f32),
    pub(in crate::settings_page) size: u32,
}

impl CornerDrag {
    pub(in crate::settings_page) fn start(picture: ScreenPicture, (x, y): (f32, f32)) -> CornerDrag {
        let (cx, cy) = picture.corner();
        CornerDrag { picture_when_grabbed: picture, grabbed_off_the_corner_by: (x - cx, y - cy), size: picture.pos.size }
    }

    pub(in crate::settings_page) fn move_to(&mut self, (x, y): (f32, f32)) {
        let (off_x, off_y) = self.grabbed_off_the_corner_by;
        self.size = self.picture_when_grabbed.size_with_its_corner_nearest((x - off_x, y - off_y));
    }
}

#[cfg(test)]
mod tests;
