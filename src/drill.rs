use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Duration;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop {
    KillAfterHide,
    KillAfterSend,
    KillMidRestore,
    PauseMidSwitch,
}

impl Stop {
    fn name(self) -> &'static str {
        match self {
            Stop::KillAfterHide => "kill_after_hide",
            Stop::KillAfterSend => "kill_after_send",
            Stop::KillMidRestore => "kill_mid_restore",
            Stop::PauseMidSwitch => "pause_mid_switch",
        }
    }
}

const PAUSE_HOLDING_THE_SWITCH_AND_ITS_LOCK: Duration = Duration::from_secs(15);

const SWITCH_TIMES_KEPT: usize = 20_000;

static ARMED: OnceLock<Option<Stop>> = OnceLock::new();

fn armed_by(desk_drill: Option<&str>) -> Result<Option<Stop>, String> {
    let Some(v) = desk_drill.map(str::trim).filter(|v| !v.is_empty()) else { return Ok(None) };
    [Stop::KillAfterHide, Stop::KillAfterSend, Stop::KillMidRestore, Stop::PauseMidSwitch]
        .into_iter()
        .find(|s| s.name() == v)
        .map(Some)
        .ok_or_else(|| v.to_string())
}

pub fn arm() {
    let value = std::env::var("DESK_DRILL").ok();
    let armed = match armed_by(value.as_deref()) {
        Ok(s) => s,
        Err(v) => {
            warn!("drill build: DESK_DRILL={v:?} is not a stop point, nothing armed");
            None
        }
    };
    match armed {
        Some(s) => warn!("drill build: stop point {} armed", s.name()),
        None => warn!("drill build: no stop point"),
    }
    let _ = ARMED.set(armed);
    STRESS.with_borrow_mut(|s| s.switch_micros.reserve_exact(SWITCH_TIMES_KEPT));
}

pub fn at(stop: Stop) {
    if ARMED.get().copied().flatten() != Some(stop) {
        return;
    }
    if stop == Stop::PauseMidSwitch {
        warn!("drill: pausing {} s at {}", PAUSE_HOLDING_THE_SWITCH_AND_ITS_LOCK.as_secs(), stop.name());
        std::thread::sleep(PAUSE_HOLDING_THE_SWITCH_AND_ITS_LOCK);
        return warn!("drill: carrying on after {}", stop.name());
    }
    warn!("drill: stopping hard at {}", stop.name());
    crate::log::flush();
    end_like_task_managers_end_task();
}

fn end_like_task_managers_end_task() {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 1);
    }
}

#[derive(Default)]
struct Stress {
    switch_micros: Vec<u32>,
    switches: u64,
    reloads: u64,
}

impl Stress {
    fn switched(&mut self, took: Duration) {
        self.switches += 1;
        if self.switch_micros.len() < self.switch_micros.capacity().min(SWITCH_TIMES_KEPT) {
            self.switch_micros.push(u32::try_from(took.as_micros()).unwrap_or(u32::MAX));
        }
    }
}

thread_local! {
    static STRESS: RefCell<Stress> = RefCell::default();
}

pub fn switched(took: Duration) {
    STRESS.with_borrow_mut(|s| s.switched(took));
}

pub fn reloaded() {
    STRESS.with_borrow_mut(|s| s.reloads += 1);
}

fn nearest_rank(sorted: &[u32], percent: usize) -> Option<u32> {
    let at = (percent * sorted.len()).div_ceil(100).max(1);
    sorted.get(at - 1).copied()
}

fn ms(micros: Option<u32>) -> String {
    micros.map_or_else(|| "-".into(), |m| format!("{:.1}ms", f64::from(m) / 1000.0))
}

fn stress_line(switches: u64, reloads: u64, sorted: &[u32]) -> String {
    format!(
        "drill: stress switches={switches} reloads={reloads} p50={} p95={} max={}",
        ms(nearest_rank(sorted, 50)),
        ms(nearest_rank(sorted, 95)),
        ms(sorted.last().copied())
    )
}

pub fn report() {
    let text = STRESS.with_borrow_mut(|s| {
        s.switch_micros.sort_unstable();
        stress_line(s.switches, s.reloads, &s.switch_micros)
    });
    info!("{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_stay_nearest_rank_so_p95_compares_across_releases() {
        let sorted: Vec<u32> = (1..=20).map(|i| i * 1000).collect();
        assert_eq!(nearest_rank(&sorted, 50), Some(10_000));
        assert_eq!(nearest_rank(&sorted, 95), Some(19_000));
        assert_eq!(nearest_rank(&sorted[..10], 95), Some(10_000));
        assert_eq!(nearest_rank(&[1234], 50), Some(1234));
        assert_eq!(nearest_rank(&[1234], 95), Some(1234));
        assert_eq!(nearest_rank(&[], 50), None);
    }

    #[test]
    fn quit_line_keeps_the_words_units_and_dash_drill_ps1_parses() {
        let sorted: Vec<u32> = (1..=20).map(|i| i * 1000 + 49).collect();
        assert_eq!(stress_line(20, 21, &sorted), "drill: stress switches=20 reloads=21 p50=10.0ms p95=19.0ms max=20.0ms");
        assert_eq!(stress_line(1, 0, &[1240]), "drill: stress switches=1 reloads=0 p50=1.2ms p95=1.2ms max=1.2ms");
        assert_eq!(stress_line(0, 3, &[]), "drill: stress switches=0 reloads=3 p50=- p95=- max=-");
    }

    #[test]
    fn times_stop_at_the_room_reserved_at_start_so_measuring_never_grows_the_memory_the_run_watches() {
        let mut s = Stress::default();
        s.switch_micros.reserve_exact(SWITCH_TIMES_KEPT);
        let room = s.switch_micros.capacity();
        for _ in 0..SWITCH_TIMES_KEPT + 5 {
            s.switched(Duration::from_micros(700));
        }
        assert_eq!((s.switches, s.switch_micros.len(), s.switch_micros.capacity()), (SWITCH_TIMES_KEPT as u64 + 5, SWITCH_TIMES_KEPT, room));
    }

    #[test]
    fn desk_drill_names_exactly_one_stop_point_so_a_typo_never_arms_another() {
        assert_eq!(armed_by(Some("kill_after_hide")), Ok(Some(Stop::KillAfterHide)));
        assert_eq!(armed_by(Some("kill_after_send")), Ok(Some(Stop::KillAfterSend)));
        assert_eq!(armed_by(Some("kill_mid_restore")), Ok(Some(Stop::KillMidRestore)));
        assert_eq!(armed_by(Some(" pause_mid_switch ")), Ok(Some(Stop::PauseMidSwitch)));
        assert_eq!(armed_by(Some("kill_after_hid")), Err("kill_after_hid".into()));
        assert_eq!(armed_by(Some("KILL_AFTER_HIDE")), Err("KILL_AFTER_HIDE".into()));
        assert_eq!(armed_by(None), Ok(None));
        assert_eq!(armed_by(Some("")), Ok(None));
    }
}
