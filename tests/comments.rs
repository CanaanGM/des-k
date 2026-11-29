mod lexer;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const LINK: &str = "// why unsafe: https://canaangm.github.io/des-k/code.html#";

const WAITING: &[&str] = &[];

const STRINGS_EXPECTED_TO_CHANGE: &[&str] = &[
    "listed",
    "return: could not move {}: {}",
    "this tick's restore",
    ".exe",
    "{}\\n",
    "{}.screens: expected [{}.screens.\\\"<screen id>\\\"] tables, got a {}, ignored",
    "indicator.screens: expected [indicator.screens.\\\"<screen id>\\\"] tables, got a {}, ignored",
    "names.screens: expected [names.screens.\\\"<screen id>\\\"] tables, got a {}, ignored",
    "wallpaper.screens: expected [wallpaper.screens.\\\"<screen id>\\\"] tables, got a {}, ignored",
    "table with plain values in it",
    "screens",
    "indicator",
    "names",
    "wallpaper",
    "restore.enabled",
    "screens: {}",
    ", ",
    "; ",
    "[{}]",
    "a key with a path in it",
    "des-k.old.log",
];

fn holds_contracts(name: &str) -> bool {
    !name.starts_with("tests/") && !name.ends_with("/tests.rs")
}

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

fn rust_files() -> Vec<(String, String)> {
    let mut paths = vec![repo().join("build.rs")];
    collect_rust_files(&repo().join("src"), &mut paths);
    collect_rust_files(&repo().join("tests"), &mut paths);
    let mut files: Vec<(String, String)> = paths
        .iter()
        .map(|path| {
            let name = path.strip_prefix(repo()).unwrap().to_string_lossy().replace('\\', "/");
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect();
    files.sort();
    files
}

fn published_code_anchors() -> HashSet<String> {
    std::fs::read_to_string(repo().join("site-src").join("anchors.txt"))
        .unwrap()
        .lines()
        .filter_map(|line| line.trim().strip_prefix("code.html#"))
        .map(str::to_string)
        .collect()
}

fn link_anchor(comment: &lexer::Comment) -> Option<&str> {
    let anchor = comment.text.trim_end().strip_prefix(LINK)?;
    let well_formed = !anchor.is_empty() && anchor.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    (comment.alone_on_its_line && well_formed).then_some(anchor)
}

fn problems(name: &str, source: &str, anchors: &HashSet<String>) -> Vec<String> {
    let lexed = match lexer::lex(source) {
        Ok(lexed) => lexed,
        Err(error) => return vec![format!("{name}:{error}")],
    };
    let lines: Vec<&str> = source.lines().collect();
    let is_blank = |line: usize| lines.get(line - 1).is_none_or(|text| text.trim().is_empty());
    let mut links: HashMap<usize, &str> = HashMap::new();
    let mut found = Vec::new();
    for comment in &lexed.comments {
        match link_anchor(comment) {
            Some(anchor) => {
                links.insert(comment.line, anchor);
            }
            None => found.push((comment.line, "a comment: let a name say it, or move the reason to code.html".to_string())),
        }
    }
    for &line in &lexed.doc_attribute_lines {
        found.push((line, "a #[doc] attribute: it is a comment too".to_string()));
    }
    let unsafe_lines: HashSet<usize> = lexed.unsafe_lines.iter().copied().collect();
    for &line in &unsafe_lines {
        let mut above = line - 1;
        let mut linked = false;
        while above >= 1 && (links.contains_key(&above) || is_blank(above)) {
            linked |= links.contains_key(&above);
            above -= 1;
        }
        if !linked {
            found.push((line, format!("`unsafe` with no link line right above it ({LINK}<anchor>)")));
        }
    }
    for (&line, anchor) in &links {
        let mut below = line + 1;
        while below <= lines.len() && (links.contains_key(&below) || is_blank(below)) {
            below += 1;
        }
        if !unsafe_lines.contains(&below) {
            found.push((line, "a link line with no `unsafe` right below it".to_string()));
        }
        if !anchors.contains(*anchor) {
            found.push((line, format!("links to #{anchor}, which site-src/anchors.txt does not list")));
        }
    }
    found.sort();
    found.dedup();
    found.into_iter().map(|(line, what)| format!("{name}:{line}: {what}")).collect()
}

#[test]
fn finished_files_hold_no_comments_and_link_every_unsafe_to_its_reason() {
    let anchors = published_code_anchors();
    let broken: Vec<String> = rust_files()
        .iter()
        .filter(|(name, _)| !WAITING.contains(&name.as_str()))
        .flat_map(|(name, source)| problems(name, source, &anchors))
        .collect();
    assert!(broken.is_empty(), "{} problems:\n{}", broken.len(), broken.join("\n"));
}

#[test]
fn a_finished_file_leaves_the_waiting_list_so_it_can_never_grow_back() {
    let anchors = published_code_anchors();
    let files: HashMap<String, String> = rust_files().into_iter().collect();
    let stale: Vec<String> = WAITING
        .iter()
        .filter_map(|&name| match files.get(name) {
            None => Some(format!("{name}: no such file, take it off WAITING")),
            Some(source) if problems(name, source, &anchors).is_empty() => Some(format!("{name}: already clean, take it off WAITING")),
            Some(_) => None,
        })
        .collect();
    assert!(stale.is_empty(), "{}", stale.join("\n"));
}

#[test]
fn the_lexer_reads_every_file_to_its_end_so_no_comment_hides_in_a_misread_string() {
    let unreadable: Vec<String> = rust_files()
        .iter()
        .filter_map(|(name, source)| lexer::lex(source).err().map(|error| format!("{name}:{error}")))
        .collect();
    assert!(unreadable.is_empty(), "{}", unreadable.join("\n"));
}

fn problems_in(source: &str) -> Vec<String> {
    let anchors = HashSet::from(["window-handles".to_string()]);
    problems("case.rs", source, &anchors)
}

fn comment_lines(source: &str) -> Vec<usize> {
    lexer::lex(source).unwrap().comments.iter().map(|comment| comment.line).collect()
}

#[test]
fn a_comment_after_code_on_the_same_line_is_still_a_comment() {
    assert_eq!(comment_lines("let a = 1; // one\nlet b = 2; /* two */ let c = 3;\n"), [1, 2]);
}

#[test]
fn comment_marks_inside_a_string_are_text_the_program_writes() {
    let source = "let a = \"// not a comment\";\nlet b = \"/* nor this */\";\nlet c = \"a \\\" quote // still text\";\n";
    assert_eq!(comment_lines(source), Vec::<usize>::new());
    assert_eq!(lexer::lex(source).unwrap().strings[0], "// not a comment");
}

#[test]
fn raw_strings_keep_quotes_and_comment_marks_as_text() {
    let source = "let a = r\"it's // text\";\nlet b = r#\"a \"quoted\" /* text */\"#;\nlet c = br##\"\"# \"##;\n";
    let lexed = lexer::lex(source).unwrap();
    assert!(lexed.comments.is_empty());
    assert_eq!(lexed.strings, ["it's // text", "a \"quoted\" /* text */", "\"# "]);
}

#[test]
fn a_char_literal_is_told_apart_from_a_lifetime() {
    let source = "let q = '\\''; let d = '\\u{2014}'; let b = b'\"';\nfn f<'a>(x: &'a str) -> char { 'x' } // here\nlet s = \"//\";\n";
    assert_eq!(comment_lines(source), [2]);
}

#[test]
fn nested_block_comments_end_at_their_own_close() {
    assert_eq!(comment_lines("/* a /* b */ still a */ let x = 1;\n// after\n"), [1, 2]);
}

#[test]
fn unsafe_inside_a_string_or_a_longer_name_is_not_an_unsafe_block() {
    let lexed = lexer::lex("let unsafe_count = 1;\nlet text = \"unsafe { }\";\nfn is_unsafe() {}\n").unwrap();
    assert!(lexed.unsafe_lines.is_empty());
}

#[test]
fn an_unsafe_block_with_no_link_line_fails() {
    assert_eq!(problems_in("fn f() {\n    unsafe { g() }\n}\n"), ["case.rs:2: `unsafe` with no link line right above it (// why unsafe: https://canaangm.github.io/des-k/code.html#<anchor>)"]);
}

#[test]
fn a_link_line_right_above_unsafe_passes_even_across_blank_lines() {
    let source = "fn f() {\n    // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\n\n    unsafe { g() }\n}\n";
    assert_eq!(problems_in(source), Vec::<String>::new());
}

#[test]
fn stacked_link_lines_cover_one_line_that_makes_two_kinds_of_call() {
    let source = "// why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\n// why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\nunsafe extern \"system\" fn f() {}\n";
    assert_eq!(problems_in(source), Vec::<String>::new());
}

#[test]
fn a_link_line_above_an_attribute_does_not_reach_the_unsafe_below() {
    let source = "// why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\n#[allow(dead_code)]\nunsafe fn f() {}\n";
    assert_eq!(problems_in(source).len(), 2, "{:?}", problems_in(source));
}

#[test]
fn a_link_line_with_no_unsafe_below_it_fails() {
    let source = "// why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\nfn f() {}\n";
    assert_eq!(problems_in(source), ["case.rs:1: a link line with no `unsafe` right below it"]);
}

#[test]
fn a_link_to_an_anchor_the_site_does_not_publish_fails() {
    let source = "// why unsafe: https://canaangm.github.io/des-k/code.html#nowhere\nunsafe fn f() {}\n";
    assert_eq!(problems_in(source), ["case.rs:1: links to #nowhere, which site-src/anchors.txt does not list"]);
}

#[test]
fn a_link_after_code_or_in_doc_form_is_an_ordinary_comment() {
    let source = "unsafe fn f() {} // why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\n/// why unsafe: https://canaangm.github.io/des-k/code.html#window-handles\nunsafe fn g() {}\n";
    assert_eq!(problems_in(source).len(), 4, "{:?}", problems_in(source));
}

#[test]
fn a_doc_attribute_is_a_comment_too() {
    let source = "#![doc = \"crate\"]\n#[doc = \"item\"]\nfn f() {}\n#[cfg(doc)]\nfn g() {}\n";
    assert_eq!(problems_in(source), ["case.rs:1: a #[doc] attribute: it is a comment too", "case.rs:2: a #[doc] attribute: it is a comment too"]);
}

fn format_names_dropped(literal: &str) -> String {
    let chars: Vec<char> = literal.chars().collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < chars.len() {
        kept.push(chars[at]);
        if chars[at] == '{' && chars.get(at + 1) == Some(&'{') {
            kept.push('{');
            at += 2;
            continue;
        }
        at += 1;
        if chars[at - 1] != '{' || !chars.get(at).is_some_and(|c| c.is_alphabetic() || *c == '_') {
            continue;
        }
        let name_end = (at..chars.len()).find(|&i| !(chars[i].is_alphanumeric() || chars[i] == '_')).unwrap_or(chars.len());
        if matches!(chars.get(name_end), Some('}' | ':')) {
            at = name_end;
        }
    }
    kept
}

#[test]
fn renaming_a_format_name_changes_no_output_so_the_frozen_check_ignores_it() {
    assert_eq!(format_names_dropped("{screen} has {count:>3} of {} {{appname}}"), "{} has {:>3} of {} {{appname}}");
    assert_eq!(format_names_dropped("{0} {x.y} {"), "{0} {x.y} {");
}

fn literal_counts(files: Vec<(String, String)>) -> HashMap<String, i64> {
    let mut counts = HashMap::new();
    for (name, source) in files.into_iter().filter(|(name, _)| holds_contracts(name)) {
        let lexed = lexer::lex(&source.replace("\r\n", "\n")).unwrap_or_else(|error| panic!("{name}:{error}"));
        for literal in lexed.strings {
            *counts.entry(format_names_dropped(&literal)).or_insert(0) += 1;
        }
    }
    counts
}

fn git(args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(repo()).output().unwrap();
    assert!(output.status.success(), "git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn base_commit() -> String {
    std::env::var("FROZEN_BASE").unwrap_or_else(|_| git(&["merge-base", "HEAD", "origin/develop"]).trim().to_string())
}

fn base_files(base: &str) -> Vec<(String, String)> {
    git(&["ls-tree", "-r", "--name-only", base, "--", "src", "tests", "build.rs"])
        .lines()
        .filter(|name| name.ends_with(".rs"))
        .map(|name| (name.to_string(), git(&["show", &format!("{base}:{name}")])))
        .collect()
}

#[test]
#[ignore = "reads the base commit through git; run with cargo test frozen -- --ignored"]
fn frozen_strings_match_the_base_commit_so_no_saved_file_or_log_line_changes() {
    let base = base_commit();
    let before = literal_counts(base_files(&base));
    let after = literal_counts(rust_files());
    let mut changed: Vec<String> = before
        .keys()
        .chain(after.keys())
        .collect::<HashSet<_>>()
        .into_iter()
        .filter(|literal| !STRINGS_EXPECTED_TO_CHANGE.contains(&literal.as_str()))
        .filter_map(|literal| {
            let (was, now) = (before.get(literal).copied().unwrap_or(0), after.get(literal).copied().unwrap_or(0));
            (was != now).then(|| format!("{was} -> {now}: {literal:?}"))
        })
        .collect();
    changed.sort();
    assert!(changed.is_empty(), "string literals changed since {base}:\n{}", changed.join("\n"));
}

#[test]
#[ignore = "writes target/comments-report.txt; run with cargo test comments_report -- --ignored"]
fn comments_report_lists_what_each_waiting_file_still_needs() {
    let anchors = published_code_anchors();
    let mut report = String::new();
    for (name, source) in rust_files() {
        let found = problems(&name, &source, &anchors);
        let lexed = lexer::lex(&source).unwrap();
        report.push_str(&format!("== {name}: {} problems, {} comments, {} unsafe lines\n", found.len(), lexed.comments.len(), lexed.unsafe_lines.len()));
        let lines: Vec<&str> = source.lines().collect();
        for line in lexed.unsafe_lines {
            report.push_str(&format!("unsafe {name}:{line}: {}\n", lines[line - 1].trim()));
        }
    }
    std::fs::write(repo().join("target").join("comments-report.txt"), report).unwrap();
}
