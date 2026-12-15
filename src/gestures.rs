use crate::settings::{self, Action, Motion};
use crate::ws::switch::Source;
use crate::{finder, keys, overview, welcome, ws};

const MOTIONS: [Motion; 5] = [Motion::Left, Motion::Right, Motion::Up, Motion::Down, Motion::Tap];

pub fn pack(fingers: u8, motion: Motion, times: u8) -> usize {
    let motion_index = MOTIONS.iter().position(|&listed| listed == motion).expect("every motion is listed");
    fingers as usize | motion_index << 8 | (times as usize) << 16
}

fn unpack(wparam: usize) -> Option<(u8, Motion, u8)> {
    Some((wparam as u8, *MOTIONS.get((wparam >> 8) as u8 as usize)?, (wparam >> 16) as u8))
}

pub fn run(gesture: usize) {
    let Some((fingers, motion, times)) = unpack(gesture) else { return };
    let Some(action) = settings::get().rule(fingers, motion, times) else {
        return info!("gesture {fingers} {}: its rule went with a settings change", motion.word());
    };
    keys::let_des_k_move_focus();
    match action {
        Action::Switch(direction) if overview::is_open() => {
            overview::step_workspace(direction);
        }
        Action::Switch(direction) => {
            close_finder_and_overview();
            ws::switch::switch(direction, Source::Pointer);
            welcome::tried(welcome::Try::Switch);
        }
        Action::Back => {
            close_finder_and_overview();
            ws::switch::back(Source::Pointer);
        }
        Action::Send(direction, follow) => {
            close_finder_and_overview();
            ws::moves::send(ws::moves::To::Step(direction), follow);
        }
        Action::Jump(workspace) if overview::is_open() => {
            overview::show_workspace(workspace);
        }
        Action::Jump(workspace) => {
            close_finder_and_overview();
            ws::switch::jump(workspace, Source::Pointer);
        }
        Action::SendTo(workspace, follow) => {
            close_finder_and_overview();
            ws::moves::send(ws::moves::To::Index(workspace), follow);
        }
        Action::Finder => {
            overview::close(true);
            finder::toggle(Source::Pointer);
        }
        Action::Overview if overview::is_open() => {}
        Action::Overview => {
            finder::close(true);
            overview::toggle();
            welcome::tried(welcome::Try::Overview);
        }
        Action::ShowDesktop if finder::is_open() || overview::is_open() => close_finder_and_overview(),
        Action::ShowDesktop => ws::focus::show_desktop(),
        Action::AppNext => {
            close_finder_and_overview();
            ws::focus::app_next();
        }
        Action::AppPrevious => {
            close_finder_and_overview();
            ws::focus::app_previous();
        }
        Action::Pin => {
            close_finder_and_overview();
            ws::moves::pin();
        }
        Action::Keys(vks) => keys::tap_straight_to_windows(vks),
        Action::MiddleClick => keys::middle_click(),
        Action::Combo(combo) => keys::type_as_if_you_pressed(combo),
        Action::Nothing => {}
    }
}

fn close_finder_and_overview() {
    finder::close(true);
    overview::close(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gesture_survives_the_trip_to_the_main_thread_so_a_swipe_never_runs_another_swipes_rule() {
        for (fingers, motion) in settings::GESTURE_ROWS {
            for times in [1, 2] {
                assert_eq!(unpack(pack(fingers, motion, times)), Some((fingers, motion, times)));
            }
        }
    }
}
