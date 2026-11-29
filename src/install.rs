use crate::update::{self, Fail, Version, WinHttpHandle, fail_from_winhttp};
use minisign_verify::{PublicKey, Signature};
use std::convert::Infallible;
use std::ffi::OsString;
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HLOCAL, HWND, LPARAM, LocalFree, NTSTATUS, WPARAM},
    Networking::WinHttp::*,
    Security::{
        Authorization::ConvertSidToStringSidW,
        Cryptography::{BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData},
        GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    System::{
        Com::CoTaskMemFree,
        Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
        SystemInformation::GetSystemDirectoryW,
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
    UI::{
        Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
        WindowsAndMessaging::{PostMessageW, WM_APP},
    },
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub const WM_INSTALL: u32 = WM_APP + 15;

const _LPARAM_HOLDS_A_48_BIT_VERSION: () = assert!(size_of::<isize>() == 8, "des-k builds for x64 only");

const SUMS_MAX_BYTES: u64 = 64 * 1024;
const SIGNATURE_MAX_BYTES: u64 = 4 * 1024;
const SETUP_MAX_BYTES: u64 = 64 * 1024 * 1024;

const SIGNING_PUBLIC_KEYS: [(&str, &str); 2] = [
    ("main", "RWThunwqMhrF8Ty7LmKeLKoczPJyRjIQoPDPAYyEyLpGhgPnHDr8nBkJ"),
    ("backup", "RWTZ2ng2Y7g+OCJHvqDtAUchdqToYuz2sd4zArQdh/UCryBUNv+USVkz"),
];
const LEGACY_SIGNATURES_ALLOWED: bool = false;
const UPDATE_TASK: &str = "des-k update";
const TASK_XML_FILE: &str = "des-k-update.xml";
const SETUP_LOG: &str = "setup.log";
const SETUP_START_WAIT: Duration = Duration::from_secs(60);
const SETUP_GIVE_UP_AFTER: Duration = Duration::from_secs(10 * 60);
const SETUP_POLL: Duration = Duration::from_millis(500);
const REMOVE_TRIES_AFTER_THE_FIRST: u32 = 10;
const REMOVE_RETRY_EVERY: Duration = Duration::from_millis(200);
const SWEEP_EVERY: Duration = Duration::from_secs(1);
const SWEEP_GIVE_UP_AFTER: Duration = Duration::from_secs(120);
const DOWNLOAD_CHUNK_BYTES: usize = 64 * 1024;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Downloading(Version),
    Installing(Version),
}

static PHASE_KIND_AND_VERSION: AtomicU64 = AtomicU64::new(0);
static STARTUP_CLEANUP_RUNNING: AtomicBool = AtomicBool::new(false);
static REFUSED_THIS_RUN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallFail {
    Net(Fail),
    Missing,
    NoLine,
    TooBig,
    Mismatch,
    Folder,
    Task,
    SetupStopped,
    Slow,
    Crashed,
    Unsigned,
    BadSignature,
}

impl InstallFail {
    pub fn reason(self) -> String {
        match self {
            InstallFail::Net(f) => f.reason(),
            InstallFail::Missing => "This release has no setup or checksum file.".into(),
            InstallFail::NoLine => "The checksum file does not list the setup.".into(),
            InstallFail::TooBig => "The setup is larger than expected.".into(),
            InstallFail::Mismatch => "The download does not match its signed checksum, so des-k did not run it. Do not install it by hand.".into(),
            InstallFail::Folder => "The update folder could not be used.".into(),
            InstallFail::Task => "Windows did not start the setup.".into(),
            InstallFail::SetupStopped | InstallFail::Slow | InstallFail::Crashed => "The install stopped with an error (the log has it).".into(),
            InstallFail::Unsigned | InstallFail::BadSignature => "This release is not signed by des-k's publisher, so des-k did not run it. Do not install it by hand.".into(),
        }
    }

    pub fn failed_the_publishers_proof(self) -> bool {
        matches!(self, InstallFail::Unsigned | InstallFail::BadSignature | InstallFail::Mismatch)
    }

    fn code(self) -> usize {
        match self {
            InstallFail::Net(_) => 0,
            InstallFail::Missing => 1,
            InstallFail::NoLine => 2,
            InstallFail::TooBig => 3,
            InstallFail::Mismatch => 4,
            InstallFail::Folder => 5,
            InstallFail::Task => 6,
            InstallFail::SetupStopped => 7,
            InstallFail::Slow => 8,
            InstallFail::Crashed => 9,
            InstallFail::Unsigned => 10,
            InstallFail::BadSignature => 11,
        }
    }

    fn from_code_except_net(code: usize) -> Option<InstallFail> {
        Some(match code {
            1 => InstallFail::Missing,
            2 => InstallFail::NoLine,
            3 => InstallFail::TooBig,
            4 => InstallFail::Mismatch,
            5 => InstallFail::Folder,
            6 => InstallFail::Task,
            7 => InstallFail::SetupStopped,
            8 => InstallFail::Slow,
            9 => InstallFail::Crashed,
            10 => InstallFail::Unsigned,
            11 => InstallFail::BadSignature,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    Started,
    Failed(InstallFail),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Updated(Version),
    NotUpdated(Version),
    Nothing,
}

const KIND_SHIFT: u32 = 48;
const LOW_48_BITS: u64 = 0xFFFF_FFFF_FFFF;

fn version_to_48_bits(v: Version) -> u64 {
    (v.0 as u64) << 32 | (v.1 as u64) << 16 | v.2 as u64
}

fn version_from_48_bits(bits: u64) -> Version {
    Version((bits >> 32) as u16, (bits >> 16) as u16, bits as u16)
}

fn pack_phase(phase: Phase) -> u64 {
    match phase {
        Phase::Idle => 0,
        Phase::Downloading(v) => 1 << KIND_SHIFT | version_to_48_bits(v),
        Phase::Installing(v) => 2 << KIND_SHIFT | version_to_48_bits(v),
    }
}

fn unpack_phase(packed: u64) -> Phase {
    let v = version_from_48_bits(packed & LOW_48_BITS);
    match packed >> KIND_SHIFT {
        1 => Phase::Downloading(v),
        2 => Phase::Installing(v),
        _ => Phase::Idle,
    }
}

pub fn phase() -> Phase {
    unpack_phase(PHASE_KIND_AND_VERSION.load(Ordering::SeqCst))
}

fn set_phase(phase: Phase) {
    PHASE_KIND_AND_VERSION.store(pack_phase(phase), Ordering::SeqCst);
}

fn pack_refused(v: Version, f: InstallFail) -> u64 {
    let code_plus_one_so_zero_means_none = (f.code() as u64) + 1;
    code_plus_one_so_zero_means_none << KIND_SHIFT | version_to_48_bits(v)
}

fn unpack_refused(packed: u64) -> Option<(Version, InstallFail)> {
    let code_plus_one = (packed >> KIND_SHIFT) as usize;
    let f = InstallFail::from_code_except_net(code_plus_one.checked_sub(1)?)?;
    Some((version_from_48_bits(packed & LOW_48_BITS), f))
}

pub fn refused_this_run() -> Option<(Version, InstallFail)> {
    unpack_refused(REFUSED_THIS_RUN.load(Ordering::SeqCst))
}

const MSG_STARTED: usize = 0;
const MSG_FAILED: usize = 1;
const FAIL_CODE_SHIFT: usize = 8;
const NET_CODE_SHIFT: usize = 16;
const HTTP_STATUS_SHIFT: usize = 24;

pub fn pack(msg: Msg, v: Version) -> (WPARAM, LPARAM) {
    let wp = match msg {
        Msg::Started => MSG_STARTED,
        Msg::Failed(f) => {
            let (net, status) = if let InstallFail::Net(e) = f { e.code_and_status() } else { (0, 0) };
            MSG_FAILED | f.code() << FAIL_CODE_SHIFT | net << NET_CODE_SHIFT | (status as usize) << HTTP_STATUS_SHIFT
        }
    };
    (WPARAM(wp), LPARAM(version_to_48_bits(v) as isize))
}

pub fn unpack(wp: WPARAM, lp: LPARAM) -> Option<(Msg, Version)> {
    let v = version_from_48_bits(lp.0 as u64 & LOW_48_BITS);
    let f = match (wp.0 >> FAIL_CODE_SHIFT) & 0xFF {
        0 => InstallFail::Net(Fail::from_code_and_status((wp.0 >> NET_CODE_SHIFT) & 0xFF, (wp.0 >> HTTP_STATUS_SHIFT) as u16)?),
        code => InstallFail::from_code_except_net(code)?,
    };
    match wp.0 & 0xFF {
        MSG_STARTED => Some((Msg::Started, v)),
        MSG_FAILED => Some((Msg::Failed(f), v)),
        _ => None,
    }
}

fn setup_name(v: Version) -> String {
    format!("des-k-v{v}-setup.exe")
}

fn release_path(v: Version, file: &str) -> String {
    format!("/CanaanGM/des-k/releases/download/v{v}/{file}")
}

fn setup_version(name: &str) -> Option<Version> {
    name.strip_prefix("des-k-v")?.strip_suffix("-setup.exe").and_then(update::parse_version)
}

pub fn sums_line(text: &str, name: &str) -> Result<[u8; 32], InstallFail> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut found = None;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some((hex, rest)) = line.split_at_checked(64) else { continue };
        if rest.strip_prefix("  ") != Some(name) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        if found.is_some() {
            warn!("install: SHA256SUMS.txt names {name} twice");
            return Err(InstallFail::NoLine);
        }
        let mut hash = [0u8; 32];
        for (i, b) in hash.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| InstallFail::NoLine)?;
        }
        found = Some(hash);
    }
    found.ok_or_else(|| {
        warn!("install: SHA256SUMS.txt has no line for {name}");
        InstallFail::NoLine
    })
}

fn key_that_signed(sums: &[u8], signature: &[u8], v: Version) -> Result<&'static str, InstallFail> {
    key_among_that_signed(&SIGNING_PUBLIC_KEYS, sums, signature, v)
}

fn key_among_that_signed(keys: &[(&'static str, &str)], sums: &[u8], signature: &[u8], v: Version) -> Result<&'static str, InstallFail> {
    let bad = |why: String| {
        warn!("install: the signature of des-k {v}'s SHA256SUMS.txt is refused: {why}");
        InstallFail::BadSignature
    };
    let text = std::str::from_utf8(signature).map_err(|_| bad("it is not UTF-8".into()))?;
    let signature = Signature::decode(text).map_err(|e| bad(format!("it cannot be read: {e}")))?;
    let mut why = "signed by a key des-k does not have".to_string();
    for &(name, base64) in keys {
        match PublicKey::from_base64(base64).and_then(|k| k.verify(sums, &signature, LEGACY_SIGNATURES_ALLOWED)) {
            Ok(()) => {
                let want = format!("des-k {v}");
                let got = signature.trusted_comment();
                return if got == want { Ok(name) } else { Err(bad(format!("its signed comment is {got:?}, not {want:?}"))) };
            }
            Err(minisign_verify::Error::UnexpectedKeyId) => {}
            Err(e) => why = format!("the {name} key: {e}"),
        }
    }
    Err(bad(why))
}

fn signature_download_fail(f: InstallFail) -> InstallFail {
    match f {
        InstallFail::Missing => InstallFail::Unsigned,
        InstallFail::TooBig => InstallFail::BadSignature,
        f => f,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Sha256(BCRYPT_HASH_HANDLE);

fn ntstatus_ok(status: NTSTATUS, what: &str) -> Result<(), InstallFail> {
    if status.is_ok() {
        Ok(())
    } else {
        warn!("install: {what} failed: NTSTATUS {:#010x}", status.0);
        Err(InstallFail::Crashed)
    }
}

impl Sha256 {
    fn new() -> Result<Sha256, InstallFail> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        ntstatus_ok(unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) }, "starting SHA-256")?;
        Ok(Sha256(handle))
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), InstallFail> {
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        ntstatus_ok(unsafe { BCryptHashData(self.0, bytes, 0) }, "hashing")
    }

    fn finish(self) -> Result<[u8; 32], InstallFail> {
        let mut out = [0u8; 32];
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        ntstatus_ok(unsafe { BCryptFinishHash(self.0, &mut out, 0) }, "finishing SHA-256")?;
        Ok(out)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        unsafe { let _ = BCryptDestroyHash(self.0); }
    }
}

#[cfg(test)]
fn sha256(bytes: &[u8]) -> Result<[u8; 32], InstallFail> {
    let mut hash = Sha256::new()?;
    hash.add(bytes)?;
    hash.finish()
}

fn program_files() -> Option<PathBuf> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).inspect_err(|e| warn!("install: Program Files not found: {e}")).ok()?;
        let path = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0 as *const _));
        Some(path)
    }
}

fn update_dir() -> Option<PathBuf> {
    program_files().map(|p| p.join(r"des-k\update"))
}

pub fn setup_log() -> Option<PathBuf> {
    update_dir().map(|d| d.join(SETUP_LOG)).filter(|p| p.is_file())
}

pub fn can_install() -> bool {
    static ADMIN_AND_INSTALLED: OnceLock<bool> = OnceLock::new();
    *ADMIN_AND_INSTALLED.get_or_init(|| {
        let admin = crate::elevated().inspect_err(|e| warn!("install: cannot tell whether des-k runs as admin: {e}")).unwrap_or(false);
        let same = installed();
        if !(admin && same) {
            info!("install: this des-k (admin {admin}, installed copy {same}) is not the installed one, so updates open their page");
        }
        admin && same
    })
}

pub fn installed() -> bool {
    let (Some(pf), Ok(exe)) = (program_files(), std::env::current_exe()) else { return false };
    exe.to_string_lossy().to_lowercase() == pf.join(r"des-k\des-k.exe").to_string_lossy().to_lowercase()
}

fn schtasks_exe() -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        warn!("install: System32 not found: {}", windows::core::Error::from_thread());
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buf[..len])).join("schtasks.exe"))
}

fn schtasks(args: &[&std::ffi::OsStr]) -> bool {
    let Some(exe) = schtasks_exe() else { return false };
    match std::process::Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).output() {
        Ok(o) if o.status.success() => true,
        Ok(o) => {
            let say = String::from_utf8_lossy(&o.stderr);
            warn!("install: schtasks {:?} failed ({}): {}", args, o.status, say.trim());
            false
        }
        Err(e) => {
            warn!("install: schtasks did not run: {e}");
            false
        }
    }
}

fn log_task_status_and_last_result() {
    let Some(exe) = schtasks_exe() else { return };
    let Ok(o) = std::process::Command::new(exe).args(["/query", "/tn", UPDATE_TASK, "/v", "/fo", "list"]).creation_flags(CREATE_NO_WINDOW).output() else {
        return warn!("install: the task's state not read");
    };
    for line in String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("Status") || l.starts_with("Last R")) {
        warn!("install: task {UPDATE_TASK:?} {}", line.split_whitespace().collect::<Vec<_>>().join(" "));
    }
}

fn task_exists() -> bool {
    let Some(exe) = schtasks_exe() else { return false };
    std::process::Command::new(exe).args(["/query", "/tn", UPDATE_TASK]).creation_flags(CREATE_NO_WINDOW).output().is_ok_and(|o| o.status.success())
}

fn end_and_delete_task() -> bool {
    if !task_exists() {
        return true;
    }
    let _ = schtasks(&["/end".as_ref(), "/tn".as_ref(), UPDATE_TASK.as_ref()]);
    schtasks(&["/delete".as_ref(), "/tn".as_ref(), UPDATE_TASK.as_ref(), "/f".as_ref()])
}

fn remove_once_the_setup_lets_go(path: &Path) -> std::io::Result<()> {
    let mut tries = REMOVE_TRIES_AFTER_THE_FIRST;
    loop {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) if tries > 0 => {
                tries -= 1;
                std::thread::sleep(REMOVE_RETRY_EVERY);
            }
            r => return r,
        }
    }
}

fn delete_task_and_every_file_but_the_log(dir: &Path) -> Result<(), String> {
    let mut why = Vec::new();
    if !end_and_delete_task() {
        why.push(format!("the {UPDATE_TASK:?} task is still there"));
    }
    match std::fs::read_dir(dir) {
        Ok(entries) => {
            for e in entries.flatten() {
                let path = e.path();
                if e.file_name() == SETUP_LOG || !e.file_type().is_ok_and(|t| t.is_file()) {
                    continue;
                }
                if let Err(err) = remove_once_the_setup_lets_go(&path) {
                    why.push(format!("{} not deleted: {err}", path.display()));
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => why.push(format!("{} not read: {e}", dir.display())),
    }
    if why.is_empty() { Ok(()) } else { Err(why.join("; ")) }
}

fn is_a_folder_not_a_link(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

fn make_and_clear_update_folder(dir: &Path) -> Result<(), InstallFail> {
    if let Err(e) = std::fs::create_dir(dir)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        warn!("install: {} not created: {e}", dir.display());
        return Err(InstallFail::Folder);
    }
    if !is_a_folder_not_a_link(dir) {
        warn!("install: {} is a link or not a folder, refused", dir.display());
        return Err(InstallFail::Folder);
    }
    delete_task_and_every_file_but_the_log(dir).map_err(|why| {
        warn!("install: the last update's leftovers not cleared: {why}");
        InstallFail::Folder
    })
}

fn own_account_sid() -> Option<String> {
    let token_user = own_token_user()?;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        let user = &*(token_user.as_ptr() as *const TOKEN_USER);
        let mut text = PWSTR::null();
        if let Err(e) = ConvertSidToStringSidW(user.User.Sid, &mut text) {
            warn!("install: own account not turned into a SID string: {e}");
            return None;
        }
        let sid = String::from_utf16_lossy(text.as_wide());
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        Some(sid)
    }
}

fn own_token_user() -> Option<Vec<u64>> {
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        let mut token = HANDLE::default();
        if let Err(e) = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) {
            warn!("install: own token not opened: {e}");
            return None;
        }
        let mut len = 0;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut aligned_for_token_user = vec![0u64; (len as usize).div_ceil(8)];
        let read = GetTokenInformation(token, TokenUser, Some(aligned_for_token_user.as_mut_ptr().cast()), len, &mut len);
        let _ = CloseHandle(token);
        if let Err(e) = read {
            warn!("install: own account not read: {e}");
            return None;
        }
        Some(aligned_for_token_user)
    }
}

fn ascii_xml_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if c.is_ascii() => out.push(c),
            c => out.push_str(&format!("&#{};", c as u32)),
        }
    }
    out
}

pub fn task_xml(user: &str, setup: &Path, log: &Path, schtasks: &Path) -> String {
    let [user, setup, log, schtasks] = [user, &setup.to_string_lossy(), &log.to_string_lossy(), &schtasks.to_string_lossy()].map(ascii_xml_text);
    format!(
        concat!(
            r#"<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">"#,
            r#"<Principals><Principal id="Author"><UserId>{user}</UserId>"#,
            "<LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>",
            "<Settings><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><Priority>4</Priority></Settings>",
            r#"<Actions Context="Author">"#,
            r#"<Exec><Command>{setup}</Command><Arguments>/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /LOG="{log}"</Arguments></Exec>"#,
            "<Exec><Command>{schtasks}</Command><Arguments>/run /tn des-k</Arguments></Exec>",
            "</Actions></Task>"
        ),
        user = user,
        setup = setup,
        log = log,
        schtasks = schtasks
    )
}

fn outcome_of(setup_des_k_ran: Option<Version>, ours: Version) -> Outcome {
    match setup_des_k_ran {
        Some(v) if v == ours => Outcome::Updated(v),
        Some(v) if v > ours => Outcome::NotUpdated(v),
        _ => Outcome::Nothing,
    }
}

pub fn start(tray: HWND, v: Version) {
    if STARTUP_CLEANUP_RUNNING.load(Ordering::SeqCst) {
        warn!("install: the last update's files are still being cleared, this click is ignored");
        return;
    }
    if refused_this_run().is_some_and(|(refused, _)| refused == v) {
        warn!("install: des-k {v} was refused earlier in this run, this click is ignored");
        return;
    }
    if update::CHECK_OR_INSTALL_RUNNING.swap(true, Ordering::SeqCst) {
        warn!("install: a check or an install is already running, this click is ignored");
        return;
    }
    set_phase(Phase::Downloading(v));
    info!("install: started, des-k {v}");
    let sendable_tray = tray.0 as isize;
    let spawned = std::thread::Builder::new().name("install".into()).spawn(move || {
        let mut cleanup = FailureCleanup { tray: sendable_tray, version: v, update_dir: None, answered: false };
        let Err(f) = download_check_and_run_setup(&mut cleanup);
        cleanup.fail(f);
    });
    if let Err(e) = spawned {
        warn!("install: thread not started: {e}");
        FailureCleanup { tray: sendable_tray, version: v, update_dir: None, answered: false }.fail(InstallFail::Crashed);
    }
}

struct FailureCleanup {
    tray: isize,
    version: Version,
    update_dir: Option<PathBuf>,
    answered: bool,
}

impl FailureCleanup {
    fn post(&self, msg: Msg) {
        let (wp, lp) = pack(msg, self.version);
        // why unsafe: https://canaangm.github.io/des-k/code.html#timers-and-messages
        if let Err(e) = unsafe { PostMessageW(Some(HWND(self.tray as *mut _)), WM_INSTALL, wp, lp) } {
            warn!("install: {msg:?} not passed to the tray: {e}");
        }
    }

    fn fail(&mut self, f: InstallFail) {
        self.answered = true;
        if f.failed_the_publishers_proof() {
            REFUSED_THIS_RUN.store(pack_refused(self.version, f), Ordering::SeqCst);
            error!("install: des-k {} refused: {f:?}", self.version);
        } else {
            warn!("install of des-k {} failed: {f:?}", self.version);
        }
        if let Some(dir) = &self.update_dir
            && let Err(why) = delete_task_and_every_file_but_the_log(dir)
        {
            warn!("install: cleanup after the failure incomplete, the next start tries again: {why}");
        }
        set_phase(Phase::Idle);
        update::CHECK_OR_INSTALL_RUNNING.store(false, Ordering::SeqCst);
        self.post(Msg::Failed(f));
    }
}

impl Drop for FailureCleanup {
    fn drop(&mut self) {
        if !self.answered {
            self.fail(InstallFail::Crashed);
        }
    }
}

fn net_fail(e: windows::core::Error, what: &str) -> InstallFail {
    InstallFail::Net(fail_from_winhttp(e, what))
}

struct DownloadRequest {
    request: WinHttpHandle,
    _connection: WinHttpHandle,
    _session: WinHttpHandle,
}

fn send_https_get_following_redirects(path: &str) -> Result<DownloadRequest, InstallFail> {
    let timeout = update::TIMEOUT_MS;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe {
        let agent = HSTRING::from(format!("des-k/{}", env!("CARGO_PKG_VERSION")));
        let session = WinHttpHandle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "install: opening WinHTTP").map_err(InstallFail::Net)?;
        WinHttpSetTimeouts(session.0, timeout, timeout, timeout, timeout).map_err(|e| net_fail(e, "install: setting timeouts"))?;
        let connection = WinHttpHandle::new(WinHttpConnect(session.0, update::HOST, INTERNET_DEFAULT_HTTPS_PORT, 0), "install: connecting").map_err(InstallFail::Net)?;
        let object = HSTRING::from(path);
        let request = WinHttpHandle::new(
            WinHttpOpenRequest(connection.0, w!("GET"), &object, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE),
            "install: opening the request",
        )
        .map_err(InstallFail::Net)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| net_fail(e, "install: sending the request"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| net_fail(e, "install: receiving the answer"))?;
        Ok(DownloadRequest { request, _connection: connection, _session: session })
    }
}

fn refuse_unless_found(request: &WinHttpHandle, path: &str) -> Result<(), InstallFail> {
    let status = update::status_code(request).map_err(|e| net_fail(e, "install: reading the status"))?;
    info!("install: {path} answered HTTP {status}");
    match status {
        200 => Ok(()),
        404 => Err(InstallFail::Missing),
        407 => Err(InstallFail::Net(Fail::ProxyLogin)),
        n => Err(InstallFail::Net(Fail::Status(u16::try_from(n).unwrap_or(u16::MAX)))),
    }
}

fn refuse_if_said_to_be_too_big(request: &WinHttpHandle, path: &str, cap: u64) -> Result<(), InstallFail> {
    let mut size = 0u64;
    let mut len = size_of::<u64>() as u32;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    let known = unsafe { WinHttpQueryHeaders(request.0, WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64, PCWSTR::null(), Some((&raw mut size).cast()), &mut len, std::ptr::null_mut()) }.is_ok();
    if known && size > cap {
        warn!("install: {path} is {size} bytes, more than the {cap} allowed");
        return Err(InstallFail::TooBig);
    }
    Ok(())
}

fn read_body(request: &WinHttpHandle, path: &str, cap: u64, mut each: impl FnMut(&[u8]) -> Result<(), InstallFail>) -> Result<u64, InstallFail> {
    let mut total = 0u64;
    let mut buf = vec![0u8; DOWNLOAD_CHUNK_BYTES];
    loop {
        let mut available = 0u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        unsafe { WinHttpQueryDataAvailable(request.0, &mut available) }.map_err(|e| net_fail(e, "install: waiting for data"))?;
        if available == 0 {
            break;
        }
        let want = (available as usize).min(buf.len());
        let mut read = 0u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        unsafe { WinHttpReadData(request.0, buf.as_mut_ptr().cast(), want as u32, &mut read) }.map_err(|e| net_fail(e, "install: reading data"))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > cap {
            warn!("install: {path} is past the {cap} bytes allowed, stopped");
            return Err(InstallFail::TooBig);
        }
        each(&buf[..read as usize])?;
    }
    Ok(total)
}

fn download(path: &str, cap: u64, each: impl FnMut(&[u8]) -> Result<(), InstallFail>) -> Result<u64, InstallFail> {
    let download = send_https_get_following_redirects(path)?;
    refuse_unless_found(&download.request, path)?;
    refuse_if_said_to_be_too_big(&download.request, path, cap)?;
    read_body(&download.request, path, cap, each)
}

fn download_into_memory(path: &str, cap: u64) -> Result<(Vec<u8>, u64), InstallFail> {
    let mut bytes = Vec::new();
    let len = download(path, cap, |chunk| {
        bytes.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok((bytes, len))
}

fn running(exe: &Path) -> bool {
    let Some(name) = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return false };
    let want = exe.to_string_lossy().to_lowercase();
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        warn!("install: the process list not read");
        return false;
    };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut found = false;
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more && !found {
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase() == name {
            found = crate::restore::exe_path(entry.th32ProcessID).is_some_and(|p| p.to_lowercase() == want);
        }
        // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    // why unsafe: https://canaangm.github.io/des-k/code.html#processes-and-tokens
    unsafe { let _ = CloseHandle(snapshot); }
    found
}

fn folder_fail(dir: &Path) -> impl Fn(std::io::Error) -> InstallFail + '_ {
    move |e| {
        warn!("install: writing in {} failed: {e}", dir.display());
        InstallFail::Folder
    }
}

fn download_check_and_run_setup(cleanup: &mut FailureCleanup) -> Result<Infallible, InstallFail> {
    let v = cleanup.version;
    let dir = update_dir().ok_or(InstallFail::Folder)?;
    make_and_clear_update_folder(&dir)?;
    cleanup.update_dir = Some(dir.clone());
    let name = setup_name(v);
    let want = signed_checksum_of(&name, v)?;
    let exe = download_setup_matching(&dir, &name, v, &want)?;
    register_and_start_update_task(&dir, &exe, v)?;
    wait_until_the_setup_starts(&exe)?;
    info!("install: the setup runs; it stops des-k, installs, and starts des-k again");
    cleanup.post(Msg::Started);
    wait_while_the_setup_runs(&exe)
}

fn signed_checksum_of(name: &str, v: Version) -> Result<[u8; 32], InstallFail> {
    let (sums, len) = download_into_memory(&release_path(v, "SHA256SUMS.txt"), SUMS_MAX_BYTES)?;
    info!("install: SHA256SUMS.txt downloaded, {len} bytes");
    let (signature, _) = download_into_memory(&release_path(v, "SHA256SUMS.txt.minisig"), SIGNATURE_MAX_BYTES).map_err(signature_download_fail)?;
    let key = key_that_signed(&sums, &signature, v)?;
    info!("install: signature good ({key} key)");
    let text = std::str::from_utf8(&sums).map_err(|_| {
        warn!("install: SHA256SUMS.txt is not UTF-8");
        InstallFail::NoLine
    })?;
    sums_line(text, name)
}

fn download_setup_matching(dir: &Path, name: &str, v: Version, want: &[u8; 32]) -> Result<PathBuf, InstallFail> {
    let part = dir.join(format!("{name}.part"));
    let folder = folder_fail(dir);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(&folder)?;
    let mut hash = Sha256::new()?;
    let len = download(&release_path(v, name), SETUP_MAX_BYTES, |chunk| {
        hash.add(chunk)?;
        file.write_all(chunk).map_err(&folder)
    })?;
    file.sync_all().map_err(&folder)?;
    drop(file);
    let got = hash.finish()?;
    if got != *want {
        warn!("install: the setup's SHA-256 {} is not the checksum file's {}", hex(&got), hex(want));
        return Err(InstallFail::Mismatch);
    }
    info!("install: setup downloaded, {len} bytes, its SHA-256 matches ({})", hex(&got));
    let exe = dir.join(name);
    std::fs::rename(&part, &exe).map_err(&folder)?;
    Ok(exe)
}

fn register_and_start_update_task(dir: &Path, exe: &Path, v: Version) -> Result<(), InstallFail> {
    let (Some(sid), Some(schtasks_path)) = (own_account_sid(), schtasks_exe()) else { return Err(InstallFail::Task) };
    let xml = dir.join(TASK_XML_FILE);
    std::fs::write(&xml, task_xml(&sid, exe, &dir.join(SETUP_LOG), &schtasks_path)).map_err(folder_fail(dir))?;
    if !schtasks(&["/create".as_ref(), "/tn".as_ref(), UPDATE_TASK.as_ref(), "/xml".as_ref(), xml.as_os_str(), "/f".as_ref()]) {
        return Err(InstallFail::Task);
    }
    set_phase(Phase::Installing(v));
    if !schtasks(&["/run".as_ref(), "/tn".as_ref(), UPDATE_TASK.as_ref()]) {
        return Err(InstallFail::Task);
    }
    info!("install: task {UPDATE_TASK:?} registered and started, waiting for the setup");
    Ok(())
}

fn wait_until_the_setup_starts(exe: &Path) -> Result<(), InstallFail> {
    let asked_at = Instant::now();
    while !running(exe) {
        if asked_at.elapsed() > SETUP_START_WAIT {
            warn!("install: the setup did not start within {} s", SETUP_START_WAIT.as_secs());
            log_task_status_and_last_result();
            return Err(InstallFail::Task);
        }
        std::thread::sleep(SETUP_POLL);
    }
    Ok(())
}

fn wait_while_the_setup_runs(exe: &Path) -> Result<Infallible, InstallFail> {
    let started_at = Instant::now();
    loop {
        std::thread::sleep(SETUP_POLL);
        if !running(exe) {
            warn!("install: the setup ended and this des-k still runs, so it did not install (setup.log says why)");
            return Err(InstallFail::SetupStopped);
        }
        if started_at.elapsed() > SETUP_GIVE_UP_AFTER {
            warn!("install: the setup still runs after {} min, given up on", SETUP_GIVE_UP_AFTER.as_secs() / 60);
            return Err(InstallFail::Slow);
        }
    }
}

pub fn outcome() -> Outcome {
    let (true, Some(dir), Some(ours)) = (can_install(), update_dir(), update::ours()) else { return Outcome::Nothing };
    if !is_a_folder_not_a_link(&dir) {
        return Outcome::Nothing;
    }
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => {
            warn!("install: {} not read: {e}", dir.display());
            return Outcome::Nothing;
        }
    };
    let Some((v, path)) = entries.flatten().find_map(|e| setup_version(&e.file_name().to_string_lossy()).map(|v| (v, e.path()))) else { return Outcome::Nothing };
    let outcome = outcome_of(Some(v), ours);
    info!("install: found the setup for {v}, this des-k is {ours}: {outcome:?}");
    rename_to_done_so_its_balloon_shows_once(&path);
    outcome
}

fn rename_to_done_so_its_balloon_shows_once(setup: &Path) {
    let mut done = setup.to_path_buf().into_os_string();
    done.push(".done");
    if let Err(e) = std::fs::rename(setup, &done) {
        warn!("install: {} not renamed, so its balloon may show again: {e}", setup.display());
    }
}

pub fn cleanup() {
    if !can_install() {
        return;
    }
    STARTUP_CLEANUP_RUNNING.store(true, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("install cleanup".into()).spawn(|| {
        if let Some(dir) = update_dir().filter(|d| is_a_folder_not_a_link(d)) {
            sweep_once_the_setup_lets_go(&dir);
        } else if !end_and_delete_task() {
            warn!("install: the {UPDATE_TASK:?} task not deleted, the next start tries again");
        }
        STARTUP_CLEANUP_RUNNING.store(false, Ordering::SeqCst);
    });
    if let Err(e) = spawned {
        warn!("install: cleanup thread not started: {e}");
        STARTUP_CLEANUP_RUNNING.store(false, Ordering::SeqCst);
    }
}

fn sweep_once_the_setup_lets_go(dir: &Path) {
    let leftover = |e: &std::fs::DirEntry| e.file_name() != SETUP_LOG && e.file_name() != TASK_XML_FILE && e.file_type().is_ok_and(|t| t.is_file());
    let swept_from = Instant::now();
    loop {
        let mut still_held_by_the_setup = 0;
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(leftover) {
            if std::fs::remove_file(e.path()).is_err() {
                still_held_by_the_setup += 1;
            }
        }
        if still_held_by_the_setup == 0 {
            break;
        }
        if swept_from.elapsed() > SWEEP_GIVE_UP_AFTER {
            return warn!("install: the setup still holds its files after 2 min, the next start tries again");
        }
        std::thread::sleep(SWEEP_EVERY);
    }
    let xml = dir.join(TASK_XML_FILE);
    let had = xml.exists() || task_exists();
    if let Err(e) = remove_once_the_setup_lets_go(&xml) {
        warn!("install: {} not deleted: {e}", xml.display());
    }
    if !end_and_delete_task() {
        warn!("install: the {UPDATE_TASK:?} task not deleted, the next start tries again");
    } else if had {
        info!("install: the last update's files and task are deleted");
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_macros)]
mod tests;
