use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Networking::WinHttp::*,
    UI::WindowsAndMessaging::{PostMessageW, WM_APP},
};
use windows::core::{HSTRING, PCWSTR, w};

pub const WM_UPDATE: u32 = WM_APP + 13;

pub(crate) const HOST: PCWSTR = w!("github.com");
const LATEST_RELEASE_PATH: PCWSTR = w!("/CanaanGM/des-k/releases/latest");
const RELEASES_PAGE_WHEN_NONE_IS_PUBLISHED: &str = "https://github.com/CanaanGM/des-k/releases";
const TAG_PAGE_BEFORE_THE_VERSION: &str = "https://github.com/CanaanGM/des-k/releases/tag/";
pub(crate) const TIMEOUT_MS: i32 = 10_000;

pub(crate) static CHECK_OR_INSTALL_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    NoConnection,
    Timeout,
    Certificate,
    ProxyLogin,
    Status(u16),
    NoRelease,
    Moved,
    BadTag,
    OurVersion,
    Crashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Newer(Version),
    UpToDate(Version),
    Failed(Fail),
}

impl Fail {
    pub fn balloon_words(self) -> String {
        self.reason() + " des-k carries on as before."
    }

    pub fn reason(self) -> String {
        match self {
            Fail::NoConnection => "No connection to GitHub.".to_string(),
            Fail::Timeout => "GitHub did not answer in time.".to_string(),
            Fail::Certificate => "The secure connection to GitHub failed.".to_string(),
            Fail::ProxyLogin => "Your proxy asks for a login.".to_string(),
            Fail::Status(n) => format!("GitHub answered with HTTP {n}."),
            Fail::NoRelease => "No des-k release is published yet.".to_string(),
            Fail::Moved => "The des-k page on GitHub has moved.".to_string(),
            Fail::BadTag => "The newest release has an unexpected name (the log has it).".to_string(),
            Fail::OurVersion => "This des-k's own version could not be read.".to_string(),
            Fail::Crashed => "The check stopped with an error (the log has it).".to_string(),
        }
    }

    pub(crate) fn code_and_status(self) -> (usize, u16) {
        match self {
            Fail::NoConnection => (0, 0),
            Fail::Timeout => (1, 0),
            Fail::Certificate => (2, 0),
            Fail::ProxyLogin => (3, 0),
            Fail::Status(n) => (4, n),
            Fail::NoRelease => (5, 0),
            Fail::Moved => (6, 0),
            Fail::BadTag => (7, 0),
            Fail::OurVersion => (8, 0),
            Fail::Crashed => (9, 0),
        }
    }

    pub(crate) fn from_code_and_status(code: usize, status: u16) -> Option<Fail> {
        Some(match code {
            0 => Fail::NoConnection,
            1 => Fail::Timeout,
            2 => Fail::Certificate,
            3 => Fail::ProxyLogin,
            4 => Fail::Status(status),
            5 => Fail::NoRelease,
            6 => Fail::Moved,
            7 => Fail::BadTag,
            8 => Fail::OurVersion,
            9 => Fail::Crashed,
            _ => return None,
        })
    }
}

pub fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse::<u16>().ok() } else { None });
    let version = Version(parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

pub fn parse_location(location: &str) -> Result<Version, Fail> {
    if location == RELEASES_PAGE_WHEN_NONE_IS_PUBLISHED {
        return Err(Fail::NoRelease);
    }
    let tag = location.strip_prefix(TAG_PAGE_BEFORE_THE_VERSION).ok_or(Fail::Moved)?;
    tag.strip_prefix('v').and_then(parse_version).ok_or(Fail::BadTag)
}

fn newest_from_redirect(status: u16, location: Option<&str>) -> Result<Version, Fail> {
    match (status, location) {
        (301 | 302, Some(location)) => parse_location(location),
        (407, _) => Err(Fail::ProxyLogin),
        (n, _) => Err(Fail::Status(n)),
    }
}

pub fn answer(newest: Version, ours: Version) -> Answer {
    if newest > ours { Answer::Newer(newest) } else { Answer::UpToDate(newest) }
}

pub fn ours() -> Option<Version> {
    parse_version(env!("CARGO_PKG_VERSION"))
}

pub fn release_page(version: Version) -> String {
    format!("{TAG_PAGE_BEFORE_THE_VERSION}v{version}")
}

const KIND_NEWER: usize = 0;
const KIND_UP_TO_DATE: usize = 1;
const KIND_FAILED: usize = 2;
const FAIL_CODE_SHIFT: usize = 8;
const MAJOR_SHIFT: usize = 16;
const MINOR_SHIFT: u32 = 16;

pub fn pack(answer: Answer) -> (WPARAM, LPARAM) {
    let with_version = |kind: usize, v: Version| (WPARAM(kind | (v.0 as usize) << MAJOR_SHIFT), LPARAM(((v.1 as u32) << MINOR_SHIFT | v.2 as u32) as isize));
    match answer {
        Answer::Newer(v) => with_version(KIND_NEWER, v),
        Answer::UpToDate(v) => with_version(KIND_UP_TO_DATE, v),
        Answer::Failed(f) => {
            let (code, status) = f.code_and_status();
            (WPARAM(KIND_FAILED | code << FAIL_CODE_SHIFT), LPARAM(status as isize))
        }
    }
}

pub fn unpack(wp: WPARAM, lp: LPARAM) -> Option<Answer> {
    let low = lp.0 as u32;
    let version = Version((wp.0 >> MAJOR_SHIFT) as u16, (low >> MINOR_SHIFT) as u16, low as u16);
    match wp.0 & 0xFF {
        KIND_NEWER => Some(Answer::Newer(version)),
        KIND_UP_TO_DATE => Some(Answer::UpToDate(version)),
        KIND_FAILED => Fail::from_code_and_status((wp.0 >> FAIL_CODE_SHIFT) & 0xFF, low as u16).map(Answer::Failed),
        _ => None,
    }
}

pub fn running() -> bool {
    CHECK_OR_INSTALL_RUNNING.load(Ordering::SeqCst)
}

pub fn check(tray: HWND) {
    if CHECK_OR_INSTALL_RUNNING.swap(true, Ordering::SeqCst) {
        warn!("update check: one is already running, this click is ignored");
        return;
    }
    info!("update check: asking GitHub for the newest des-k");
    let sendable_tray = tray.0 as isize;
    let spawned = std::thread::Builder::new().name("update".into()).spawn(move || {
        let mut guard = OneAnswerOnEveryExit { tray: sendable_tray, posted: false };
        guard.post(ask_github());
    });
    if let Err(e) = spawned {
        warn!("update check: thread not started: {e}");
        OneAnswerOnEveryExit { tray: sendable_tray, posted: false }.post(Answer::Failed(Fail::Crashed));
    }
}

struct OneAnswerOnEveryExit {
    tray: isize,
    posted: bool,
}

impl OneAnswerOnEveryExit {
    fn post(&mut self, answer: Answer) {
        self.posted = true;
        CHECK_OR_INSTALL_RUNNING.store(false, Ordering::SeqCst);
        let (wp, lp) = pack(answer);
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        if let Err(e) = unsafe { PostMessageW(Some(HWND(self.tray as *mut _)), WM_UPDATE, wp, lp) } {
            warn!("update check: answer not passed to the tray: {e}");
        }
    }
}

impl Drop for OneAnswerOnEveryExit {
    fn drop(&mut self) {
        if !self.posted {
            self.post(Answer::Failed(Fail::Crashed));
        }
    }
}

fn ask_github() -> Answer {
    let Some(ours) = ours() else {
        warn!("update check: this des-k's version {:?} is not X.Y.Z", env!("CARGO_PKG_VERSION"));
        return Answer::Failed(Fail::OurVersion);
    };
    let got = status_and_location_of_latest().and_then(|(status, location)| {
        info!("update check: GitHub answered HTTP {status}, Location {location:?}");
        newest_from_redirect(status, location.as_deref())
    });
    match got {
        Ok(newest) => {
            info!("update check: the newest des-k is {newest}, you have {ours}");
            answer(newest, ours)
        }
        Err(f) => {
            warn!("update check failed: {f:?}");
            Answer::Failed(f)
        }
    }
}

pub(crate) struct WinHttpHandle(pub(crate) *mut core::ffi::c_void);

impl WinHttpHandle {
    pub(crate) fn new(handle: *mut core::ffi::c_void, what: &str) -> Result<WinHttpHandle, Fail> {
        if handle.is_null() { Err(fail_from_winhttp(windows::core::Error::from_thread(), what)) } else { Ok(WinHttpHandle(handle)) }
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        unsafe { let _ = WinHttpCloseHandle(self.0); }
    }
}

pub(crate) fn fail_from_winhttp(e: windows::core::Error, what: &str) -> Fail {
    warn!("update check: {what} failed: {e}");
    let code = e.code().0 as u32 & 0xFFFF;
    match code {
        ERROR_WINHTTP_TIMEOUT => Fail::Timeout,
        ERROR_WINHTTP_SECURE_CERT_CN_INVALID
        | ERROR_WINHTTP_SECURE_CERT_DATE_INVALID
        | ERROR_WINHTTP_SECURE_CERT_REVOKED
        | ERROR_WINHTTP_SECURE_CERT_REV_FAILED
        | ERROR_WINHTTP_SECURE_CERT_WRONG_USAGE
        | ERROR_WINHTTP_SECURE_CHANNEL_ERROR
        | ERROR_WINHTTP_SECURE_FAILURE
        | ERROR_WINHTTP_SECURE_FAILURE_PROXY
        | ERROR_WINHTTP_SECURE_INVALID_CA
        | ERROR_WINHTTP_SECURE_INVALID_CERT => Fail::Certificate,
        _ => Fail::NoConnection,
    }
}

#[cfg(test)]
pub(crate) fn newest() -> Result<Version, Fail> {
    let (status, location) = status_and_location_of_latest()?;
    newest_from_redirect(status, location.as_deref())
}

struct LatestRequest {
    request: WinHttpHandle,
    _connection: WinHttpHandle,
    _session: WinHttpHandle,
}

fn open_latest_request_with_redirects_off() -> Result<LatestRequest, Fail> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        let agent = HSTRING::from(format!("des-k/{}", env!("CARGO_PKG_VERSION")));
        let session = WinHttpHandle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "opening WinHTTP")?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS).map_err(|e| fail_from_winhttp(e, "setting timeouts"))?;
        let connection = WinHttpHandle::new(WinHttpConnect(session.0, HOST, INTERNET_DEFAULT_HTTPS_PORT, 0), "connecting")?;
        let request = WinHttpHandle::new(
            WinHttpOpenRequest(connection.0, w!("GET"), LATEST_RELEASE_PATH, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE),
            "opening the request",
        )?;
        let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes();
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).map_err(|e| fail_from_winhttp(e, "turning redirects off"))?;
        Ok(LatestRequest { request, _connection: connection, _session: session })
    }
}

fn status_and_location_of_latest() -> Result<(u16, Option<String>), Fail> {
    let latest = open_latest_request_with_redirects_off()?;
    let request = &latest.request;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| fail_from_winhttp(e, "sending the request"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| fail_from_winhttp(e, "receiving the answer"))?;
    }
    let status = status_code(request).map_err(|e| fail_from_winhttp(e, "reading the status"))?;
    let status = u16::try_from(status).unwrap_or(u16::MAX);
    Ok((status, location_header(request)?))
}

pub(crate) fn status_code(request: &WinHttpHandle) -> windows::core::Result<u32> {
    let mut status = 0u32;
    let mut len = size_of::<u32>() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe { WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut len, std::ptr::null_mut()) }?;
    Ok(status)
}

fn location_header(request: &WinHttpHandle) -> Result<Option<String>, Fail> {
    let mut size_in_bytes = 0u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    let _ = unsafe { WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), None, &mut size_in_bytes, std::ptr::null_mut()) };
    if size_in_bytes == 0 {
        return Ok(None);
    }
    let mut buf = vec![0u16; (size_in_bytes as usize).div_ceil(2)];
    let mut len = (buf.len() * 2) as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe { WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(buf.as_mut_ptr().cast()), &mut len, std::ptr::null_mut()) }
        .map_err(|e| fail_from_winhttp(e, "reading Location"))?;
    buf.truncate(len as usize / 2);
    Ok(Some(String::from_utf16_lossy(&buf)))
}

#[cfg(test)]
#[allow(clippy::disallowed_macros)]
mod tests {
    use super::*;

    const T: &str = "https://github.com/CanaanGM/des-k/releases/tag/";

    #[test]
    fn location_names_only_this_repos_plain_tag_since_its_version_becomes_a_balloon_and_a_url_des_k_opens() {
        assert_eq!(parse_location(&format!("{T}v0.3.1")), Ok(Version(0, 3, 1)));
        assert_eq!(parse_location(&format!("{T}v10.0.65535")), Ok(Version(10, 0, 65535)));
        for bad in ["v0.3", "0.3.1", "v0.3.1-rc1", "v0.3.1/", "v0.3.1?x", "v65536.0.0", "v0..1", "v+1.0.0"] {
            assert_eq!(parse_location(&format!("{T}{bad}")), Err(Fail::BadTag), "{bad}");
        }
        assert_eq!(parse_location("https://github.com/CanaanGM/des-k/releases"), Err(Fail::NoRelease));
        assert_eq!(parse_location("https://github.com/someone/des-k/releases/tag/v1.0.0"), Err(Fail::Moved));
        assert_eq!(parse_location("https://GitHub.com/CanaanGM/des-k/releases/tag/v1.0.0"), Err(Fail::Moved));
        assert_eq!(parse_location("http://github.com/CanaanGM/des-k/releases/tag/v1.0.0"), Err(Fail::Moved));
    }

    #[test]
    fn only_a_redirect_with_location_gives_a_version_since_a_200_or_an_error_page_means_github_changed() {
        assert_eq!(newest_from_redirect(302, Some(&format!("{T}v1.2.3"))), Ok(Version(1, 2, 3)));
        assert_eq!(newest_from_redirect(301, Some(&format!("{T}v1.2.3"))), Ok(Version(1, 2, 3)));
        assert_eq!(newest_from_redirect(302, None), Err(Fail::Status(302)));
        assert_eq!(newest_from_redirect(200, Some(&format!("{T}v1.2.3"))), Err(Fail::Status(200)));
        assert_eq!(newest_from_redirect(407, None), Err(Fail::ProxyLogin));
        assert_eq!(newest_from_redirect(404, None), Err(Fail::Status(404)));
    }

    #[test]
    fn newer_compares_numbers_not_text_since_as_text_0_10_0_sorts_before_0_9_9() {
        assert_eq!(answer(Version(0, 10, 0), Version(0, 9, 9)), Answer::Newer(Version(0, 10, 0)));
        assert_eq!(answer(Version(0, 3, 0), Version(0, 3, 0)), Answer::UpToDate(Version(0, 3, 0)));
        assert_eq!(answer(Version(0, 2, 9), Version(0, 3, 0)), Answer::UpToDate(Version(0, 2, 9)));
    }

    #[test]
    fn every_answer_survives_the_message_since_it_crosses_threads_only_in_wparam_and_lparam() {
        let big = Version(65535, 65535, 65535);
        let mut all = vec![Answer::Newer(big), Answer::UpToDate(big), Answer::Newer(Version(0, 3, 1)), Answer::UpToDate(Version(0, 0, 0))];
        for f in [
            Fail::NoConnection,
            Fail::Timeout,
            Fail::Certificate,
            Fail::ProxyLogin,
            Fail::Status(407),
            Fail::Status(65535),
            Fail::NoRelease,
            Fail::Moved,
            Fail::BadTag,
            Fail::OurVersion,
            Fail::Crashed,
        ] {
            all.push(Answer::Failed(f));
        }
        for a in all {
            let (wp, lp) = pack(a);
            assert_eq!(unpack(wp, lp), Some(a));
        }
    }

    #[test]
    fn our_own_version_is_readable_or_every_check_would_answer_with_a_failure() {
        assert!(ours().is_some());
    }

    #[test]
    #[ignore]
    fn live_github_answers_with_a_tag() {
        let (status, location) = status_and_location_of_latest().expect("fetch");
        println!("HTTP {status}, Location {location:?}");
        let newest = newest_from_redirect(status, location.as_deref()).expect("a release tag");
        println!("newest {newest}, ours {:?} -> {:?}", ours(), answer(newest, ours().expect("ours")));
    }

    #[test]
    fn the_page_is_built_from_the_numbers_never_from_the_answers_text() {
        assert_eq!(release_page(Version(1, 20, 3)), "https://github.com/CanaanGM/des-k/releases/tag/v1.20.3");
    }
}
