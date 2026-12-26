use std::io::Write;
use std::os::windows::io::IntoRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, SYSTEMTIME},
    System::{
        Console::{GetConsoleWindow, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle},
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{GetLocalTime, GetSystemTime},
    },
};
use windows::core::{PCWSTR, w};

macro_rules! info {
    ($($t:tt)*) => { $crate::log::write($crate::log::Level::Info, format!($($t)*)) };
}
macro_rules! warn {
    ($($t:tt)*) => { $crate::log::write($crate::log::Level::Warn, format!($($t)*)) };
}
macro_rules! error {
    ($($t:tt)*) => { $crate::log::write($crate::log::Level::Error, format!($($t)*)) };
}

const ROLL_OVER_AT_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Info => "INFO ",
            Level::Warn => "WARN ",
            Level::Error => "ERROR",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    NewRun,
    QuitWithNothingRunning,
}

trait Sink {
    fn put(&mut self, line: &str);
    fn roll_over(&mut self, dir: &Path) -> bool;
}

#[derive(Clone)]
struct LogFile {
    dir: PathBuf,
    header: String,
}

struct Writer {
    last: Option<(Level, String)>,
    repeats: u32,
    bytes_since_last_roll_try: u64,
    limit: u64,
    file: Option<LogFile>,
}

impl Writer {
    fn push(&mut self, sink: &mut impl Sink, stamp: &str, level: Level, msg: String) {
        let msg = one_line(msg);
        if self.last.as_ref().is_some_and(|(l, m)| *l == level && *m == msg) {
            self.repeats += 1;
            return;
        }
        self.flush(sink, stamp);
        if self.bytes_since_last_roll_try >= self.limit && let Some(file) = self.file.clone() {
            self.bytes_since_last_roll_try = 0;
            if sink.roll_over(&file.dir) {
                self.emit(sink, stamp, Level::Info, &file.header);
                self.emit(sink, stamp, Level::Info, "log rolled over at 5 MB, the earlier part is in des-k.old.log");
            }
        }
        self.emit(sink, stamp, level, &msg);
        self.last = Some((level, msg));
    }

    fn flush(&mut self, sink: &mut impl Sink, stamp: &str) {
        if let Some((level, _)) = self.last.take()
            && self.repeats > 0
        {
            let n = std::mem::take(&mut self.repeats);
            self.emit(sink, stamp, level, &format!("(the line above repeated {n} more times)"));
        }
    }

    fn emit(&mut self, sink: &mut impl Sink, stamp: &str, level: Level, msg: &str) {
        let line = format!("{stamp} {} {msg}\n", level.tag());
        self.bytes_since_last_roll_try += line.len() as u64;
        sink.put(&line);
    }
}

static WRITER: Mutex<Writer> = Mutex::new(Writer { last: None, repeats: 0, bytes_since_last_roll_try: 0, limit: ROLL_OVER_AT_BYTES, file: None });

fn lock() -> MutexGuard<'static, Writer> {
    WRITER.lock().unwrap_or_else(|e| e.into_inner())
}

struct Stderr;

impl Sink for Stderr {
    fn put(&mut self, line: &str) {
        let _ = std::io::stderr().write_all(line.as_bytes());
    }

    fn roll_over(&mut self, dir: &Path) -> bool {
        // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
        let old_log = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
        let Ok(f) = start_new_log_keeping_the_last(dir) else { return false };
        send_stdout_and_stderr_to(f);
        if let Ok(h) = old_log
            && !h.is_invalid()
        {
            // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
            unsafe {
                let _ = CloseHandle(h);
            }
        }
        true
    }
}

fn start_new_log_keeping_the_last(dir: &Path) -> std::io::Result<std::fs::File> {
    let log = dir.join("des-k.log");
    let _ = std::fs::rename(&log, dir.join("des-k.old.log"));
    crate::ws::store::create_fresh(&log)
}

fn send_stdout_and_stderr_to(f: std::fs::File) {
    let h = HANDLE(f.into_raw_handle());
    // why unsafe: https://canaangm.github.io/des-k/code.html#owned-handles
    unsafe {
        let _ = SetStdHandle(STD_OUTPUT_HANDLE, h);
        let _ = SetStdHandle(STD_ERROR_HANDLE, h);
    }
}

fn has_console() -> bool {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    !unsafe { GetConsoleWindow() }.is_invalid()
}

pub fn open(opening: Opening) {
    let header = header(opening);
    let file = (!has_console()).then(crate::ws::store::data_dir).and_then(|dir| {
        let f = match opening {
            Opening::QuitWithNothingRunning => crate::ws::store::append_to(&dir.join("des-k.log")),
            Opening::NewRun => start_new_log_keeping_the_last(&dir),
        };
        let f = f.ok()?;
        let size = f.metadata().map_or(0, |m| m.len());
        send_stdout_and_stderr_to(f);
        Some((dir, size))
    });
    let stamp = now();
    let mut w = lock();
    if let Some((dir, size)) = file {
        w.bytes_since_last_roll_try = size;
        w.file = Some(LogFile { dir, header: header.clone() });
    }
    w.push(&mut Stderr, &stamp, Level::Info, header);
}

pub fn write(level: Level, msg: String) {
    let stamp = now();
    lock().push(&mut Stderr, &stamp, level, msg);
}

pub fn flush() {
    let stamp = now();
    lock().flush(&mut Stderr, &stamp);
}

fn panic_words(thread: Option<&str>, message: Option<&str>, at: Option<(&str, u32)>) -> String {
    let thread = thread.map_or("an unnamed thread".to_string(), |name| format!("the {name} thread"));
    let at = at.map_or(String::new(), |(file, line)| format!(" at {file}:{line}"));
    format!("panic on {thread}: {}{at}", message.unwrap_or("(no message)"))
}

pub fn panic(info: &std::panic::PanicHookInfo) {
    let msg = panic_words(std::thread::current().name(), info.payload_as_str(), info.location().map(|location| (location.file(), location.line())));
    let stamp = now();
    let mut w = match WRITER.try_lock() {
        Ok(w) => w,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => return write_past_the_held_lock(&stamp, msg),
    };
    w.push(&mut Stderr, &stamp, Level::Error, msg);
    w.flush(&mut Stderr, &stamp);
}

fn write_past_the_held_lock(stamp: &str, msg: String) {
    let _ = std::io::stderr().write_all(format!("{stamp} {} {}\n", Level::Error.tag(), one_line(msg)).as_bytes());
}

fn one_line(msg: String) -> String {
    if msg.contains(['\n', '\r']) { msg.replace("\r\n", " / ").replace(['\n', '\r'], " / ") } else { msg }
}

fn now() -> String {
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let local = unsafe { GetLocalTime() };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let utc = unsafe { GetSystemTime() };
    stamp(&local, &utc)
}

fn stamp(local: &SYSTEMTIME, utc: &SYSTEMTIME) -> String {
    let ms = |t: &SYSTEMTIME| {
        days_from_civil(t.wYear.into(), t.wMonth.into(), t.wDay.into()) * 86_400_000
            + i64::from(t.wHour) * 3_600_000
            + i64::from(t.wMinute) * 60_000
            + i64::from(t.wSecond) * 1000
            + i64::from(t.wMilliseconds)
    };
    let off = minutes_rounded_to_a_quarter_hour(ms(local) - ms(utc));
    let sign = if off < 0 { '-' } else { '+' };
    let off = off.abs();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {sign}{:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond, local.wMilliseconds, off / 60, off % 60
    )
}

fn minutes_rounded_to_a_quarter_hour(ms: i64) -> i64 {
    (ms + 450_000).div_euclid(900_000) * 15
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn header(opening: Opening) -> String {
    let admin = match crate::elevated() {
        Ok(true) => "yes",
        Ok(false) => "no",
        Err(_) => "unknown",
    };
    let copy = if crate::install::installed() { "installed copy" } else { "not the installed copy" };
    let what = match opening {
        Opening::QuitWithNothingRunning => "--quit with nothing running",
        Opening::NewRun => "started",
    };
    format!("des-k {} {what}: {}, admin {admin}, {copy}", env!("CARGO_PKG_VERSION"), windows_build())
}

pub(crate) fn windows_build() -> String {
    const KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let text = |name: PCWSTR| {
        let mut buf = [0u16; 64];
        let mut size = size_of_val(&buf) as u32;
        // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
        let e = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, KEY, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if e.is_ok() { String::from_utf16_lossy(&buf[..len]) } else { "?".into() }
    };
    let mut ubr = 0u32;
    let mut size = 4;
    // why unsafe: https://canaangm.github.io/des-k/code.html#buffers
    let e = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, KEY, w!("UBR"), RRF_RT_REG_DWORD, None, Some((&mut ubr as *mut u32).cast()), Some(&mut size)) };
    let ubr = if e.is_ok() { ubr.to_string() } else { "?".into() };
    format!("Windows {} build {}.{ubr}", text(w!("DisplayVersion")), text(w!("CurrentBuild")))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lines(Vec<String>);

    impl Sink for Lines {
        fn put(&mut self, line: &str) {
            self.0.push(line.trim_end().to_string());
        }
        fn roll_over(&mut self, _: &Path) -> bool {
            self.0.push("<rolled>".into());
            true
        }
    }

    fn writer(limit: u64, file: bool) -> Writer {
        Writer { last: None, repeats: 0, bytes_since_last_roll_try: 0, limit, file: file.then(|| LogFile { dir: PathBuf::new(), header: "des-k started".into() }) }
    }

    fn t(y: u16, mo: u16, d: u16, h: u16, mi: u16, s: u16, ms: u16) -> SYSTEMTIME {
        SYSTEMTIME { wYear: y, wMonth: mo, wDay: d, wHour: h, wMinute: mi, wSecond: s, wMilliseconds: ms, wDayOfWeek: 0 }
    }

    #[test]
    fn stamp_carries_its_utc_offset_so_a_friends_log_compares_with_your_clock() {
        assert_eq!(stamp(&t(2026, 11, 7, 17, 5, 33, 123), &t(2026, 11, 7, 14, 5, 33, 120)), "2026-11-07 17:05:33.123 +03:00");
        assert_eq!(stamp(&t(2026, 11, 7, 9, 35, 0, 0), &t(2026, 11, 7, 14, 5, 0, 1)), "2026-11-07 09:35:00.000 -04:30");
        assert_eq!(stamp(&t(2026, 11, 7, 12, 0, 0, 0), &t(2026, 11, 7, 12, 0, 0, 0)), "2026-11-07 12:00:00.000 +00:00");
    }

    #[test]
    fn stamp_offset_stays_right_when_midnight_falls_between_the_local_and_utc_reads() {
        assert_eq!(stamp(&t(2027, 1, 1, 2, 30, 0, 0), &t(2026, 12, 31, 23, 30, 0, 2)), "2027-01-01 02:30:00.000 +03:00");
        assert_eq!(stamp(&t(2026, 2, 28, 20, 0, 0, 0), &t(2026, 3, 1, 0, 0, 0, 0)), "2026-02-28 20:00:00.000 -04:00");
        assert_eq!(stamp(&t(2028, 2, 29, 23, 59, 59, 999), &t(2028, 3, 1, 4, 59, 59, 998)), "2028-02-29 23:59:59.999 -05:00");
    }

    #[test]
    fn a_repeating_line_becomes_a_count_so_a_failing_timer_never_floods_the_log() {
        let (mut w, mut s) = (writer(ROLL_OVER_AT_BYTES, false), Lines(vec![]));
        for _ in 0..3 {
            w.push(&mut s, "S", Level::Warn, "tray: icon not shown".into());
        }
        w.push(&mut s, "S", Level::Info, "next".into());
        assert_eq!(s.0, ["S WARN  tray: icon not shown", "S WARN  (the line above repeated 2 more times)", "S INFO  next"]);
    }

    #[test]
    fn only_the_line_right_before_counts_so_lines_taking_turns_keep_their_order() {
        let (mut w, mut s) = (writer(ROLL_OVER_AT_BYTES, false), Lines(vec![]));
        for m in ["A", "B", "A", "B"] {
            w.push(&mut s, "S", Level::Info, m.into());
        }
        assert_eq!(s.0.len(), 4);
    }

    #[test]
    fn the_same_words_at_another_level_are_not_a_repeat() {
        let (mut w, mut s) = (writer(ROLL_OVER_AT_BYTES, false), Lines(vec![]));
        w.push(&mut s, "S", Level::Warn, "x".into());
        w.push(&mut s, "S", Level::Error, "x".into());
        assert_eq!(s.0, ["S WARN  x", "S ERROR x"]);
    }

    #[test]
    fn flush_writes_the_pending_count_so_it_never_dies_with_the_process() {
        let (mut w, mut s) = (writer(ROLL_OVER_AT_BYTES, false), Lines(vec![]));
        w.push(&mut s, "S", Level::Info, "x".into());
        w.push(&mut s, "S", Level::Info, "x".into());
        w.flush(&mut s, "S");
        w.flush(&mut s, "S");
        w.push(&mut s, "S", Level::Info, "x".into());
        assert_eq!(s.0, ["S INFO  x", "S INFO  (the line above repeated 1 more times)", "S INFO  x"]);
    }

    #[test]
    fn past_the_limit_the_log_rolls_and_opens_with_the_header_so_it_still_names_version_and_windows() {
        let (mut w, mut s) = (writer(40, true), Lines(vec![]));
        w.push(&mut s, "S", Level::Info, "a line long enough to pass the limit".into());
        w.push(&mut s, "S", Level::Info, "a line long enough to pass the limit".into());
        w.push(&mut s, "S", Level::Info, "after".into());
        assert_eq!(
            s.0,
            [
                "S INFO  a line long enough to pass the limit",
                "S INFO  (the line above repeated 1 more times)",
                "<rolled>",
                "S INFO  des-k started",
                "S INFO  log rolled over at 5 MB, the earlier part is in des-k.old.log",
                "S INFO  after",
            ]
        );
        assert!(w.bytes_since_last_roll_try < 200, "the count starts again after a roll");
    }

    #[test]
    fn a_console_never_rolls() {
        let (mut w, mut s) = (writer(1, false), Lines(vec![]));
        w.push(&mut s, "S", Level::Info, "a".into());
        w.push(&mut s, "S", Level::Info, "b".into());
        assert!(!s.0.contains(&"<rolled>".to_string()));
    }

    #[test]
    fn a_panic_names_its_thread_so_the_log_tells_the_keyboard_hook_from_a_switch() {
        let std_file = Some((r"library\std\src\thread\local.rs", 714));
        assert_eq!(panic_words(Some("keyboard"), Some("RefCell already borrowed"), std_file), r"panic on the keyboard thread: RefCell already borrowed at library\std\src\thread\local.rs:714");
        assert_eq!(panic_words(None, None, None), "panic on an unnamed thread: (no message)");
    }

    #[test]
    fn a_message_with_newlines_stays_one_line_so_grep_sees_one_event_per_line() {
        let (mut w, mut s) = (writer(ROLL_OVER_AT_BYTES, false), Lines(vec![]));
        w.push(&mut s, "S", Level::Warn, "first\nsecond\r\nthird".into());
        assert_eq!(s.0, ["S WARN  first / second / third"]);
    }
}
