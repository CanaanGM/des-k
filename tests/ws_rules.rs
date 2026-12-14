mod lexer;

use lexer::Token;
use std::ops::Range;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn collect_rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_rust_files(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn tokens_of(path: &Path) -> Vec<Token> {
    lexer::lex(&std::fs::read_to_string(path).unwrap()).unwrap().tokens
}

fn positions(tokens: &[Token], pattern: &[&str]) -> Vec<usize> {
    tokens
        .windows(pattern.len())
        .enumerate()
        .filter(|(_, window)| window.iter().map(|token| token.text.as_str()).eq(pattern.iter().copied()))
        .map(|(at, _)| at)
        .collect()
}

fn closing_brace(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        match token.text.as_str() {
            "{" => depth += 1,
            "}" if depth == 1 => return at,
            "}" => depth -= 1,
            _ => {}
        }
    }
    panic!("the brace on line {} never closes", tokens[open].line)
}

struct Function {
    name: String,
    body: Range<usize>,
}

fn is_word(text: &str) -> bool {
    text.starts_with(|first: char| first.is_alphabetic() || first == '_')
}

fn functions(tokens: &[Token]) -> Vec<Function> {
    let mut found = Vec::new();
    for at in positions(tokens, &["fn"]) {
        let Some(name) = tokens.get(at + 1).filter(|token| is_word(&token.text)) else { continue };
        let Some(open) = tokens[at..].iter().position(|token| token.text == "{" || token.text == ";").map(|offset| at + offset) else { continue };
        if tokens[open].text == "{" {
            found.push(Function { name: name.text.clone(), body: open..closing_brace(tokens, open) + 1 });
        }
    }
    found
}

fn innermost_function(functions: &[Function], at: usize) -> String {
    functions.iter().filter(|function| function.body.contains(&at)).min_by_key(|function| function.body.len()).map_or_else(|| "outside any fn".to_string(), |function| function.name.clone())
}

fn function_body<'a>(tokens: &'a [Token], name: &str) -> &'a [Token] {
    let function = functions(tokens).into_iter().find(|function| function.name == name).unwrap_or_else(|| panic!("fn {name} not found"));
    &tokens[function.body]
}

fn struct_fields(tokens: &[Token], name: &str) -> Vec<String> {
    let open = positions(tokens, &["struct", name, "{"]).first().unwrap_or_else(|| panic!("struct {name} not found")) + 2;
    let close = closing_brace(tokens, open);
    (open + 1..close)
        .filter(|&at| is_word(&tokens[at].text))
        .filter(|&at| ["{", ",", ")", "]", "pub"].contains(&tokens[at - 1].text.as_str()))
        .filter(|&at| tokens[at + 1].text == ":" && tokens[at + 2].text != ":")
        .map(|at| tokens[at].text.clone())
        .collect()
}

fn named(path: &Path) -> String {
    path.strip_prefix(repo()).unwrap().to_string_lossy().replace('\\', "/")
}

#[test]
fn only_the_pause_permit_cloaks_so_a_paused_des_k_never_hides_a_window() {
    let mut files = Vec::new();
    collect_rust_files(&repo().join("src"), &mut files);
    let mut cloaking = Vec::new();
    let mut permits_made = Vec::new();
    for file in files.iter().filter(|file| named(file) != "src/cloak.rs") {
        let tokens = tokens_of(file);
        let functions = functions(&tokens);
        for at in positions(&tokens, &[".", "cloak", "("]) {
            cloaking.push(format!("{}: {}", named(file), innermost_function(&functions, at)));
        }
        for at in positions(&tokens, &["HidingAllowed", "(", "(", ")", ")"]).into_iter().filter(|&at| at == 0 || tokens[at - 1].text != "struct") {
            permits_made.push(format!("{}: {}", named(file), innermost_function(&functions, at)));
        }
    }
    assert_eq!(cloaking, ["src/ws/pause.rs: hide"], "a window is cloaked outside HidingAllowed::hide, so a pause may not stop it");
    assert_eq!(permits_made, ["src/ws/pause.rs: hiding_allowed"], "a HidingAllowed is made without asking whether des-k is paused");
}

#[test]
fn every_field_that_holds_windows_is_read_by_tracked_and_cleared_by_forget_so_the_sweep_misses_no_list() {
    const FIELDS_THAT_HOLD_NO_WINDOW: [&str; 18] = [
        "monitors", "logon", "running_restore", "gone_for_checks", "present", "present_at_last_check", "returning", "layout_at_last_check",
        "checks_layout_held", "spots_read_at_last_check", "last_acted_on", "paused", "active", "last_follow", "last_switch", "device",
        "last_work_area", "name",
    ];
    let state = tokens_of(&repo().join("src/ws.rs"));
    let alone = tokens_of(&repo().join("src/ws/alone.rs"));
    let (tracked, forget) = (function_body(&alone, "tracked"), function_body(&alone, "forget"));
    let reads = |body: &[Token], field: &str| !positions(body, &[".", field]).is_empty();
    let (state_fields, monitor_fields) = (struct_fields(&state, "State"), struct_fields(&state, "Monitor"));
    assert!(state_fields.iter().any(|field| field == "pinned") && monitor_fields.iter().any(|field| field == "held"), "the field reader found no fields, so it would pass anything");
    let missed: Vec<&String> = state_fields
        .iter()
        .chain(&monitor_fields)
        .filter(|field| !FIELDS_THAT_HOLD_NO_WINDOW.contains(&field.as_str()))
        .filter(|field| !reads(tracked, field) || !reads(forget, field))
        .collect();
    assert!(missed.is_empty(), "the sweep misses these fields: {missed:?}");
}
