mod problems;
mod shortcuts;

use super::*;
pub(in crate::settings_page) use problems::*;
pub(crate) use shortcuts::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Workspaces,
    Apps,
    Shortcuts,
    Indicator,
    Attention,
    Restore,
    Overview,
    Colors,
    Motion,
    Touchpad,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Names,
    Wallpaper,
    Back,
}

pub(super) const SECTIONS: [Section; 10] = [Section::Workspaces, Section::Apps, Section::Shortcuts, Section::Indicator, Section::Attention, Section::Restore, Section::Overview, Section::Colors, Section::Motion, Section::Touchpad];

impl Section {
    pub(super) fn name(self) -> &'static str {
        match self {
            Section::Workspaces => "Workspaces",
            Section::Apps => "Apps",
            Section::Shortcuts => "Shortcuts",
            Section::Indicator => "Indicator",
            Section::Attention => "Attention",
            Section::Restore => "Restore",
            Section::Overview => "Overview",
            Section::Colors => "Colors",
            Section::Motion => "Motion",
            Section::Touchpad => "Touchpad",
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Section::Workspaces => "\u{E8A9}",
            Section::Apps => I_APPS,
            Section::Shortcuts => "\u{E765}",
            Section::Indicator => "\u{E712}",
            Section::Attention => "\u{EA8F}",
            Section::Restore => "\u{E777}",
            Section::Overview => "\u{E7C4}",
            Section::Colors => "\u{E790}",
            Section::Motion => "\u{EC4A}",
            Section::Touchpad => "\u{EFA5}",
        }
    }

    pub(super) fn line(self) -> &'static str {
        match self {
            Section::Workspaces => "Every screen has its own workspaces, and can have its own count of them.",
            Section::Apps => "Open an app's new windows on its own workspace and screen. Your screens stay where they are, and a note on the indicator tells you where the window went.",
            Section::Shortcuts => "Click a key to change it, × to remove it, + to add another. An action with no key is off. Choosing Windows gives that Windows key back.",
            Section::Indicator => "Shows the workspace for a moment after a switch, a send or a pin, and when a screen comes or goes.",
            Section::Attention => "When a window on a workspace you can't see flashes for you, like a chat with a new message, its screen tells you.",
            Section::Restore => "Puts windows back on their workspaces after a reboot or sign-in.",
            Section::Overview => "Every workspace of every screen at once.",
            Section::Colors => "des-k's accent and each workspace's color, in every des-k window. One color serves light and dark.",
            Section::Motion => "How des-k's fades and moves play. Windows' own Animation effects setting doesn't change them.",
            Section::Touchpad => "What 3- and 4-finger gestures do on a precision touchpad.",
        }
    }
}

pub(super) fn section_of_problem_key(key: &str) -> Option<Section> {
    Some(match key.split('.').next().unwrap_or("") {
        "workspaces" | "workspaces_per_screen" | "follow_activation" | "act_on" | "jump_back" | "names" | "wallpaper" => Section::Workspaces,
        "apps" => Section::Apps,
        "shortcuts" | "copilot_as_right_ctrl" => Section::Shortcuts,
        "indicator" => Section::Indicator,
        "attention" => Section::Attention,
        "restore" => Section::Restore,
        "overview" => Section::Overview,
        "colors" => Section::Colors,
        "fastest" => Section::Motion,
        "touchpad" | "gesture" => Section::Touchpad,
        _ => return None,
    })
}

pub(crate) type WordForOn = &'static str;
pub(crate) type WordForOff = &'static str;
pub(crate) type WordInTheFile = &'static str;
pub(crate) type Label = &'static str;
pub(crate) type Minutes = i64;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Toggle,
    Pair(WordForOn, WordForOff),
    Step { lo: i64, hi: i64, by: i64, unit: &'static str },
    Choice(&'static [(WordInTheFile, Label)]),
    Ladder(&'static [Minutes]),
}

pub(crate) struct Row {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) cap: &'static str,
    pub(crate) kind: Kind,
}

const LABEL_WORDS: &[(&str, &str)] = &[("hover", "On hover"), ("always", "Always"), ("none", "Never")];
const ANIMATION_WORDS: &[(&str, &str)] = &[("off", "None"), ("fade", "Fade")];
const STYLE_WORDS: &[(&str, &str)] = &[("card", "Card"), ("dots", "Dots")];
const ACT_ON_WORDS: &[(&str, &str)] = &[("mouse", "Screen under the mouse"), ("focus", "Focused window's screen")];
pub(crate) const ACT_ON_CAP: &str = "Which screen switch, jump, back, the finder and the hints window act on. Swipes always act on the screen under the pointer.";
const FIT_WORDS: &[(&str, &str)] = &[("fill", "Fill"), ("fit", "Fit"), ("stretch", "Stretch"), ("center", "Center")];
const TRANSITION_WORDS: &[(&str, &str)] = &[("instant", "Instant"), ("fade", "Fade")];
pub(super) const SLIDESHOW_MINUTES_LADDER: &[Minutes] = &[1, 2, 5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 360, 480, 720, 1440];
pub(super) const MINUTES_IN_WORDS: &str = "minutes";

const fn row(key: &'static str, title: &'static str, cap: &'static str, kind: Kind) -> Row {
    Row { key, title, cap, kind }
}

const fn step(lo: i64, hi: i64, by: i64, unit: &'static str) -> Kind {
    Kind::Step { lo, hi, by, unit }
}

pub(crate) const ROWS: &[Row] = &[
    row("follow_activation", "Follow a window", "When a hidden window comes to the front (an app reuses it, a dialog pops up), go to its workspace.", Kind::Toggle),
    row("act_on", "Keys act on", ACT_ON_CAP, Kind::Choice(ACT_ON_WORDS)),
    row("jump_back", "Same number goes back", "Pressing the number of the workspace you're on takes you back to the one before.", Kind::Toggle),
    row("copilot_as_right_ctrl", "Copilot key as Right Ctrl", "", Kind::Pair("des-k", "Windows")),
    row("indicator.enabled", "Workspace indicator", "", Kind::Toggle),
    row("indicator.style", "Style", "", Kind::Choice(STYLE_WORDS)),
    row("indicator.hold_ms", "Indicator stays", "How long it shows. 0 to 5000 ms. With a line under it, at least 1.5 s.", step(0, 5000, 50, "ms")),
    row("indicator.fade_ms", "Indicator fades out", "How long it takes to go. 0 to 2000 ms.", step(0, 2000, 50, "ms")),
    row("indicator.screen_name", "Show screen name", "The screen's name under the workspace's name, with two or more screens.", Kind::Toggle),
    row("attention.enabled", "Show windows that want you", "The indicator pops up on the window's screen, even with the indicator off, and that workspace keeps a dot until you go there.", Kind::Toggle),
    row("restore.enabled", "Restore after restart", "Reopened windows go back to their workspaces, hidden.", Kind::Toggle),
    row("restore.minutes", "Restore runs for", "How long after des-k starts it puts reopened windows back. 1 to 30 min.", step(1, 30, 1, "min")),
    row("overview.labels", "Window names in overview", "", Kind::Choice(LABEL_WORDS)),
    row("overview.animation", "Overview animation", "", Kind::Choice(ANIMATION_WORDS)),
    row("overview.fade_ms", "Overview fades for", "How long the fade in and the fade out each take. 0 to 1000 ms.", step(0, 1000, 50, "ms")),
    row("overview.live", "Live overview", "Off: shows windows as they were when the overview opened.", Kind::Toggle),
    row("fastest", "Skip animations", "Every des-k fade and move happens at once, and the overview leaves out its window shadows. Windows stops animating the settings, welcome and hints windows as they open and close.", Kind::Toggle),
    row("touchpad.enabled", "Read touchpad gestures", "Off: des-k runs no gestures. Windows' own work only if they're on in Windows Settings.", Kind::Toggle),
    row("touchpad.swipe_mm", "Swipe distance", "How far fingers move before a swipe counts. 5 to 50 mm.", step(5, 50, 1, "mm")),
    row("touchpad.twice_ms", "Wait for a second gesture", "Only for gestures with a twice action; their single action runs after the wait. 100 to 1000 ms.", step(100, 1000, 50, "ms")),
    row("wallpaper.fit", "Fit", "How a picture covers the screen. Fit and Center show bars in your Windows background color. Same on every screen.", Kind::Choice(FIT_WORDS)),
    row("wallpaper.dim", "Dim pictures", "Darkens des-k's pictures so white icon labels stay readable. Your Windows wallpaper isn't changed. Same on every screen.", step(0, 80, 5, "%")),
    row("wallpaper.transition", "Transition", "Fade crossfades in 150 ms, also to and from your Windows wallpaper. Same on every screen.", Kind::Choice(TRANSITION_WORDS)),
    row("wallpaper.interval", "Interval", "How long each slideshow picture shows, unless its workspace has its own time. A slideshow moves only while you can see it, and each change fades. Same on every screen.", Kind::Ladder(SLIDESHOW_MINUTES_LADDER)),
    row("wallpaper.shuffle", "Shuffle", "Shows a slideshow's pictures in a random order instead of by name. Same on every screen.", Kind::Toggle),
];

pub(crate) const WORKSPACES_AS_TILES: Row = row("workspaces", "Workspaces per screen", "", step(2, 9, 1, ""));

pub(crate) fn find_row(key: &str) -> Option<&'static Row> {
    ROWS.iter().chain([&WORKSPACES_AS_TILES]).find(|r| r.key == key)
}

pub(super) fn word<T: Copy + PartialEq>(list: &[(&'static str, T)], v: T) -> &'static str {
    list.iter().find(|(_, x)| *x == v).map_or("", |(w, _)| w)
}

pub(crate) fn value(s: &Settings, key: &str) -> i64 {
    let index = |w: &str, words: &[(&str, &str)]| words.iter().position(|(x, _)| *x == w).unwrap_or(0) as i64;
    match key {
        "workspaces" => s.shared_count as i64,
        "follow_activation" => s.follow_activation as i64,
        "act_on" => index(word(settings::ACT_ON, s.act_on), ACT_ON_WORDS),
        "jump_back" => s.jump_back as i64,
        "copilot_as_right_ctrl" => s.copilot_as_right_ctrl as i64,
        "fastest" => s.fastest as i64,
        "indicator.enabled" => s.indicator_enabled as i64,
        "indicator.style" => index(word(settings::STYLES, s.indicator_style), STYLE_WORDS),
        "indicator.hold_ms" => s.hold_ms as i64,
        "indicator.fade_ms" => s.fade_ms as i64,
        "indicator.screen_name" => s.indicator_screen_name as i64,
        "attention.enabled" => s.attention_enabled as i64,
        "restore.enabled" => s.restore_enabled as i64,
        "restore.minutes" => s.restore_minutes as i64,
        "overview.labels" => index(word(settings::LABELS, s.overview_labels), LABEL_WORDS),
        "overview.animation" => index(word(settings::ANIMATIONS, s.overview_animation), ANIMATION_WORDS),
        "overview.fade_ms" => s.overview_fade_ms as i64,
        "overview.live" => s.overview_live as i64,
        "touchpad.enabled" => s.touchpad_enabled as i64,
        "touchpad.swipe_mm" => s.swipe_mm as i64,
        "touchpad.twice_ms" => s.twice_ms as i64,
        "wallpaper.fit" => index(word(settings::FITS, s.wallpaper_fit), FIT_WORDS),
        "wallpaper.dim" => s.wallpaper_dim as i64,
        "wallpaper.transition" => s.wallpaper_fade as i64,
        "wallpaper.interval" => s.wallpaper_interval as i64,
        "wallpaper.shuffle" => s.wallpaper_shuffle as i64,
        _ => 0,
    }
}

pub(crate) fn file_value(row: &Row, v: i64) -> toml_edit::Value {
    match row.kind {
        Kind::Toggle | Kind::Pair(..) => (v != 0).into(),
        Kind::Step { .. } | Kind::Ladder(_) => v.into(),
        Kind::Choice(words) => words[v as usize].0.into(),
    }
}

pub(crate) fn shown(row: &Row, v: i64) -> String {
    match row.kind {
        Kind::Toggle => if v != 0 { "on" } else { "off" }.into(),
        Kind::Pair(on, off) => if v != 0 { on } else { off }.into(),
        Kind::Step { unit: "", .. } => v.to_string(),
        Kind::Step { unit: "%", .. } if v == 0 => "Off".into(),
        Kind::Step { unit: "%", .. } => format!("{v}%"),
        Kind::Step { unit, .. } => format!("{v} {unit}"),
        Kind::Choice(words) => words.get(v as usize).map_or("", |(_, l)| l).into(),
        Kind::Ladder(_) => minutes(v),
    }
}

pub(crate) fn minutes(m: i64) -> String {
    match m {
        m if m < 60 => format!("{m} min"),
        m if m % 60 != 0 => format!("{} h {} min", m / 60, m % 60),
        m => format!("{} h", m / 60),
    }
}

pub(crate) fn ladder_step(ladder: &[i64], v: i64, up: bool) -> i64 {
    let next = if up { ladder.iter().find(|&&x| x > v) } else { ladder.iter().rev().find(|&&x| x < v) };
    next.copied().unwrap_or(v)
}

pub(crate) fn stepped(v: i64, lo: i64, hi: i64, by: i64, up: bool) -> i64 {
    let off = v.rem_euclid(by);
    let n = if up { v - off + by } else if off != 0 { v - off } else { v - by };
    n.clamp(lo, hi)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Why {
    AnimationNone,
    Skip,
    IndicatorOff,
    Dots,
}

pub(crate) fn unused(s: &Settings, key: &str) -> Vec<Why> {
    match key {
        "indicator.style" | "indicator.screen_name" if !s.indicator_enabled => vec![Why::IndicatorOff],
        "indicator.screen_name" if s.indicator_style == settings::Style::Dots => vec![Why::Dots],
        "indicator.fade_ms" | "wallpaper.transition" if s.fastest => vec![Why::Skip],
        "overview.fade_ms" => {
            let mut why = vec![];
            if s.overview_animation == settings::Animation::Off {
                why.push(Why::AnimationNone);
            }
            if s.fastest {
                why.push(Why::Skip);
            }
            why
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests;
