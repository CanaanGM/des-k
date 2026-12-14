use std::path::PathBuf;

const SYSTEM32_WHOAMI: &str = r"{sys}\whoami.exe";

fn setup_script() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("des-k.iss")).unwrap()
}

fn code_section(script: &str) -> &str {
    let start = script.find("[Code]").expect("des-k.iss has no [Code] section");
    &script[start..]
}

fn without_line_comments(code: &str) -> String {
    code.lines()
        .map(|line| {
            let mut inside_string = false;
            for (at, character) in line.char_indices() {
                match character {
                    '\'' => inside_string = !inside_string,
                    '/' if !inside_string && line[at..].starts_with("//") => return &line[..at],
                    _ => {}
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn string_literals(code: &str) -> Vec<String> {
    let mut literals = Vec::new();
    let mut characters = code.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\'' {
            continue;
        }
        let mut literal = String::new();
        while let Some(inner) = characters.next() {
            if inner == '\'' {
                if characters.peek() == Some(&'\'') {
                    characters.next();
                    literal.push('\'');
                    continue;
                }
                break;
            }
            literal.push(inner);
        }
        literals.push(literal);
    }
    literals
}

fn call_arguments<'a>(code: &'a str, function: &str) -> Vec<&'a str> {
    let opening = format!("{function}(");
    let mut calls = Vec::new();
    let mut search_from = 0;
    while let Some(offset) = code[search_from..].find(&opening) {
        let arguments_start = search_from + offset + opening.len();
        let mut depth = 1;
        let mut inside_string = false;
        let mut arguments_end = code.len();
        for (at, character) in code[arguments_start..].char_indices() {
            match character {
                '\'' => inside_string = !inside_string,
                '(' if !inside_string => depth += 1,
                ')' if !inside_string => {
                    depth -= 1;
                    if depth == 0 {
                        arguments_end = arguments_start + at;
                        break;
                    }
                }
                _ => {}
            }
        }
        calls.push(&code[arguments_start..arguments_end]);
        search_from = arguments_end;
    }
    calls
}

fn names_a_bare_whoami(literal: &str) -> bool {
    let lowered = literal.to_lowercase();
    let full_path = SYSTEM32_WHOAMI.to_lowercase();
    let folder = &full_path[..full_path.len() - "whoami.exe".len()];
    lowered.match_indices("whoami").any(|(at, _)| !(lowered[..at].ends_with(folder) && lowered[at..].starts_with("whoami.exe")))
}

#[test]
fn every_whoami_the_setup_runs_is_system32s_so_git_on_path_cannot_answer_for_the_account() {
    let code = without_line_comments(code_section(&setup_script()));
    let literals = string_literals(&code);
    let naming_whoami: Vec<&String> = literals.iter().filter(|literal| literal.to_lowercase().contains("whoami")).collect();
    assert!(naming_whoami.len() >= 2, "the account check runs whoami on both sides, but only {naming_whoami:?} name it, so this test would pass anything");
    let bare: Vec<&&String> = naming_whoami.iter().filter(|literal| names_a_bare_whoami(literal)).collect();
    assert!(bare.is_empty(), "these setup strings run whoami by name, so cmd or Windows may find Git's whoami first and the account check refuses the right account: {bare:?}");
}

#[test]
fn both_sides_of_the_account_check_name_system32s_whoami() {
    let code = without_line_comments(code_section(&setup_script()));
    for function in ["ExecAndCaptureOutput", "ExecAsOriginalUser"] {
        let calls = call_arguments(&code, function);
        assert_eq!(calls.len(), 1, "expected one {function} call in des-k.iss, found {}", calls.len());
        assert!(
            calls[0].to_lowercase().contains(&SYSTEM32_WHOAMI.to_lowercase()),
            "{function} reads the account without {SYSTEM32_WHOAMI}, so the two sides may run different whoami programs: {}",
            calls[0]
        );
    }
}

#[test]
fn a_bare_whoami_is_caught_and_the_full_path_is_not() {
    assert!(names_a_bare_whoami("/c whoami | findstr /i /x /c:\""));
    assert!(names_a_bare_whoami("whoami.exe"));
    assert!(names_a_bare_whoami(r"C:\Program Files\Git\usr\bin\whoami.exe"));
    assert!(!names_a_bare_whoami(r"{sys}\whoami.exe"));
    assert!(!names_a_bare_whoami(r"{SYS}\WhoAmI.exe"));
}
