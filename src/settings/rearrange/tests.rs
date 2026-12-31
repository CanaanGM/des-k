use super::*;
use crate::settings::edit::apply_for_test;
use crate::settings::parse::parse;

const TWO_SCREENS: &str = r##"
workspaces = 4

[workspaces_per_screen]
R = 3

[names]
ws1 = "Mail"
ws2 = "Code"
ws4 = "Music"

[names.screens.R]
screen = "Right"
ws1 = "Chat"
ws2 = ""

[wallpaper]
ws1 = "forest.jpg"
ws3 = ["dunes.jpg", "lake.jpg"]

[wallpaper.screens.L]
ws2 = "beach"

[apps]
"Slack.exe" = { workspace = 2, screen = "L" }
"spotify.exe" = { workspace = 4, screen = "L" }
"teams.exe" = { workspace = 3, screen = "R" }
"code.exe" = { workspace = 2 }
"##;

fn settings_of(text: &str) -> Settings {
    let (settings, warnings) = parse(text);
    assert!(warnings.is_empty(), "{warnings:?}\n{text}");
    settings
}

fn key_as_typed(lower: &str) -> String {
    if lower == "slack.exe" { "Slack.exe".into() } else { lower.into() }
}

fn after(text: &str, rearrange: &Rearrange, only_screen_known: bool) -> String {
    match edit(&settings_of(text), rearrange, only_screen_known, key_as_typed) {
        Some(edit) => apply_for_test(text, &edit),
        None => text.to_string(),
    }
}

fn looks(settings: &Settings, id: &str) -> Vec<(String, Pick)> {
    (0..settings.count_for(id)).map(|i| (settings.ws_name(id, i).unwrap_or_default().to_string(), settings.wallpaper_for(id, i).cloned().unwrap_or_default())).collect()
}

fn names(settings: &Settings, id: &str) -> Vec<String> {
    looks(settings, id).into_iter().map(|(name, _)| name).collect()
}

fn rule<'a>(settings: &'a Settings, app: &str) -> (Option<&'a str>, usize) {
    let (_, rule) = settings.apps.iter().find(|(key, _)| key == app).unwrap();
    (rule.screen.as_deref(), rule.workspace)
}

fn into_gap(from: (&str, usize), to: (&str, usize)) -> Rearrange {
    Rearrange::into_gap(from, to).unwrap()
}

#[test]
fn a_moved_workspace_takes_its_name_and_picture_along_and_the_counts_become_3_and_4() {
    let before = settings_of(TWO_SCREENS);
    assert_eq!((names(&before, "L"), names(&before, "R")), (vec!["Mail".into(), "Code".into(), String::new(), "Music".into()], vec!["Chat".into(), String::new(), String::new()]));
    let now = settings_of(&after(TWO_SCREENS, &into_gap(("L", 1), ("R", 1)), false));
    assert_eq!((now.count_for("L"), now.count_for("R")), (3, 4));
    assert_eq!(names(&now, "L"), ["Mail", "", "Music"]);
    assert_eq!(names(&now, "R"), ["Chat", "Code", "", ""]);
    assert_eq!(now.wallpaper_for("R", 1), Some(&Pick::Folder("beach".into())));
    assert_eq!(now.wallpaper_for("L", 1), Some(&Pick::Set(vec!["dunes.jpg".into(), "lake.jpg".into()])));
    assert_eq!(now.screen_rename("R"), Some("Right"));
}

#[test]
fn an_app_rule_that_names_the_screen_follows_its_workspace_and_one_for_any_screen_keeps_its_number() {
    let now = settings_of(&after(TWO_SCREENS, &into_gap(("L", 1), ("R", 0)), false));
    assert_eq!(rule(&now, "slack.exe"), (Some("R"), 0));
    assert_eq!(rule(&now, "spotify.exe"), (Some("L"), 2));
    assert_eq!(rule(&now, "teams.exe"), (Some("R"), 3));
    assert_eq!(rule(&now, "code.exe"), (None, 1));
}

#[test]
fn every_drop_keeps_each_workspaces_look_and_undoing_it_brings_every_look_back() {
    let before = settings_of(TWO_SCREENS);
    for (from, to) in [("L", "R"), ("R", "L"), ("L", "L"), ("R", "R")] {
        for (workspace, gap) in (0..before.count_for(from)).flat_map(|workspace| (0..=before.count_for(to)).map(move |gap| (workspace, gap))) {
            let Some(rearrange) = Rearrange::into_gap((from, workspace), (to, gap)) else { continue };
            let text = after(TWO_SCREENS, &rearrange, false);
            let now = settings_of(&text);
            for id in ["L", "R"] {
                for (i, look) in looks(&before, id).into_iter().enumerate() {
                    let (new_id, new) = rearrange.new_place(id, i);
                    assert_eq!(looks(&now, &new_id)[new], look, "{rearrange:?}, {id} {}\n{text}", i + 1);
                }
            }
            let back = settings_of(&after(&text, &rearrange.undone(), false));
            assert_eq!((looks(&back, "L"), looks(&back, "R")), (looks(&before, "L"), looks(&before, "R")), "{rearrange:?}");
            assert_eq!(back.apps, before.apps, "{rearrange:?}");
        }
    }
}

#[test]
fn a_look_equal_to_every_screens_writes_no_line_of_its_own_so_a_later_rename_still_reaches_it() {
    let plain = "workspaces = 4\n[workspaces_per_screen]\nR = 3\n";
    let text = after(plain, &into_gap(("L", 0), ("R", 0)), false);
    let now = settings_of(&text);
    assert!(now.names_screens.is_empty() && now.wallpaper_screens.is_empty(), "{text}");
    assert_eq!((now.count_for("L"), now.count_for("R")), (3, 4));
    assert!(!text.contains("R = "), "4 is every screen's count, so the line goes: {text}");
}

#[test]
fn a_workspace_added_later_does_not_show_the_name_of_one_that_left() {
    let named_last = "workspaces = 4\n[names.screens.L]\nws4 = \"Games\"\n";
    let now = settings_of(&after(named_last, &into_gap(("L", 0), ("R", 0)), false));
    assert_eq!(names(&now, "L"), ["", "", "Games"]);
    assert_eq!(now.names_screens["L"].ws[3], None);
}

#[test]
fn with_one_screen_the_names_every_screen_shows_are_reordered_since_the_settings_page_shows_only_those() {
    let text = after(TWO_SCREENS.split("[names.screens.R]").next().unwrap(), &into_gap(("L", 0), ("L", 3)), true);
    let now = settings_of(&text);
    assert!(now.names_screens.is_empty(), "{text}");
    assert_eq!(now.names[..4], ["Code", "", "Mail", "Music"]);
}

#[test]
fn with_one_screen_a_rule_for_any_screen_follows_too() {
    let text = "[apps]\n\"code.exe\" = { workspace = 2 }\n";
    assert_eq!(rule(&settings_of(&after(text, &into_gap(("L", 1), ("L", 0)), true)), "code.exe"), (None, 0));
}

#[test]
fn reordering_workspaces_with_no_look_or_rule_of_their_own_writes_nothing() {
    assert!(edit(&settings_of("workspaces = 4\n"), &into_gap(("L", 0), ("L", 4)), false, key_as_typed).is_none());
}

#[test]
fn each_screens_indicator_keeps_its_place_and_size_when_a_workspace_moves_since_they_belong_to_the_screen() {
    let sized = "workspaces = 4\n[indicator]\nsize = 150\n[indicator.screens.L]\nsize = 80\ngap = 40\n[names]\nws1 = \"Mail\"\n";
    let now = settings_of(&after(sized, &into_gap(("L", 0), ("R", 1)), false));
    let before = settings_of(sized);
    assert_eq!((now.count_for("L"), now.count_for("R")), (3, 5));
    for screen in ["L", "R"] {
        assert_eq!(now.indicator_pos_for(screen), before.indicator_pos_for(screen));
    }
    assert_eq!((now.indicator_pos_for("L").size, now.indicator_pos_for("R").size), (80, 150));
}
