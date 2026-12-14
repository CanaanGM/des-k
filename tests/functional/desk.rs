use std::path::PathBuf;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::look;

const INDICATOR_CLASS: &str = "des-k-indicator";
const READY_LINE: &str = "des-k running:";
const STOPPED_LINE: &str = "des-k stopped, all windows shown";
const STARTS_WITHIN: Duration = Duration::from_secs(20);
const QUITS_WITHIN: Duration = Duration::from_secs(20);
const DETACHED_PROCESS: u32 = 0x0000_0008;

pub struct Desk {
    process: Option<Child>,
    local_app_data: PathBuf,
}

fn des_k_exe() -> &'static str {
    env!("CARGO_BIN_EXE_des-k")
}

fn des_k(local_app_data: &std::path::Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(des_k_exe());
    command.args(arguments).env("LOCALAPPDATA", local_app_data).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(DETACHED_PROCESS);
    command
}

pub fn assert_no_des_k_runs() {
    assert!(
        look::window_of_class(INDICATOR_CLASS).is_none(),
        "a des-k is already running. These tests start their own copy with its own settings: quit yours from the tray, run the tests, then start it again with `des-k --start`."
    );
}

pub struct Opening<'a> {
    pub settings_file: bool,
    pub first_lines: String,
    pub arguments: &'a [&'a str],
}

impl Default for Opening<'_> {
    fn default() -> Self {
        Opening { settings_file: true, first_lines: format!("first_run_seen = true\nwhats_new_seen = \"{}\"\n", env!("CARGO_PKG_VERSION")), arguments: &[] }
    }
}

impl Desk {
    pub fn start(test_name: &str, settings: &str) -> Desk {
        Desk::start_with(test_name, &Opening::default(), settings)
    }

    pub fn start_with(test_name: &str, opening: &Opening, settings: &str) -> Desk {
        assert_no_des_k_runs();
        let local_app_data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("functional").join(test_name);
        if local_app_data.exists() {
            std::fs::remove_dir_all(&local_app_data).unwrap();
        }
        let data_folder = local_app_data.join("des-k");
        std::fs::create_dir_all(&data_folder).unwrap();
        if opening.settings_file {
            std::fs::write(data_folder.join("settings.toml"), opening.first_lines.clone() + settings).unwrap();
        }
        let process = des_k(&local_app_data, opening.arguments).spawn().unwrap();
        let mut desk = Desk { process: Some(process), local_app_data };
        desk.wait_until_ready();
        desk
    }

    pub fn screen_id(&self) -> String {
        let log = self.log();
        let line = log.lines().find(|line| line.contains(" INFO  screen ") && line.contains("main display")).unwrap_or_else(|| panic!("no main display line in the log:\n{log}"));
        line.split(" INFO  screen ").nth(1).and_then(|rest| rest.split(':').next()).unwrap().to_string()
    }

    pub fn write_settings(&self, settings: &str) {
        let temporary = self.data_folder().join("settings.functional.tmp");
        std::fs::write(&temporary, Opening::default().first_lines + settings).unwrap();
        std::fs::rename(&temporary, self.settings_path()).unwrap();
    }

    fn wait_until_ready(&mut self) {
        let deadline = Instant::now() + STARTS_WITHIN;
        while Instant::now() < deadline {
            if let Some(status) = self.process.as_mut().unwrap().try_wait().unwrap() {
                panic!("des-k exited with {status} before it was ready. Its log:\n{}", self.log());
            }
            if self.log().contains(READY_LINE) && look::window_of_class(INDICATOR_CLASS).is_some() {
                return;
            }
            std::thread::sleep(look::POLL_EVERY);
        }
        panic!("des-k was not ready within {STARTS_WITHIN:?}. Its log:\n{}", self.log());
    }

    pub fn data_folder(&self) -> PathBuf {
        self.local_app_data.join("des-k")
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.data_folder().join("des-k.log")).unwrap_or_default()
    }

    pub fn wait_for_log(&self, text: &str, timeout: Duration) {
        look::eventually(&format!("des-k to log {text:?}"), timeout, || self.log().contains(text));
    }

    pub fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.data_folder().join(name)).unwrap_or_default()
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_folder().join("settings.toml")
    }

    fn run_quit(&self) -> bool {
        des_k(&self.local_app_data, &["--quit"]).status().is_ok_and(|status| status.success())
    }

    pub fn quit(&mut self) -> String {
        let Some(mut process) = self.process.take() else { return self.log() };
        let asked = self.run_quit();
        let deadline = Instant::now() + QUITS_WITHIN;
        while Instant::now() < deadline && process.try_wait().ok().flatten().is_none() {
            std::thread::sleep(look::POLL_EVERY);
        }
        if process.try_wait().ok().flatten().is_none() {
            let _ = process.kill();
            let _ = process.wait();
            self.run_quit();
            panic!("des-k did not quit within {QUITS_WITHIN:?} (the quit request ran: {asked}). Killed it and showed what it hid. Its log:\n{}", self.log());
        }
        let log = self.log();
        assert!(log.contains(STOPPED_LINE), "des-k exited without saying it showed every window. Its log:\n{log}");
        log
    }

    pub fn kill(&mut self) {
        if let Some(mut process) = self.process.take() {
            let _ = process.kill();
            let _ = process.wait();
        }
    }

    pub fn start_again(&mut self) {
        assert!(self.process.is_none(), "start_again needs des-k stopped first");
        assert_no_des_k_runs();
        let process = des_k(&self.local_app_data, &[]).spawn().unwrap();
        self.process = Some(process);
        self.wait_until_ready();
    }

    pub fn show_what_a_stopped_des_k_hid(&self) {
        assert!(self.process.is_none(), "des-k still runs");
        assert!(self.run_quit(), "des-k --quit with nothing running failed");
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        if self.process.is_none() {
            self.run_quit();
            return;
        }
        if std::thread::panicking() {
            let Some(mut process) = self.process.take() else { return };
            self.run_quit();
            let deadline = Instant::now() + QUITS_WITHIN;
            while Instant::now() < deadline && process.try_wait().ok().flatten().is_none() {
                std::thread::sleep(look::POLL_EVERY);
            }
            if process.try_wait().ok().flatten().is_none() {
                let _ = process.kill();
                let _ = process.wait();
                self.run_quit();
            }
            return;
        }
        self.quit();
    }
}
