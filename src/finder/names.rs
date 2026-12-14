use super::*;

const US_ENGLISH_UNICODE: (u16, u16) = (0x0409, 0x04B0);

thread_local! {
    static ICON_OF_WINDOW: RefCell<HashMap<isize, HICON>> = RefCell::default();
    static APP_NAME_OF_EXE: RefCell<HashMap<String, Option<String>>> = RefCell::default();
}

fn stem(exe: &str) -> String {
    Path::new(exe).file_stem().map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

pub(crate) fn program(window: HWND) -> String {
    let (name, store_app_frame) = app(window);
    name.unwrap_or_else(|| if store_app_frame { ws::views::title(window) } else { String::new() })
}

pub(crate) fn app_name(window: HWND) -> Option<String> {
    app(window).0.filter(|name| !name.trim().is_empty())
}

fn exe_of(window: HWND) -> Option<(String, u32)> {
    let mut pid = 0;
    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    restore::exe_path(pid).map(|path| (path, pid))
}

fn app(window: HWND) -> (Option<String>, bool) {
    let Some((path, _)) = exe_of(window) else { return (None, false) };
    if stem(&path).eq_ignore_ascii_case("ApplicationFrameHost") {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let hosted_app_while_running = unsafe { FindWindowExW(Some(window), None, w!("Windows.UI.Core.CoreWindow"), None) }.ok().and_then(exe_of);
        return (hosted_app_while_running.and_then(|(path, pid)| read_once(&path, || package_name(pid))), true);
    }
    (read_once(&path, || Some(file_description(&path).unwrap_or_else(|| stem(&path)))), false)
}

fn read_once(exe: &str, find: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Some(name) = APP_NAME_OF_EXE.with_borrow(|names| names.get(exe).cloned()) {
        return name;
    }
    let name = find();
    APP_NAME_OF_EXE.with_borrow_mut(|names| names.insert(exe.to_string(), name.clone()));
    name
}

fn file_description(exe: &str) -> Option<String> {
    let path = HSTRING::from(exe);
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let size = unsafe { GetFileVersionInfoSizeW(&path, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    unsafe { GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let query = |sub: &str| {
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        unsafe { VerQueryValueW(data.as_ptr().cast(), &HSTRING::from(sub), &mut at, &mut len) }.as_bool().then_some((at as *const u16, len as usize))
    };
    let mut languages: Vec<(u16, u16)> = match query(r"\VarFileInfo\Translation") {
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        Some((at, bytes)) => unsafe { std::slice::from_raw_parts(at, bytes / 2) }.as_chunks::<2>().0.iter().map(|pair| (pair[0], pair[1])).collect(),
        None => vec![],
    };
    languages.push(US_ENGLISH_UNICODE);
    languages.into_iter().find_map(|(language, code_page)| {
        let (at, chars) = query(&format!(r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription"))?;
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(at, chars) });
        let text = without_exe(text.trim_end_matches('\0').trim());
        (!text.is_empty()).then(|| text.to_string())
    })
}

fn without_exe(name: &str) -> &str {
    match name.len().checked_sub(4).and_then(|i| name.get(i..).map(|end| (i, end))) {
        Some((i, end)) if end.eq_ignore_ascii_case(".exe") => &name[..i],
        _ => name,
    }
}

fn package_name(pid: u32) -> Option<String> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let result = unsafe { GetPackageFullName(process, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    let _ = unsafe { CloseHandle(process) };
    if result != ERROR_SUCCESS {
        return None;
    }
    display_name(&String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)]))
}

pub(crate) fn store_name(app_id: &str) -> Option<String> {
    let (family, _) = app_id.split_once('!')?;
    read_once(app_id, || {
        let family = HSTRING::from(family);
        let (mut count, mut len) = (0u32, 0u32);
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let _sizes_only = unsafe { FindPackagesByPackageFamily(&family, PACKAGE_FILTER_HEAD, &mut count, None, &mut len, None, None) };
        if count == 0 {
            return None;
        }
        let mut names = vec![PWSTR::null(); count as usize];
        let mut buf = vec![0u16; len as usize];
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let result = unsafe { FindPackagesByPackageFamily(&family, PACKAGE_FILTER_HEAD, &mut count, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(buf.as_mut_ptr())), None) };
        if result != ERROR_SUCCESS {
            return None;
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#raw-pointers
        let full = unsafe { names.first()?.to_string() }.ok()?;
        display_name(&full)
    })
}

fn display_name(full: &str) -> Option<String> {
    let user_des_k_runs_as = HSTRING::new();
    let name = PackageManager::new().and_then(|manager| manager.FindPackageByUserSecurityIdPackageFullName(&user_des_k_runs_as, &HSTRING::from(full))).and_then(|package| package.DisplayName());
    match name {
        Ok(name) if !name.is_empty() => Some(name.to_string()),
        Ok(_) => None,
        Err(e) => {
            warn!("finder: no name for the package {full}: {e}");
            None
        }
    }
}

pub(crate) fn icon(window: HWND) -> HICON {
    if let Some(icon) = ICON_OF_WINDOW.with_borrow(|icons| icons.get(&(window.0 as isize)).copied()) {
        return icon;
    }
    let icon = ask_icon(window);
    ICON_OF_WINDOW.with_borrow_mut(|icons| {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        icons.retain(|&known, _| unsafe { IsWindow(Some(HWND(known as *mut _))) }.as_bool());
        icons.insert(window.0 as isize, icon);
    });
    icon
}

fn ask_icon(window: HWND) -> HICON {
    for kind in [ICON_SMALL2, ICON_SMALL, ICON_BIG] {
        let mut out = 0usize;
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let answered = unsafe { SendMessageTimeoutW(window, WM_GETICON, WPARAM(kind as usize), LPARAM(0), SMTO_ABORTIFHUNG, FROZEN_APP_ICON_WAIT_MS, Some(&mut out)) };
        if answered.0 == 0 {
            break;
        }
        if out != 0 {
            return HICON(out as *mut _);
        }
    }
    for index in [GCLP_HICONSM, GCLP_HICON] {
        // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles
        let class_icon = unsafe { GetClassLongPtrW(window, index) };
        if class_icon != 0 {
            return HICON(class_icon as *mut _);
        }
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
}

#[cfg(test)]
mod tests;
