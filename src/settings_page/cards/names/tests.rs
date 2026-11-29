use super::*;
use crate::settings_page::tests::{fake_win, loaded, edit_in_words};

#[test]
fn a_name_box_writes_only_its_own_key_cleaned_as_the_file_is_read_and_enter_on_an_empty_following_row_hides_the_all_screens_name() {
    let s = loaded("[names]\nws1 = \"Mail\"\nws2 = \"Code\"\n[names.screens.internal]\nscreen = \"Left\"\nws2 = \"Notes\"\nws3 = \"\"\n");
    let e = |screen: Option<&str>, row: NameRow, text: &str, enter: bool| edit_in_words(name_edit(s, screen, row, text, enter));
    assert_eq!(e(None, NameRow::Ws(0), "", false), "remove names.ws1", "an emptied all screens box takes its key out");
    assert_eq!(e(None, NameRow::Ws(0), " Mail ", true), "none", "unchanged give or take spaces");
    assert_eq!(e(None, NameRow::Ws(0), "Post", false), "at names.ws1 = \"Post\"");
    assert_eq!(e(None, NameRow::Ws(2), "", true), "none", "nothing there to take out");
    assert_eq!(e(Some("internal"), NameRow::Ws(1), "", false), "remove names.screens.internal.ws2", "an emptied own row follows all screens again");
    assert_eq!(e(Some("internal"), NameRow::Ws(0), "", true), "at names.screens.internal.ws1 = \"\"");
    assert_eq!(e(Some("internal"), NameRow::Ws(0), "", false), "none", "leaving an empty following row writes nothing");
    assert_eq!(e(Some("internal"), NameRow::Ws(3), "", true), "none", "all screens has no name for it");
    assert_eq!(e(Some("internal"), NameRow::Ws(2), "", true), "none", "no name stays no name");
    assert_eq!(e(Some("internal"), NameRow::Ws(2), "Mail", false), "at names.screens.internal.ws3 = \"Mail\"");
    assert_eq!(e(Some("internal"), NameRow::Screen, "", false), "remove names.screens.internal.screen");
    assert_eq!(e(Some("DEL-1"), NameRow::Screen, "Right", true), "at names.screens.DEL-1.screen = \"Right\"");
    assert_eq!(e(None, NameRow::Screen, "Right", true), "none", "All screens has no screen name");
}

#[test]
fn a_screen_id_holding_hash_or_dot_keeps_its_own_quoted_table_and_its_last_key_takes_the_table_with_it() {
    let id = "DEL#1.A";
    let at = name_edit(loaded(""), Some(id), NameRow::Ws(1), "Notes", false).unwrap();
    let text = settings::edit::apply_for_test("[names]\nws2 = \"Code\"\n", &at);
    let (read, warn) = settings::parse::parse_for_test(&text);
    assert!(warn.is_empty(), "{warn:?}");
    assert_eq!((read.ws_name(id, 1), read.ws_name("internal", 1)), (Some("Notes"), Some("Code")));
    let gone = settings::edit::apply_for_test(&text, &Edit::Remove(name_path(Some(id), NameRow::Ws(1)).unwrap()));
    assert!(!gone.contains("screens"), "{gone}");
    assert!(gone.contains("ws2 = \"Code\""), "{gone}");
}

#[test]
fn the_names_chooser_lists_plugged_in_then_remembered_screens_and_tells_same_names_apart_by_windows_own() {
    let r = RECT::default();
    let p = |id: &str, name: &str, windows: &str| crate::ws::views::Present { id: id.into(), device: String::new(), name: name.into(), windows_name: windows.into(), full: r, work: r };
    let view = crate::ws::views::View {
        present: vec![p("DEL-1", "Left", "DELL U2720Q"), p("LG-2", "Left", "LG 27UL850"), p("internal", "Built-in display", "Built-in display")],
        waiting: vec![crate::ws::views::Waiting { id: "HP-3".into(), name: "HP E24".into(), windows_name: "HP E24".into(), windows: vec![] }],
        ..Default::default()
    };
    let shown: Vec<(String, String)> = name_choices(&view).into_iter().map(|c| (c.name, c.side)).collect();
    let want = [("All screens", ""), ("Left", "DELL U2720Q"), ("Left", "LG 27UL850"), ("Built-in display", ""), ("HP E24", "Not plugged in")];
    assert_eq!(shown, want.map(|(a, b)| (a.to_string(), b.to_string())));
}

#[test]
fn a_name_that_failed_to_save_outlives_a_reload_and_the_same_workspace_on_a_screen_is_another_box() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.unsaved_names = vec![(None, NameRow::Ws(1), "Codex".into())];
    let l = name_look(&w, loaded("[names]\nws2 = \"Code\"\n"), NameRow::Ws(1));
    assert!(l.unsaved);
    assert_eq!((l.shown_without_focus.as_str(), l.saved.as_str()), ("Codex", "Code"));
    let edited = loaded("[names]\nws2 = \"Mail\"\n");
    assert_eq!(name_look(&w, edited, NameRow::Ws(1)).shown_without_focus, "Codex");
    assert_eq!(name_look(&w, edited, NameRow::Ws(0)).shown_without_focus, "");
    w.names_screen = Some("internal".into());
    assert!(!name_look(&w, edited, NameRow::Ws(1)).unsaved);
}

#[test]
fn with_one_screen_there_is_no_chooser_its_screen_row_renames_it_and_the_workspace_rows_name_all_screens() {
    let mut w = fake_win(ui::LIGHT, 1.0);
    w.pics.view.present.truncate(1);
    w.names_screen = Some("DEL-A0F5-1234".into());
    let s = loaded("");
    let screen = name_look(&w, s, NameRow::Screen);
    assert_eq!((screen.writes_for_screen_or_all.as_deref(), screen.hint_when_empty.as_str()), (Some("internal"), "Built-in display"));
    assert_eq!(name_look(&w, s, NameRow::Ws(0)).writes_for_screen_or_all, None);
}
