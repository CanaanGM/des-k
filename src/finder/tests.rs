use super::*;
use super::draw::draw;
use crate::ui::{DARK, LIGHT, Theme, fonts::Fonts};

pub(super) fn row(on_screen: bool, screen: usize, workspace: usize, used: Option<Instant>) -> Row {
    Row {
        hwnd: HWND::default(),
        title: String::new(),
        program: String::new(),
        icon: HICON::default(),
        screen_number: screen,
        screen_name: String::new(),
        workspace_number: workspace,
        on_screen,
        pinned: false,
        unplugged: false,
        ws_name: String::new(),
        used,
        recency_order: 0,
        closed: false,
        matched_letters: vec![],
    }
}

pub(super) fn named(program: &str, title: &str, rank: usize) -> Row {
    Row { program: program.into(), title: title.into(), recency_order: rank, ..row(true, 1, 1, None) }
}

pub(super) fn session(rows: Vec<Row>) -> Session {
    Session::new(rows, HWND::default(), String::new(), 2, "Built-in display".into(), 1.0)
}

pub(super) fn filter(s: &mut Session, q: &str) {
    s.query = q.into();
    s.refilter(false);
}

#[test]
fn each_typed_word_matches_fuzzily_the_best_match_is_chosen_and_an_empty_list_says_why() {
    let mut s = session(vec![named("explorer", "Downloads", 0), named("Code", "finder.rs - pdesk - Visual Studio Code", 1), named("chrome", "pdesk issues", 2)]);
    let firsts = |s: &mut Session, q: &str| {
        filter(s, q);
        (s.shown.iter().map(|&(i, _)| i).collect::<Vec<_>>(), s.selected, s.empty_text())
    };
    assert_eq!(firsts(&mut s, "vsc"), (vec![1], 0, None));
    assert_eq!(firsts(&mut s, "PDESK visual").0, [1]);
    assert_eq!(firsts(&mut s, "pdesk").0.len(), 2);
    assert_eq!(firsts(&mut s, "zzzq"), (vec![], 0, Some("No match")));
    assert_eq!(s.count_text().as_deref(), Some("0 of 3"));
    s.rows.iter_mut().for_each(|r| r.closed = true);
    assert_eq!(firsts(&mut s, "").2, Some("No windows"));
    assert_eq!(s.count_text(), None);
}

#[test]
fn ctrl_backspace_removes_one_word_like_the_rest_of_windows() {
    let cut = |s: &str| {
        let w: Vec<u16> = s.encode_utf16().collect();
        String::from_utf16(&w[..word_start_before_caret(&w)]).unwrap()
    };
    assert_eq!(cut("code pdesk"), "code ");
    assert_eq!(cut("code pdesk  "), "code ");
    assert_eq!(cut("main.rs"), "main.");
    assert_eq!(cut("main."), "main");
    assert_eq!(cut("word"), "");
    assert_eq!(cut(""), "");
}

#[test]
fn narrator_reads_the_chosen_row_as_painted_once_per_change_not_on_every_repaint() {
    let mut rows = vec![named("Google Chrome", "des-k issues", 0), named("Notepad", "notes.txt", 1)];
    rows[0].screen_name = "DELL U2720Q".into();
    rows[0].hwnd = HWND(10 as *mut _);
    rows[1].hwnd = HWND(11 as *mut _);
    rows[1].on_screen = false;
    rows[1].workspace_number = 3;
    rows[1].screen_name = "Built-in display".into();
    let mut s = session(rows);
    assert_eq!(s.next_narration(), Some(("2 windows, notes.txt, Notepad, Built-in display, workspace 3, hidden".into(), true)));
    assert_eq!(s.next_narration(), None);
    s.selected = 0;
    assert_eq!(s.next_narration(), Some(("des-k issues, Google Chrome, DELL U2720Q, workspace 1, shown".into(), false)));
    s.note = Some(Note::Unplugged);
    assert_eq!(s.next_narration().unwrap().0, "Its screen was just unplugged. In a moment it moves to Built-in display; try again then.");
    let tree = s.narrator_tree();
    let list = tree.kids.iter().find(|n| n.role == UIA_ListControlTypeId).unwrap();
    assert_eq!(list.kids.iter().map(|k| k.selected).collect::<Vec<_>>(), [Some(true), Some(false)]);
}

#[test]
fn a_workspace_name_finds_its_windows_but_never_above_a_title_or_app_match() {
    let on = |program: &str, title: &str, rank: usize, ws_name: &str| Row { ws_name: ws_name.into(), ..named(program, title, rank) };
    let mut rows = vec![on("Notepad", "todo.txt", 1, "Mail"), on("Outlook", "Mail", 2, ""), on("Code", "main.rs", 0, "Mail"), on("Teams", "Chat", 3, "")];
    rows[3].pinned = true;
    rows[3].ws_name = "Mail".into();
    let mut s = session(rows);
    filter(&mut s, "mail");
    assert_eq!(s.shown.iter().map(|&(i, _)| i).collect::<Vec<_>>(), [1, 2, 0]);
    assert!(s.rows[0].matched_letters.is_empty() && s.rows[2].matched_letters.is_empty() && !s.rows[1].matched_letters.is_empty());
    filter(&mut s, "post");
    assert!(s.shown.is_empty());
}

#[test]
fn narrator_reads_a_rows_workspace_name_before_its_screen_as_the_place_column_paints_them() {
    let mut r = named("Notepad", "notes.txt", 0);
    (r.screen_name, r.ws_name, r.workspace_number, r.on_screen) = ("DELL U2720Q".into(), "Mail".into(), 2, false);
    let s = session(vec![r]);
    assert_eq!(s.spoken_row(0), "notes.txt, Notepad, Mail, DELL U2720Q, workspace 2, hidden");
}

fn design_rows(set: &str) -> Vec<Row> {
    const DELL: &str = "DELL U2720Q";
    const BUILT: &str = "Built-in display";
    let all: Vec<(&str, &str, &str, usize, &str)> = match set {
        "cut" => vec![
            ("Excel", "Budget 2026.xlsx - Excel", "DELL U2720Q #2", 2, "shown"),
            ("Word", "Plan.docx - Word", "DELL U2720Q #2", 2, ""),
            ("Zotero", "My Library - Zotero", BUILT, 3, "away"),
            ("Edge", "Papers - Microsoft Edge", BUILT, 3, "away"),
            ("Notepad", "todo.txt - Notepad", "Studio monitor above the desk 32", 1, "shown"),
        ],
        "long" => vec![
            ("Visual Studio Code", "settings_page.rs - des-k - a very long workspace folder name that goes on - Visual Studio Code", "LG ULTRAGEAR 27GR95QE OLED Gaming Monitor #1", 9, ""),
            ("Microsoft Edge WebView2", "A web page title that is far too long to fit in the row at all", "LG ULTRAGEAR 27GR95QE OLED Gaming Monitor #2", 7, "shown"),
            ("Windows Terminal", "Administrator: PowerShell", BUILT, 6, ""),
        ],
        _ => vec![
            ("Visual Studio Code", "finder.rs - des-k - Visual Studio Code", DELL, 2, "shown"),
            ("Google Chrome", "des-k issues · GitHub - Google Chrome", DELL, 3, if set == "closing" { "closing" } else if set == "away" { "away" } else { "" }),
            ("File Explorer", "Downloads", BUILT, 1, "shown"),
            ("Windows Terminal", "PowerShell", DELL, 1, ""),
            ("Notepad", "notes.txt - Notepad", BUILT, 3, if set == "away" { "away" } else { "" }),
            ("Microsoft Teams", "Chat | Microsoft Teams", BUILT, 1, "pin"),
            ("Outlook", "Inbox - Outlook", DELL, 4, ""),
            ("Settings", "Display", BUILT, 2, ""),
            ("Paint", "Untitled - Paint", DELL, 2, "shown"),
            ("Google Chrome", "Pull requests · des-k - Google Chrome", BUILT, 4, ""),
            ("Spotify", "Spotify Premium", BUILT, 2, ""),
            ("File Explorer", "des-k", DELL, 4, ""),
        ],
    };
    // why unsafe: https://canaangm.github.io/des-k/code.html#plain-values
    let app = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
    all.into_iter()
        .enumerate()
        .map(|(i, (program, title, place, ws, flag))| Row {
            hwnd: HWND((i + 1) as *mut _),
            screen_name: if flag == "away" { "LG HDR 4K".into() } else { place.into() },
            on_screen: matches!(flag, "shown" | "pin"),
            pinned: flag == "pin",
            unplugged: flag == "away",
            icon: app,
            workspace_number: ws,
            ..named(program, title, i)
        })
        .collect()
}

fn name_rows(s: &mut Session, names: &[&str]) {
    for r in s.rows.iter_mut().filter(|r| !r.pinned) {
        r.ws_name = names.get(r.workspace_number - 1).copied().unwrap_or_default().into();
    }
    s.refilter(true);
}

#[test]
#[ignore]
fn render() {
    ui::canvas::gdiplus();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("finder");
    std::fs::create_dir_all(&dir).unwrap();
    type Setup = fn(&mut Session);
    let states: Vec<(&str, &str, &str, Setup)> = vec![
        ("opened", "all", "", |_| {}),
        ("chrome", "all", "chrome", |_| {}),
        ("two-words", "all", "code des", |_| {}),
        ("no-match", "all", "zzzq", |_| {}),
        ("no-windows", "none", "", |_| {}),
        ("scrolled", "all", "", |s| {
            s.selected = 11;
            s.scroll_to_selection();
        }),
        ("one-screen", "all", "", |s| s.present_screens = 1),
        ("hover", "all", "", |s| s.hover = Some(4)),
        ("long", "long", "", |s| s.selected = 0),
        ("closing", "closing", "", |s| s.closing.push(HWND(2 as *mut _))),
        ("closed", "all", "", |s| {
            s.rows[1].closed = true;
            s.refilter(true);
        }),
        ("cant-move", "long", "", |s| {
            s.selected = 2;
            s.note = Some(Note::CantMove);
        }),
        ("cant-close", "long", "", |s| {
            s.selected = 2;
            s.note = Some(Note::CantClose);
        }),
        ("gone", "all", "", |s| {
            s.rows[1].closed = true;
            s.refilter(true);
            s.note = Some(Note::Gone);
        }),
        ("unplugged", "away", "", |_| {}),
        ("unplugged-note", "away", "", |s| s.note = Some(Note::Unplugged)),
        ("names", "away", "", |s| name_rows(s, &["Mail", "Code", "Research", "بريد"])),
        ("names-cut", "cut", "", |s| {
            name_rows(s, &["", "Quarterly planning", "Reading list"]);
            (s.rows[1].ws_name, s.rows[3].ws_name) = ("Quarterly planning and budget 26".into(), "Reading list and papers to file".into());
            s.selected = 1;
        }),
        ("names-search", "all", "mail", |s| name_rows(s, &["Mail", "Code", "Research", "Music"])),
        ("names-one-screen", "all", "", |s| {
            name_rows(s, &["Mail", "Code", "", "Quarterly planning and budget 26"]);
            s.present_screens = 1;
        }),
    ];
    let aquatic = ui::high_contrast([0x202020, 0xFFFFFF, 0x8EE3F0, 0x263B50, 0xA6A6A6]);
    let desert = ui::high_contrast([0xFFFAEF, 0x3D3D3D, 0x903909, 0xFFF5E3, 0x6D6D6D]);
    let themes: [(&str, Theme, f32); 5] = [("light", LIGHT, 1.0), ("dark", DARK, 1.0), ("hc", aquatic, 1.0), ("desert", desert, 1.0), ("light-150", LIGHT, 1.5)];
    for (tname, t, scale) in themes {
        let fonts = Fonts::new(scale);
        for (name, set, query, setup) in &states {
            let rows = if *set == "none" { vec![] } else { design_rows(set) };
            let mut s = Session::new(rows, HWND::default(), String::new(), 2, "Built-in display".into(), scale);
            filter(&mut s, query);
            setup(&mut s);
            let (w, h) = (s.px(WIDTH), s.px(s.height()));
            let path = dir.join(format!("{name}-{tname}.png"));
            ui::tests::save_png(w, h, &path, |dc| {
                let c = Canvas::new(dc, true, scale, t, &fonts);
                draw(&c, &s, Some(query));
                c.stroke_rr((0.5 / scale, 0.5 / scale, WIDTH - 1.0 / scale, s.height() - 1.0 / scale), 8.0, 1.0 / scale, op(t.b.popup_edge));
            });
        }
    }
}
