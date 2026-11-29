use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use windows::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
    System::{
        Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_VALUE_TYPE, RRF_RT_ANY, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
        RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOW, WTSQuerySessionInformationW, WTSSessionInfo},
    },
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const PRECISION_TOUCHPAD_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad");
const VALUES_OFF_AT: [(&str, u32); 13] = [
    ("ThreeFingerTapEnabled", 0),
    ("CustomThreeFingerTap", 0),
    ("ThreeFingerUp", 0),
    ("ThreeFingerDown", 0),
    ("ThreeFingerLeft", 0),
    ("ThreeFingerRight", 0),
    ("ThreeFingerSlideEnabled", 0xffff),
    ("FourFingerTapEnabled", 0),
    ("CustomFourFingerTap", 0),
    ("FourFingerUp", 0),
    ("FourFingerDown", 0),
    ("FourFingerLeft", 0),
    ("FourFingerRight", 0),
];
pub const ROWS: [(&str, &[usize]); 4] = [
    ("3-finger swipes", &[2, 3, 4, 5, 6]),
    ("3-finger taps", &[0, 1]),
    ("4-finger swipes", &[9, 10, 11, 12]),
    ("4-finger taps", &[7, 8]),
];
const LARGEST_SAVED_VALUE: u32 = 0xffff;
const SETTINGS_PAGE: &str = "ms-settings:devices-touchpad";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Nothing,
    StillOn,
    CantRead,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wrote {
    All,
    Part,
    NotOne,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GaveBack {
    pub wrote_per_row: [Wrote; 4],
    pub forgot_saved_values: bool,
}

impl GaveBack {
    pub fn some_write_failed(&self) -> bool {
        self.wrote_per_row.iter().any(|wrote| *wrote != Wrote::All)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct State {
    pub touchpad_present: bool,
    pub reading_enabled: bool,
    pub rows: [Row; 4],
    pub windows_gestures_off: bool,
    pub values_saved: bool,
}

#[derive(Clone, PartialEq, Debug)]
enum Read {
    Dword(u32),
    Missing,
    Unusable(String),
}

type SavedValues = [Option<u32>; 13];

#[derive(Default, PartialEq, Debug)]
struct TouchpadFile {
    saved: Option<SavedValues>,
    written_back_at_logon: Option<u64>,
}

struct FailedWrite {
    index: usize,
    name_and_why: String,
}

static TOUCHPAD_TXT: Mutex<()> = Mutex::new(());

fn lock_touchpad_txt() -> MutexGuard<'static, ()> {
    TOUCHPAD_TXT.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_value(name: &str) -> Read {
    let (mut kind, mut data, mut size) = (REG_VALUE_TYPE::default(), 0u32, 4u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let error = unsafe { RegGetValueW(HKEY_CURRENT_USER, PRECISION_TOUCHPAD_KEY, &HSTRING::from(name), RRF_RT_ANY, Some(&mut kind), Some((&mut data as *mut u32).cast()), Some(&mut size)) };
    match error {
        ERROR_SUCCESS if kind == REG_DWORD && size == 4 => Read::Dword(data),
        ERROR_FILE_NOT_FOUND => Read::Missing,
        ERROR_SUCCESS => Read::Unusable("is not a number".into()),
        error => Read::Unusable(format!("cannot be read ({})", error_text(error))),
    }
}

fn write_or_delete(name: &str, value: Option<u32>) -> Result<(), String> {
    let name = HSTRING::from(name);
    let error = match value {
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        Some(value) => unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PRECISION_TOUCHPAD_KEY, &name, REG_DWORD.0, Some((&value as *const u32).cast()), 4) },
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        None => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, PRECISION_TOUCHPAD_KEY, &name) },
    };
    let deleting = value.is_none();
    match error {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if deleting => Ok(()),
        error => Err(error_text(error)),
    }
}

fn write_all(values: SavedValues) -> Vec<FailedWrite> {
    VALUES_OFF_AT
        .iter()
        .zip(values)
        .enumerate()
        .filter_map(|(index, ((name, _), value))| write_or_delete(name, value).err().map(|why| FailedWrite { index, name_and_why: format!("{name} ({why})") }))
        .collect()
}

fn names_of(failed: &[FailedWrite]) -> String {
    failed.iter().map(|failure| failure.name_and_why.as_str()).collect::<Vec<_>>().join(", ")
}

fn error_text(error: WIN32_ERROR) -> String {
    windows::core::Error::from(error.to_hresult()).message()
}

fn this_sign_ins_logon_time() -> Result<u64, String> {
    let (mut info, mut size) = (PWSTR::null(), 0u32);
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { WTSQuerySessionInformationW(Some(WTS_CURRENT_SERVER_HANDLE), WTS_CURRENT_SESSION, WTSSessionInfo, &mut info, &mut size) }.map_err(|error| error.message())?;
    let whole_info_written = size as usize >= size_of::<WTSINFOW>();
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let logon_time = if whole_info_written { unsafe { info.0.cast::<WTSINFOW>().read_unaligned() }.LogonTime } else { 0 };
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe { WTSFreeMemory(info.0.cast()) };
    u64::try_from(logon_time).ok().filter(|time| *time > 0).ok_or_else(|| "Windows gave none".into())
}

fn reads() -> [Read; 13] {
    VALUES_OFF_AT.map(|(name, _)| read_value(name))
}

pub fn windows_off() -> Result<(), String> {
    first_not_off(&reads())
}

fn first_not_off(reads: &[Read; 13]) -> Result<(), String> {
    for ((name, off_at), read) in VALUES_OFF_AT.iter().zip(reads) {
        match read {
            Read::Dword(value) if value == off_at => {}
            Read::Dword(_) => return Err(format!("{name} is on")),
            Read::Missing => return Err(format!("{name} is missing (Windows may have renamed it)")),
            Read::Unusable(why) => return Err(format!("{name} {why}")),
        }
    }
    Ok(())
}

fn rows(reads: &[Read; 13]) -> [Row; 4] {
    ROWS.map(|(_, values)| {
        if values.iter().any(|&index| matches!(reads[index], Read::Unusable(_))) {
            Row::CantRead
        } else if values.iter().all(|&index| reads[index] == Read::Dword(VALUES_OFF_AT[index].1)) {
            Row::Nothing
        } else {
            Row::StillOn
        }
    })
}

fn rows_written(failed_indexes: &[usize]) -> [Wrote; 4] {
    ROWS.map(|(_, values)| match values.iter().filter(|index| failed_indexes.contains(index)).count() {
        0 => Wrote::All,
        failed if failed == values.len() => Wrote::NotOne,
        _ => Wrote::Part,
    })
}

fn values_to_save(reads: &[Read; 13]) -> Result<SavedValues, String> {
    let mut saved = [None; 13];
    for (((name, _), read), slot) in VALUES_OFF_AT.iter().zip(reads).zip(&mut saved) {
        *slot = match read {
            Read::Dword(value) if *value <= LARGEST_SAVED_VALUE => Some(*value),
            Read::Dword(value) => return Err(format!("{name} is {value:#x}, more than des-k saves")),
            Read::Missing => None,
            Read::Unusable(why) => return Err(format!("{name} {why}")),
        };
    }
    Ok(saved)
}

fn holds_exactly(reads: &[Read; 13], saved: &SavedValues) -> bool {
    reads.iter().zip(saved).all(|(read, saved)| match (read, saved) {
        (Read::Dword(value), Some(saved)) => value == saved,
        (Read::Missing, None) => true,
        _ => false,
    })
}

fn parse(text: &str) -> (TouchpadFile, Vec<String>) {
    let mut warn = vec![];
    let mut saved: [Option<Option<u32>>; 13] = [None; 13];
    let mut any_value_named = false;
    let mut written_back_at_logon = None;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let Some((key, value)) = line.split_once('=').map(|(key, value)| (key.trim(), value.trim())) else {
            warn.push(format!("skipped \"{line}\": not name=value"));
            continue;
        };
        if key == "restored" {
            match value.parse::<u64>() {
                Ok(time) if written_back_at_logon.is_none() => written_back_at_logon = Some(time),
                Ok(_) => warn.push(format!("skipped \"{line}\": restored twice")),
                Err(_) => warn.push(format!("skipped \"{line}\": not a number")),
            }
            continue;
        }
        let Some(index) = VALUES_OFF_AT.iter().position(|(name, _)| *name == key) else {
            warn.push(format!("skipped \"{line}\": not a gesture value des-k knows"));
            continue;
        };
        any_value_named = true;
        let read = if value == "absent" { Some(None) } else { value.parse::<u32>().ok().filter(|number| *number <= LARGEST_SAVED_VALUE).map(Some) };
        match (read, saved[index]) {
            (_, Some(_)) => warn.push(format!("skipped \"{line}\": {key} twice")),
            (Some(read), None) => saved[index] = Some(read),
            (None, None) => warn.push(format!("skipped \"{line}\": not absent or a number from 0 to {LARGEST_SAVED_VALUE}")),
        }
    }
    let saved = match saved.iter().all(Option::is_some) {
        true => Some(saved.map(Option::unwrap_or_default)),
        false if any_value_named => {
            warn.push("the saved gesture values are incomplete, so none are kept (des-k never writes back half of them)".into());
            None
        }
        false => None,
    };
    (TouchpadFile { saved, written_back_at_logon }, warn)
}

fn to_text(file: &TouchpadFile) -> String {
    let mut text = String::new();
    if let Some(saved) = &file.saved {
        for ((name, _), value) in VALUES_OFF_AT.iter().zip(saved) {
            match value {
                Some(value) => text += &format!("{name}={value}\n"),
                None => text += &format!("{name}=absent\n"),
            }
        }
    }
    if let Some(time) = file.written_back_at_logon {
        text += &format!("restored={time}\n");
    }
    text
}

fn touchpad_txt() -> PathBuf {
    crate::ws::store::data_dir().join("touchpad.txt")
}

fn load_unless_first_start() -> Option<TouchpadFile> {
    match std::fs::read_to_string(touchpad_txt()) {
        Ok(text) => {
            let (file, warn) = parse(&text);
            for line in warn {
                warn!("touchpad.txt: {line}");
            }
            Some(file)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            warn!("touchpad.txt: cannot read it ({error}), so no saved values");
            Some(TouchpadFile::default())
        }
    }
}

fn save_by_replacing(file: &TouchpadFile) -> bool {
    let temporary = crate::ws::store::data_dir().join("touchpad.tmp");
    match crate::ws::store::write_new(&temporary, &to_text(file)).and_then(|()| std::fs::rename(&temporary, touchpad_txt())) {
        Ok(()) => true,
        Err(error) => {
            warn!("touchpad.txt: cannot write it: {error}");
            false
        }
    }
}

pub fn start() {
    let _held = lock_touchpad_txt();
    let mut file = load_unless_first_start();
    if let Some(file) = &mut file {
        set_off_again_if_written_back_this_sign_in(file);
    }
    let windows_gestures = windows_off();
    if !crate::settings::get().touchpad_enabled && windows_gestures.is_ok() {
        warn!(
            "touchpad reading is off in settings.toml, but Windows' three and four finger gestures are set to Nothing, so they do nothing; set them back in Settings, Touchpad"
        );
    }
    let gestures = match &windows_gestures {
        Ok(()) => "Windows' gestures all off".to_string(),
        Err(why) => format!("Windows' gestures on ({why})"),
    };
    let saved = match &file {
        None => "no touchpad.txt yet (first start)",
        Some(TouchpadFile { saved: Some(_), .. }) => "your values saved",
        Some(_) => "no values saved",
    };
    info!("touchpad setup: {gestures}, {saved}");
}

fn set_off_again_unless_reading_is_off() {
    if !crate::settings::get().touchpad_enabled {
        return error!("Windows' gestures come back at your next sign in; until then three and four finger gestures do nothing");
    }
    warn!(
        "Quit wrote your Windows gestures back earlier in this sign in; setting them off again. If you changed them in Settings since, every gesture now acts twice; press Give gestures back."
    );
    let failed = write_all(VALUES_OFF_AT.map(|(_, off_at)| Some(off_at)));
    if !failed.is_empty() {
        warn!("touchpad setup: could not set {} off again", names_of(&failed));
    }
}

fn set_off_again_if_written_back_this_sign_in(file: &mut TouchpadFile) {
    let Some(written_back_at_logon) = file.written_back_at_logon.take() else { return };
    save_by_replacing(file);
    let Some(saved) = &file.saved else { return };
    match this_sign_ins_logon_time() {
        Ok(now) if now == written_back_at_logon && holds_exactly(&reads(), saved) => set_off_again_unless_reading_is_off(),
        Ok(_signed_in_since_or_changed_by_you) => {}
        Err(error) => warn!("touchpad setup: cannot read this sign in's logon time ({error}), so the earlier write back is left as it is"),
    }
}

pub fn write_back() {
    let _held = lock_touchpad_txt();
    let Some(mut file) = load_unless_first_start() else { return };
    let Some(saved) = file.saved else { return };
    if let Err(why) = windows_off() {
        info!("touchpad setup: nothing written back, Windows' gestures are not all off ({why})");
        return;
    }
    let logon_time = match this_sign_ins_logon_time() {
        Ok(time) => time,
        Err(error) => return error!("touchpad setup: nothing written back, cannot read this sign in's logon time ({error})"),
    };
    file.written_back_at_logon = Some(logon_time);
    if !save_by_replacing(&file) {
        return error!("touchpad setup: nothing written back, since touchpad.txt could not record it");
    }
    match write_all(saved).as_slice() {
        [] => info!("touchpad setup: wrote your Windows gesture values back; Windows uses them from your next sign in"),
        failed => error!("touchpad setup: could not write back {}", names_of(failed)),
    }
}

pub fn state() -> State {
    let reads = reads();
    let values_saved = TOUCHPAD_TXT.lock().map(|_| load_unless_first_start()).unwrap_or_default().is_some_and(|file| file.saved.is_some());
    State {
        touchpad_present: crate::touchpad::present(),
        reading_enabled: crate::settings::get().touchpad_enabled,
        rows: rows(&reads),
        windows_gestures_off: first_not_off(&reads).is_ok(),
        values_saved,
    }
}

pub fn open_settings() {
    crate::tray::open(Path::new(SETTINGS_PAGE));
}

fn save_your_values_the_first_time() {
    let _held = lock_touchpad_txt();
    let mut file = load_unless_first_start().unwrap_or_default();
    let reads = reads();
    if file.saved.is_none() && first_not_off(&reads).is_err() {
        match values_to_save(&reads) {
            Ok(values) => {
                file.saved = Some(values);
                info!("touchpad setup: your Windows gesture values saved");
            }
            Err(why) => warn!("touchpad setup: your Windows gesture values not saved, {why}"),
        }
    }
    save_by_replacing(&file);
}

pub fn use_gestures() {
    save_your_values_the_first_time();
    open_settings();
}

fn write_saved_values_back() -> Option<GaveBack> {
    let _held = lock_touchpad_txt();
    let mut file = load_unless_first_start().unwrap_or_default();
    let saved = file.saved?;
    let failed = write_all(saved);
    let wrote_per_row = rows_written(&failed.iter().map(|failure| failure.index).collect::<Vec<_>>());
    let forgot_saved_values = if failed.is_empty() {
        file.saved = None;
        file.written_back_at_logon = None;
        info!("touchpad setup: gave Windows its gestures back, from your next sign in");
        save_by_replacing(&file)
    } else {
        error!("touchpad setup: could not give back {}, your values stay saved", names_of(&failed));
        false
    };
    Some(GaveBack { wrote_per_row, forgot_saved_values })
}

pub fn give_back() -> Option<GaveBack> {
    let gave_back = write_saved_values_back()?;
    open_settings();
    Some(gave_back)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_OFF: [u32; 13] = [0, 0, 0, 0, 0, 0, 0xffff, 0, 0, 0, 0, 0, 0];
    const THREE_FINGER_TAP_ENABLED: usize = 0;
    const CUSTOM_THREE_FINGER_TAP: usize = 1;
    const THREE_FINGER_UP: usize = 2;
    const THREE_FINGER_SLIDE_ENABLED: usize = 6;
    const FOUR_FINGER_TAP_ENABLED: usize = 7;
    const FOUR_FINGER_UP: usize = 9;
    const FOUR_FINGER_LEFT: usize = 11;
    const FOUR_FINGER_RIGHT: usize = 12;

    fn off_reads() -> [Read; 13] {
        ALL_OFF.map(Read::Dword)
    }

    #[test]
    fn only_all_thirteen_off_is_off_or_one_gesture_would_do_two_things() {
        assert_eq!(first_not_off(&off_reads()), Ok(()));
        let mut reads = off_reads();
        reads[FOUR_FINGER_LEFT] = Read::Dword(0xffff);
        assert_eq!(first_not_off(&reads), Err("FourFingerLeft is on".into()));
        let mut slide_at_zero_is_on = off_reads();
        slide_at_zero_is_on[THREE_FINGER_SLIDE_ENABLED] = Read::Dword(0);
        assert!(first_not_off(&slide_at_zero_is_on).is_err());
    }

    #[test]
    fn a_missing_or_unreadable_value_is_not_off_since_absent_is_windows_default_and_that_is_on() {
        let mut reads = off_reads();
        reads[THREE_FINGER_TAP_ENABLED] = Read::Missing;
        assert_eq!(first_not_off(&reads), Err("ThreeFingerTapEnabled is missing (Windows may have renamed it)".into()));
        let mut reads = off_reads();
        reads[FOUR_FINGER_RIGHT] = Read::Unusable("is not a number".into());
        assert_eq!(first_not_off(&reads), Err("FourFingerRight is not a number".into()));
    }

    #[test]
    fn saved_values_round_trip_through_the_file_so_give_back_writes_exactly_what_use_saved() {
        let saved = [None, None, None, None, None, None, None, None, None, Some(2), Some(3), Some(0xffff), Some(0xffff)];
        let file = TouchpadFile { saved: Some(saved), written_back_at_logon: Some(133_000_000_000_000_000) };
        assert_eq!(parse(&to_text(&file)), (file, vec![]));
        assert_eq!(parse(""), (TouchpadFile::default(), vec![]));
    }

    #[test]
    fn one_bad_or_missing_saved_line_drops_them_all_so_half_your_settings_are_never_written_back() {
        let full = to_text(&TouchpadFile { saved: Some([Some(1); 13]), written_back_at_logon: None });
        for bad in ["FourFingerUp=1\n", "FourFingerUp=65536\n", "FourFingerUp=-1\n", "FourFingerUp=on\n"] {
            let text = full.replace("FourFingerUp=1\n", if bad == "FourFingerUp=1\n" { "" } else { bad });
            let (file, warn) = parse(&text);
            assert_eq!(file.saved, None, "{bad}");
            assert!(warn.last().unwrap().contains("none are kept"), "{bad}");
        }
    }

    #[test]
    fn only_the_values_quit_wrote_count_as_unchanged_so_a_change_you_made_in_settings_is_left_alone() {
        let saved = [None, None, None, None, None, None, None, None, None, Some(2), Some(3), Some(0xffff), Some(0xffff)];
        let mut reads = saved.map(|value| value.map_or(Read::Missing, Read::Dword));
        assert!(holds_exactly(&reads, &saved));
        reads[THREE_FINGER_TAP_ENABLED] = Read::Dword(0);
        assert!(!holds_exactly(&reads, &saved));
        let mut reads = saved.map(|value| value.map_or(Read::Missing, Read::Dword));
        reads[FOUR_FINGER_UP] = Read::Missing;
        assert!(!holds_exactly(&reads, &saved));
        reads[FOUR_FINGER_UP] = Read::Unusable("cannot be read (denied)".into());
        assert!(!holds_exactly(&reads, &saved));
    }

    #[test]
    fn unknown_names_and_bad_lines_are_skipped_so_a_planted_line_never_reaches_the_registry() {
        let mut text = to_text(&TouchpadFile { saved: Some([None; 13]), written_back_at_logon: None });
        text += "Shell=cmd.exe\nnonsense\nrestored=soon\n";
        let (file, warn) = parse(&text);
        assert_eq!(file.saved, Some([None; 13]));
        assert_eq!(file.written_back_at_logon, None);
        assert_eq!(warn.len(), 3);
    }

    #[test]
    fn every_value_is_in_exactly_one_row_so_no_row_reads_nothing_while_windows_still_runs_its_gesture() {
        let mut seen = [0; 13];
        for (_, values) in ROWS {
            for &index in values {
                seen[index] += 1;
            }
        }
        assert_eq!(seen, [1; 13]);
    }

    #[test]
    fn a_row_is_nothing_only_when_all_its_values_read_off_so_an_unreadable_one_never_looks_like_nothing() {
        assert_eq!(rows(&off_reads()), [Row::Nothing; 4]);
        let mut reads = off_reads();
        reads[THREE_FINGER_SLIDE_ENABLED] = Read::Dword(0);
        reads[FOUR_FINGER_TAP_ENABLED] = Read::Missing;
        reads[FOUR_FINGER_RIGHT] = Read::Unusable("cannot be read (denied)".into());
        assert_eq!(rows(&reads), [Row::StillOn, Row::Nothing, Row::CantRead, Row::StillOn]);
        reads[FOUR_FINGER_UP] = Read::Dword(2);
        let four_finger_swipes_with_one_on_and_one_unreadable = rows(&reads)[2];
        assert_eq!(four_finger_swipes_with_one_on_and_one_unreadable, Row::CantRead);
    }

    #[test]
    fn written_rows_follow_the_failed_values_so_you_see_which_gestures_come_back_at_sign_in() {
        assert_eq!(rows_written(&[]), [Wrote::All; 4]);
        assert_eq!(rows_written(&[THREE_FINGER_UP, THREE_FINGER_TAP_ENABLED, CUSTOM_THREE_FINGER_TAP]), [Wrote::Part, Wrote::NotOne, Wrote::All, Wrote::All]);
        let every: Vec<usize> = (0..13).collect();
        assert_eq!(rows_written(&every), [Wrote::NotOne; 4]);
        assert!(!GaveBack { wrote_per_row: [Wrote::All; 4], forgot_saved_values: false }.some_write_failed());
        assert!(GaveBack { wrote_per_row: [Wrote::All, Wrote::Part, Wrote::All, Wrote::All], forgot_saved_values: false }.some_write_failed());
    }

    #[test]
    fn a_value_des_k_cannot_write_back_as_it_was_stops_the_save() {
        let mut reads = off_reads();
        reads[THREE_FINGER_TAP_ENABLED] = Read::Missing;
        assert_eq!(values_to_save(&reads).unwrap()[THREE_FINGER_TAP_ENABLED], None);
        reads[CUSTOM_THREE_FINGER_TAP] = Read::Dword(0x1_0000);
        assert!(values_to_save(&reads).is_err());
        let mut reads = off_reads();
        reads[THREE_FINGER_UP] = Read::Unusable("cannot be read (denied)".into());
        assert!(values_to_save(&reads).is_err());
    }
}
