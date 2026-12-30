use super::*;
use super::parse::{NAMES_KEYS, Problem, WALLPAPER_KEYS, not_toml, parse, parse_unless_not_toml};
use arc_swap::ArcSwap;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::sync::LazyLock;
use std::time::SystemTime;

pub(super) struct Loaded {
    pub(super) settings: Settings,
    pub(super) problems: Vec<Problem>,
    pub(super) version: u64,
}

pub(super) static CURRENT: LazyLock<ArcSwap<Loaded>> =
    LazyLock::new(|| ArcSwap::from_pointee(Loaded { settings: Settings::default(), problems: Vec::new(), version: 0 }));

pub(crate) struct Problems(Guard<Arc<Loaded>>);

impl Deref for Problems {
    type Target = [Problem];
    fn deref(&self) -> &[Problem] {
        &self.0.problems
    }
}

thread_local! {
    static WRITE_TIME_LAST_READ: Cell<Option<SystemTime>> = const { Cell::new(None) };
    static PARSE_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(crate) fn parse_error() -> Option<String> {
    PARSE_ERROR.with_borrow(Clone::clone)
}

pub(crate) fn problems() -> Problems {
    Problems(CURRENT.load())
}

fn store(settings: Settings, problems: Vec<Problem>) {
    store_in(&CURRENT, settings, problems);
}

fn store_in(cell: &ArcSwap<Loaded>, settings: Settings, problems: Vec<Problem>) {
    let version = cell.load().version + 1;
    cell.store(Arc::new(Loaded { settings, problems, version }));
}

fn modified(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn note_write_time_before_reading(path: &std::path::Path) {
    WRITE_TIME_LAST_READ.set(modified(path));
}

pub(crate) fn path() -> std::path::PathBuf {
    crate::ws::store::data_dir().join("settings.toml")
}

pub(crate) fn load() {
    let path = path();
    note_write_time_before_reading(&path);
    let (settings, problems) = match std::fs::read_to_string(&path) {
        Ok(text) => {
            PARSE_ERROR.set(text.parse::<Table>().err().map(|e| not_toml(&e.to_string(), e.message())));
            let (settings, warnings) = parse(&text);
            for w in &warnings {
                warn!("settings: {w}");
            }
            (settings, warnings.into_iter().map(Problem::new).collect())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            match write_defaults_unless_a_file_appeared(&path) {
                Ok(()) => info!("settings: wrote defaults to {}", path.file_name().unwrap_or_default().display()),
                Err(e) => error!("settings: cannot write {} ({e}), using all defaults", path.file_name().unwrap_or_default().display()),
            }
            note_write_time_before_reading(&path);
            (Settings::default(), Vec::new())
        }
        Err(e) => {
            PARSE_ERROR.set(Some(format!("cannot read {} ({e})", path.display())));
            warn!("settings: cannot read {} ({e}), using all defaults", path.file_name().unwrap_or_default().display());
            (Settings::default(), Vec::new())
        }
    };
    info!("settings: {}: {settings}", path.file_name().unwrap_or_default().display());
    store(settings, problems);
}

fn write_defaults_unless_a_file_appeared(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f| f.write_all(DEFAULT_FILE.as_bytes()))
}

#[derive(Clone, Copy)]
pub(super) enum Source {
    Page,
    File,
}

pub(crate) fn watch() {
    if let Some(t) = modified(&path())
        && WRITE_TIME_LAST_READ.get() != Some(t)
    {
        let _ = reload(Source::File);
    }
}

pub(super) fn reload(source: Source) -> Result<Vec<Change>, String> {
    let path = path();
    note_write_time_before_reading(&path);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {} ({e})", path.display()));
    let (settings, warnings) = match text.and_then(|t| parse_unless_not_toml(&t)) {
        Ok(got) => got,
        Err(why) => {
            warn!("settings: {why}, keeping the settings in effect");
            PARSE_ERROR.set(Some(why.clone()));
            crate::settings_page::refresh();
            return Err(why);
        }
    };
    PARSE_ERROR.set(None);
    let old_loaded = CURRENT.load_full();
    let old = &old_loaded.settings;
    let before = &old_loaded.problems;
    log_new_problems(&warnings, before);
    let problems: Vec<Problem> = warnings.into_iter().map(Problem::new).collect();
    let changes = diff(old, &settings, source);
    if !changes.is_empty() || problems != *before {
        store(settings, problems);
        #[cfg(feature = "drill")]
        crate::drill::reloaded();
    }
    let moves = apply(&changes);
    if matches!(source, Source::File) && !changes.is_empty() {
        crate::settings_page::hand_edit(&changes, &moves);
    }
    crate::settings_page::refresh();
    Ok(changes)
}

fn log_new_problems(warnings: &[String], before: &[Problem]) {
    for w in warnings.iter().filter(|w| !before.iter().any(|p| &p.message == *w)) {
        warn!("settings: {w}");
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Change {
    pub key: &'static str,
    pub was: String,
    pub now: String,
}

fn diff(old: &Settings, new: &Settings, source: Source) -> Vec<Change> {
    let from = match source {
        Source::Page => "page",
        Source::File => "file",
    };
    let mut changes = Vec::new();
    let names_changed_behind_their_keys = old.names != new.names || old.names_screens != new.names_screens;
    let pictures_changed_behind_their_keys = old.wallpaper != new.wallpaper || old.wallpaper_screens != new.wallpaper_screens;
    for ((key, was), (_, now)) in old.fields().into_iter().zip(new.fields()) {
        if was != now || (key == "names" && names_changed_behind_their_keys) || (key == "wallpaper" && pictures_changed_behind_their_keys) {
            info!("settings: {key} {was} -> {now} ({from})");
            changes.push(Change { key, was, now });
        }
    }
    changes
}

fn apply(changes: &[Change]) -> Vec<String> {
    if changes.is_empty() {
        return vec![];
    }
    let new = get();
    let has = |k: &str| changes.iter().any(|c| c.key == k);
    crate::overview::close_since_it_is_drawn_for_the_old_settings();
    let moves = crate::ws::screens::resize();
    for line in &moves {
        info!("settings: workspaces {line}");
    }
    if has("touchpad.enabled") && new.touchpad_enabled {
        crate::touchpad::start();
    }
    if has("gestures") || has("touchpad.twice_ms") {
        crate::touchpad::drop_waiting_gesture();
    }
    if has("fastest") {
        crate::ui::transitions_all();
    }
    if has("apps") {
        crate::apps::sync();
    }
    if has("attention.enabled") && !new.attention_enabled {
        crate::ws::focus::forget_wants();
    }
    if changes.iter().any(|c| c.key.starts_with("colors.")) {
        crate::ui::repaint_all();
    }
    crate::welcome::refresh();
    crate::hints::refresh();
    crate::whats_new::refresh();
    moves
}

#[cfg(test)]
pub(crate) fn use_for_test(text: &str) {
    let (settings, warnings) = parse(text);
    store(settings, warnings.into_iter().map(Problem::new).collect());
    PARSE_ERROR.set(None);
}

#[cfg(test)]
pub(crate) fn broken_for_test(why: &str) {
    PARSE_ERROR.set(Some(why.to_string()));
}

fn insert_before_restore(fields: &mut Vec<(&'static str, String)>, items: impl IntoIterator<Item = (&'static str, String)>) {
    let at = fields.iter().position(|(k, _)| *k == "restore.enabled").unwrap_or(fields.len());
    fields.splice(at..at, items);
}

impl Settings {
    fn fields(&self) -> Vec<(&'static str, String)> {
        let list = |l: &[Combo]| format!("[{}]", l.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", "));
        let word = |w: Option<&str>| w.unwrap_or("").to_string();
        let gestures = self.gestures.iter().map(|g| format!("{g}: {}", g.action)).collect::<Vec<_>>().join(", ");
        let mut fields = vec![
            ("workspaces", self.shared_count.to_string()),
            ("workspaces_per_screen", self.count_by_screen.iter().map(|(id, n)| format!("{id} {n}")).collect::<Vec<_>>().join(", ")),
            ("copilot_as_right_ctrl", self.copilot_as_right_ctrl.to_string()),
            ("follow_activation", self.follow_activation.to_string()),
            ("act_on", word(ACT_ON.iter().find(|(_, v)| *v == self.act_on).map(|(w, _)| *w))),
            ("jump_back", self.jump_back.to_string()),
            ("fastest", self.fastest.to_string()),
            ("first_run_seen", self.first_run_seen.map_or(String::new(), |b| b.to_string())),
            ("whats_new_seen", self.whats_new_seen.map_or(String::new(), |v| v.to_string())),
            ("shortcuts.previous", list(&self.previous)),
            ("shortcuts.next", list(&self.next)),
            ("shortcuts.send_previous", list(&self.send_previous)),
            ("shortcuts.send_next", list(&self.send_next)),
            ("shortcuts.send_previous_stay", list(&self.send_previous_stay)),
            ("shortcuts.send_next_stay", list(&self.send_next_stay)),
            ("shortcuts.jump", mods_text(self.jump).to_string()),
            ("shortcuts.send_to", mods_text(self.send_to).to_string()),
            ("shortcuts.send_to_stay", mods_text(self.send_to_stay).to_string()),
            ("shortcuts.back", list(&self.back)),
            ("shortcuts.finder", list(&self.finder)),
            ("shortcuts.overview", list(&self.overview)),
            ("shortcuts.pin", list(&self.pin)),
            ("shortcuts.hints", list(&self.hints)),
            ("shortcuts.pause", list(&self.pause)),
            ("indicator.enabled", self.indicator_enabled.to_string()),
            ("indicator.style", word(STYLES.iter().find(|(_, v)| *v == self.indicator_style).map(|(w, _)| *w))),
            ("indicator.screen_name", self.indicator_screen_name.to_string()),
            ("indicator.hold_ms", self.hold_ms.to_string()),
            ("indicator.fade_ms", self.fade_ms.to_string()),
            ("indicator.spot", word(SPOTS.iter().find(|(_, v)| *v == self.indicator_pos.spot).map(|(w, _)| *w))),
            ("indicator.gap", self.indicator_pos.gap.to_string()),
            ("indicator.x", self.indicator_pos.x.to_string()),
            ("indicator.y", self.indicator_pos.y.to_string()),
            ("indicator.size", self.indicator_pos.size.to_string()),
            ("indicator.screens", screens_text(&self.indicator_screens)),
            ("attention.enabled", self.attention_enabled.to_string()),
            ("attention.text", format!("{:?}", self.attention_text)),
            ("colors.accent", match self.accent {
                Accent::Windows => "windows".to_string(),
                Accent::Rgb(c) => hex(c),
            }),
            ("restore.enabled", self.restore_enabled.to_string()),
            ("restore.minutes", self.restore_minutes.to_string()),
            ("overview.animation", word(ANIMATIONS.iter().find(|(_, v)| *v == self.overview_animation).map(|(w, _)| *w))),
            ("overview.labels", word(LABELS.iter().find(|(_, v)| *v == self.overview_labels).map(|(w, _)| *w))),
            ("overview.live", self.overview_live.to_string()),
            ("overview.fade_ms", self.overview_fade_ms.to_string()),
            ("touchpad.enabled", self.touchpad_enabled.to_string()),
            ("touchpad.swipe_mm", self.swipe_mm.to_string()),
            ("touchpad.twice_ms", self.twice_ms.to_string()),
            ("gestures", format!("[{gestures}]")),
        ];
        const WS_COLOR_KEYS: [&str; 9] = ["colors.ws1", "colors.ws2", "colors.ws3", "colors.ws4", "colors.ws5", "colors.ws6", "colors.ws7", "colors.ws8", "colors.ws9"];
        insert_before_restore(&mut fields, WS_COLOR_KEYS.iter().zip(self.ws_colors).map(|(k, c)| (*k, c.map_or(String::new(), hex))));
        insert_before_restore(&mut fields, [("names", which_names_are_set(&self.names, &self.names_screens))]);
        insert_before_restore(&mut fields, [("wallpaper", which_pictures_are_set(&self.wallpaper, &self.wallpaper_screens))]);
        insert_before_restore(&mut fields, [
            ("wallpaper.fit", word(FITS.iter().find(|(_, v)| *v == self.wallpaper_fit).map(|(w, _)| *w))),
            ("wallpaper.transition", word(TRANSITIONS.iter().find(|(_, v)| *v == self.wallpaper_fade).map(|(w, _)| *w))),
            ("wallpaper.dim", self.wallpaper_dim.to_string()),
            ("wallpaper.interval", self.wallpaper_interval.to_string()),
            ("wallpaper.shuffle", self.wallpaper_shuffle.to_string()),
        ]);
        const INTERVAL_KEYS: [&str; 9] = [
            "wallpaper.intervals.ws1", "wallpaper.intervals.ws2", "wallpaper.intervals.ws3", "wallpaper.intervals.ws4", "wallpaper.intervals.ws5",
            "wallpaper.intervals.ws6", "wallpaper.intervals.ws7", "wallpaper.intervals.ws8", "wallpaper.intervals.ws9",
        ];
        insert_before_restore(&mut fields, INTERVAL_KEYS.iter().zip(self.wallpaper_intervals).map(|(k, n)| (*k, n.map_or("default".to_string(), |n| n.to_string()))));
        insert_before_restore(&mut fields, [("apps", apps_text(&self.apps, &self.alone))]);
        fields
    }
}

fn screens_text(screens: &BTreeMap<String, PosOverride>) -> String {
    let one = |o: &PosOverride| {
        let spot = o.spot.and_then(|s| SPOTS.iter().find(|(_, v)| *v == s)).map(|(w, _)| format!("spot={w}"));
        let rest = [o.gap.map(|g| format!("gap={g}")), o.x.map(|x| format!("x={x}")), o.y.map(|y| format!("y={y}")), o.size.map(|z| format!("size={z}"))];
        std::iter::once(spot).chain(rest).flatten().collect::<Vec<_>>().join(" ")
    };
    let all: Vec<String> = screens.iter().map(|(id, o)| format!("{id}: {}", one(o))).collect();
    format!("[{}]", all.join(", "))
}

fn keys_set_line(every_screen: Vec<&str>, per_screen: Vec<String>) -> String {
    let mut parts = vec![];
    if !every_screen.is_empty() {
        parts.push(every_screen.join(", "));
    }
    if !per_screen.is_empty() {
        parts.push(format!("screens: {}", per_screen.join(", ")));
    }
    format!("[{}]", parts.join("; "))
}

fn which_names_are_set(names: &[String; 9], screens: &BTreeMap<String, ScreenNames>) -> String {
    let every_screen: Vec<&str> = (0..9).filter(|&i| !names[i].is_empty()).map(|i| NAMES_KEYS[i]).collect();
    let one = |n: &ScreenNames| {
        let keys: Vec<&str> = n.screen.iter().map(|_| "screen").chain((0..9).filter(|&i| n.ws[i].is_some()).map(|i| NAMES_KEYS[i])).collect();
        keys.join(", ")
    };
    keys_set_line(every_screen, screens.iter().map(|(id, n)| format!("{id} ({})", one(n))).collect())
}

fn which_pictures_are_set(pictures: &[Pick; 9], screens: &BTreeMap<String, [Option<Pick>; 9]>) -> String {
    let every_screen: Vec<&str> = (0..9).filter(|&i| pictures[i] != Pick::None).map(|i| WALLPAPER_KEYS[i]).collect();
    let one = |ws: &[Option<Pick>; 9]| (0..9).filter(|&i| ws[i].is_some()).map(|i| WALLPAPER_KEYS[i]).collect::<Vec<_>>().join(", ");
    keys_set_line(every_screen, screens.iter().map(|(id, ws)| format!("{id} ({})", one(ws))).collect())
}

fn apps_text(apps: &[(String, Rule)], alone: &std::collections::HashSet<String>) -> String {
    let one = |(k, r): &(String, Rule)| match &r.screen {
        Some(id) => format!("{k}: {} on {id}", r.workspace + 1),
        None => format!("{k}: {}", r.workspace + 1),
    };
    let mut left_alone: Vec<&String> = alone.iter().collect();
    left_alone.sort();
    let all: Vec<String> = apps.iter().map(one).chain(left_alone.into_iter().map(|k| format!("{k}: alone"))).collect();
    format!("[{}]", all.join(", "))
}

impl fmt::Display for Settings {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let fields: Vec<String> = self.fields().into_iter().map(|(k, v)| format!("{k}={v}")).collect();
        write!(f, "{}", fields.join(" "))
    }
}

#[cfg(test)]
mod tests;
