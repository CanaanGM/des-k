use windows::Win32::{
    Devices::{DeviceAndDriverInstallation::*, Display::GUID_DEVINTERFACE_MONITOR},
    Foundation::{CloseHandle, HANDLE, HWND, LUID},
    Security::{
        Authentication::Identity::{LsaFreeReturnBuffer, LsaGetLogonSessionData, SECURITY_LOGON_SESSION_DATA},
        GetTokenInformation, TOKEN_QUERY, TOKEN_STATISTICS, TokenStatistics,
    },
    Storage::EnhancedStorage::PKEY_AppUserModel_ID,
    System::{
        Com::{CoTaskMemFree, StructuredStorage::{PropVariantClear, PropVariantToStringAlloc}},
        Registry::{KEY_READ, RegCloseKey, RegQueryValueExW},
        Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::ws::Spot;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Fp {
    pub app: String,
    pub class: String,
    pub title: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub screen_id: String,
    pub ws: Option<usize>,
    pub pin: bool,
    pub away: bool,
    pub spot: Option<Spot>,
    pub fp: Fp,
}

#[derive(PartialEq, Debug)]
pub enum Pick {
    Take(usize),
    Unclear,
    NoMatch,
}

pub fn clean(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

pub fn app(window: HWND, pid: u32) -> String {
    let Some(exe) = exe_path(pid) else { return String::new() };
    let exe = program(&clean(&exe));
    if exe == "applicationframehost.exe" {
        return app_id(window).unwrap_or(exe);
    }
    exe
}

pub fn program(app: &str) -> String {
    app.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

pub fn exe_path(pid: u32) -> Option<String> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length) }.is_ok();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe {
        let _ = CloseHandle(process);
    }
    read.then(|| String::from_utf16_lossy(&path[..length as usize]))
}

pub fn app_id(window: HWND) -> Option<String> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#com
    let mut value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let text = unsafe { PropVariantToStringAlloc(&value) }.ok();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let _ = unsafe { PropVariantClear(&mut value) };
    let text = text?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let id = unsafe { text.to_string() }.ok();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe { CoTaskMemFree(Some(text.0 as _)) };
    id.filter(|id| !id.is_empty()).map(|id| clean(&id.to_lowercase()))
}

const FILETIME_STEPS_PER_SECOND: i64 = 10_000_000;
const SECONDS_FROM_1601_TO_1970: i64 = 11_644_473_600;

pub fn logon() -> Option<(u64, i64)> {
    let session = this_logon_session()?;
    let mut data: *mut SECURITY_LOGON_SESSION_DATA = std::ptr::null_mut();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    if unsafe { LsaGetLogonSessionData(&session, &mut data) }.is_err() || data.is_null() {
        return None;
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
    let logon_filetime = unsafe { (*data).LogonTime };
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let _ = unsafe { LsaFreeReturnBuffer(data as _) };
    let unix_seconds = logon_filetime / FILETIME_STEPS_PER_SECOND - SECONDS_FROM_1601_TO_1970;
    Some((((session.HighPart as u32 as u64) << 32) | session.LowPart as u64, unix_seconds))
}

fn this_logon_session() -> Option<LUID> {
    let mut token = HANDLE::default();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let mut statistics = TOKEN_STATISTICS::default();
    let mut length = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let read = unsafe { GetTokenInformation(token, TokenStatistics, Some(&mut statistics as *mut _ as _), size_of::<TOKEN_STATISTICS>() as u32, &mut length) }.is_ok();
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe {
        let _ = CloseHandle(token);
    }
    read.then_some(statistics.AuthenticationId)
}

const SHORTEST_TITLE_THAT_MAY_BE_CONTAINED: usize = 4;

pub fn pick(saved: &[Entry], pending: &[usize], fp: &Fp, pass: u8) -> Pick {
    if fp.app.is_empty() {
        return Pick::NoMatch;
    }
    let same_app_and_class = |entry: &Entry| entry.fp.app == fp.app && entry.fp.class == fp.class;
    let candidates: Vec<usize> = pending.iter().copied().filter(|&index| same_app_and_class(&saved[index])).collect();
    let Some(&first) = candidates.first() else { return Pick::NoMatch };

    let normalized = |title: &str| title.trim().to_lowercase();
    let wanted = normalized(&fp.title);
    let equal_titles: Vec<usize> = candidates.iter().copied().filter(|&index| normalized(&saved[index].fp.title) == wanted).collect();
    if pass == 1 {
        return match equal_titles.as_slice() {
            [index] => Pick::Take(*index),
            _ => Pick::Unclear,
        };
    }

    let mut places_of_the_whole_group = saved.iter().filter(|entry| same_app_and_class(entry)).map(|entry| (entry.pin, entry.ws.map(|workspace| (entry.screen_id.as_str(), workspace))));
    let first_place = places_of_the_whole_group.next().expect("candidates come from this group");
    if places_of_the_whole_group.all(|place| place == first_place) {
        return Pick::Take(first);
    }
    match equal_titles.as_slice() {
        [index] => return Pick::Take(*index),
        [_, _, ..] => return Pick::Unclear,
        [] => {}
    }
    let one_title_holds_the_other = |index: &usize| {
        let title = normalized(&saved[*index].fp.title);
        let (short, long) = if title.chars().count() < wanted.chars().count() { (&title, &wanted) } else { (&wanted, &title) };
        short.chars().count() >= SHORTEST_TITLE_THAT_MAY_BE_CONTAINED && long.contains(short.as_str())
    };
    match candidates.iter().filter(|index| one_title_holds_the_other(index)).collect::<Vec<_>>().as_slice() {
        [index] => Pick::Take(**index),
        _ => Pick::Unclear,
    }
}

pub fn edid_id(path: &str) -> Option<String> {
    let monitor = MonitorDev::open(path)?;
    monitor.edid().and_then(|edid| id_from_edid(&edid)).or_else(|| monitor.instance())
}

const TEXT_SERIAL_DESCRIPTOR_TAG: u8 = 0xFF;

fn id_from_edid(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 {
        return None;
    }
    let maker_bits = u16::from_be_bytes([edid[8], edid[9]]);
    let letter = |five_bits: u16| char::from(b'@' + (five_bits & 0x1F) as u8);
    let maker: String = [letter(maker_bits >> 10), letter(maker_bits >> 5), letter(maker_bits)].into_iter().collect();
    let product = u16::from_le_bytes([edid[10], edid[11]]);
    let label_serial = (0..4)
        .map(|place| &edid[54 + place * 18..72 + place * 18])
        .find(|descriptor| descriptor[..3] == [0, 0, 0] && descriptor[3] == TEXT_SERIAL_DESCRIPTOR_TAG)
        .map(|descriptor| descriptor[5..].iter().take_while(|&&byte| byte != 0x0A).map(|&byte| byte as char).collect::<String>().trim().to_string())
        .filter(|serial| !serial.is_empty());
    let number_serial = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    Some(match label_serial.or((number_serial != 0).then(|| number_serial.to_string())) {
        Some(serial) => format!("{maker}-{product:04X}-{serial}"),
        None => format!("{maker}-{product:04X}"),
    })
}

struct MonitorDev {
    set: HDEVINFO,
    data: SP_DEVINFO_DATA,
}

impl Drop for MonitorDev {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.set);
        }
    }
}

impl MonitorDev {
    fn open(path: &str) -> Option<Self> {
        let present_monitors = DIGCF_PRESENT | DIGCF_DEVICEINTERFACE;
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        let set = unsafe { SetupDiGetClassDevsW(Some(&GUID_DEVINTERFACE_MONITOR), PCWSTR::null(), None, present_monitors) }.ok()?;
        let mut monitor = MonitorDev { set, data: SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() } };
        let mut interface = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { SetupDiOpenDeviceInterfaceW(set, &HSTRING::from(path), 0, Some(&mut interface)) }.ok()?;
        let mut needed = 0u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let _ = unsafe { SetupDiGetDeviceInterfaceDetailW(set, &interface, None, 0, Some(&mut needed), None) };
        let mut aligned_buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
        let detail = aligned_buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        unsafe { (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { SetupDiGetDeviceInterfaceDetailW(set, &interface, Some(detail), needed, None, Some(&mut monitor.data)) }.ok()?;
        Some(monitor)
    }

    fn edid(&self) -> Option<Vec<u8>> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        let key = unsafe { SetupDiOpenDevRegKey(self.set, &self.data, DICS_FLAG_GLOBAL.0, 0, DIREG_DEV, KEY_READ.0) }.ok()?;
        let mut edid = vec![0u8; 512];
        let mut length = edid.len() as u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let read = unsafe { RegQueryValueExW(key, w!("EDID"), None, None, Some(edid.as_mut_ptr()), Some(&mut length)) };
        // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
        let _ = unsafe { RegCloseKey(key) };
        read.ok().ok()?;
        edid.truncate(length as usize);
        Some(edid)
    }

    fn instance(&self) -> Option<String> {
        let mut id = [0u16; 512];
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { SetupDiGetDeviceInstanceIdW(self.set, &self.data, Some(&mut id), None) }.ok()?;
        let length = id.iter().position(|&unit| unit == 0).unwrap_or(id.len());
        Some(String::from_utf16_lossy(&id[..length]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(app: &str, class: &str, title: &str) -> Fp {
        Fp { app: app.into(), class: class.into(), title: title.into() }
    }
    fn hidden(screen_id: &str, workspace: usize, fingerprint: Fp) -> Entry {
        Entry { screen_id: screen_id.into(), ws: Some(workspace), pin: false, away: false, spot: None, fp: fingerprint }
    }
    fn visible(fingerprint: Fp) -> Entry {
        Entry { screen_id: "DISPLAY1".into(), ws: None, pin: false, away: false, spot: None, fp: fingerprint }
    }
    const EDGE: &str = r"c:\edge\msedge.exe";
    const WIN: &str = "Chrome_WidgetWin_1";

    #[test]
    fn a_program_is_kept_by_its_file_name_so_no_user_name_shows_and_an_update_keeps_the_name() {
        let before = program(r"C:\Users\x\AppData\Local\slack\app-4.41.97\slack.exe");
        assert_eq!(before, "slack.exe");
        assert_eq!(program(r"c:\users\x\appdata\local\slack\app-4.42.0\slack.exe"), before);
        assert_eq!(program("microsoft.windowsterminal_8wekyb3d8bbwe!app"), "microsoft.windowsterminal_8wekyb3d8bbwe!app");
        assert_eq!(program("code.exe"), "code.exe");
    }

    #[test]
    fn a_single_entry_group_matches_any_title_since_titles_change_across_a_reboot() {
        let saved = [hidden("DISPLAY1", 2, fp(EDGE, WIN, "Inbox - Outlook"))];
        assert_eq!(pick(&saved, &[0], &fp(EDGE, WIN, "New tab"), 2), Pick::Take(0));
    }

    #[test]
    fn a_visible_plus_hidden_group_never_matches_on_rule_2_since_the_used_visible_one_still_counts() {
        let saved = [visible(fp(EDGE, WIN, "Docs")), hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mail"))];
        assert_eq!(pick(&saved, &[1], &fp(EDGE, WIN, "Something else"), 2), Pick::Unclear);
    }

    #[test]
    fn a_pinned_plus_visible_group_never_matches_on_rule_2_so_the_wrong_window_is_never_pinned() {
        let pinned = Entry { pin: true, ..visible(fp(EDGE, WIN, "Music")) };
        let saved = [pinned, visible(fp(EDGE, WIN, "Docs"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "New tab"), 2), Pick::Unclear);
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "music"), 2), Pick::Take(0));
    }

    #[test]
    fn an_equal_title_wins() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mail")), hidden("DISPLAY1", 3, fp(EDGE, WIN, "Docs"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, " docs "), 2), Pick::Take(1));
    }

    #[test]
    fn two_equal_titles_are_unclear_since_a_guess_would_put_one_on_the_wrong_workspace() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mail")), hidden("DISPLAY1", 3, fp(EDGE, WIN, "Mail"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "Mail"), 2), Pick::Unclear);
    }

    #[test]
    fn containment_wins_since_apps_add_or_drop_a_suffix_across_a_restart() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mail")), hidden("DISPLAY1", 3, fp(EDGE, WIN, "Project docs"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "Project docs - Edge"), 2), Pick::Take(1));
    }

    #[test]
    fn containment_under_4_characters_does_not_count_since_it_fits_inside_too_many_titles() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mai")), hidden("DISPLAY1", 3, fp(EDGE, WIN, "Docs"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "Mail inbox"), 2), Pick::Unclear);
    }

    #[test]
    fn two_containment_hits_are_unclear() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Report draft")), hidden("DISPLAY1", 3, fp(EDGE, WIN, "Report final"))];
        assert_eq!(pick(&saved, &[0, 1], &fp(EDGE, WIN, "Report"), 2), Pick::Unclear);
    }

    #[test]
    fn a_different_class_never_matches_since_it_is_another_kind_of_window() {
        let saved = [hidden("DISPLAY1", 1, fp(EDGE, WIN, "Mail"))];
        assert_eq!(pick(&saved, &[0], &fp(EDGE, "Other", "Mail"), 2), Pick::NoMatch);
    }

    #[test]
    fn pass_1_never_takes_a_title_less_match_so_a_guess_cannot_steal_another_windows_entry() {
        let saved = [hidden("DISPLAY1", 2, fp(EDGE, WIN, "Inbox"))];
        assert_eq!(pick(&saved, &[0], &fp(EDGE, WIN, "New tab"), 1), Pick::Unclear);
        assert_eq!(pick(&saved, &[0], &fp(EDGE, WIN, "inbox"), 1), Pick::Take(0));
    }

    #[test]
    fn an_empty_app_never_matches_since_class_and_title_alone_are_a_guess() {
        let saved = [hidden("DISPLAY1", 2, fp("", WIN, "Inbox"))];
        assert_eq!(pick(&saved, &[0], &fp("", WIN, "Inbox"), 2), Pick::NoMatch);
    }

    fn edid(maker: [u8; 2], product: [u8; 2], number: u32, label_serial: Option<&str>) -> Vec<u8> {
        let mut edid = vec![0u8; 128];
        edid[8..10].copy_from_slice(&maker);
        edid[10..12].copy_from_slice(&product);
        edid[12..16].copy_from_slice(&number.to_le_bytes());
        if let Some(serial) = label_serial {
            edid[72..77].copy_from_slice(&[0, 0, 0, 0xFF, 0]);
            let mut descriptor_text = serial.as_bytes().to_vec();
            descriptor_text.push(0x0A);
            descriptor_text.resize(13, b' ');
            edid[77..90].copy_from_slice(&descriptor_text);
        }
        edid
    }
    const DELL_MAKER_CODE: [u8; 2] = [0x10, 0xAC];

    #[test]
    fn a_text_serial_names_the_monitor_so_two_of_one_model_get_their_own_ids() {
        assert_eq!(id_from_edid(&edid(DELL_MAKER_CODE, [0x23, 0x41], 12345, Some("ABC123"))).as_deref(), Some("DEL-4123-ABC123"));
    }

    #[test]
    fn the_number_serves_when_there_is_no_text_serial() {
        assert_eq!(id_from_edid(&edid(DELL_MAKER_CODE, [0x23, 0x41], 808464432, None)).as_deref(), Some("DEL-4123-808464432"));
    }

    #[test]
    fn no_serial_gives_maker_and_product_only() {
        assert_eq!(id_from_edid(&edid(DELL_MAKER_CODE, [0x23, 0x41], 0, None)).as_deref(), Some("DEL-4123"));
    }

    #[test]
    fn a_short_edid_gives_no_id_so_the_instance_id_serves_rather_than_zeros() {
        assert_eq!(id_from_edid(&[0u8; 64]), None);
    }
}
